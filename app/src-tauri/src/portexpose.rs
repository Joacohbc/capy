//! Dev ports (a Vite or Next server on loopback) exposed through the same media as capy-web
//! (D47): `tailscale serve` and Cloudflare quick tunnels get one process per port; the own
//! domain goes through one named tunnel, `capy-ports`, apart from capy-web's, with an ingress
//! rule per port, restarted when a port is added or removed. A dev server has no token: a
//! Cloudflare hostname is kept only behind Access (or the quick tunnel's email login) unless
//! the user confirmed, in red, that it is public. Every tunnel dies with capy (PDEATHSIG).
//!
//! Invariant: `routes` is exactly what the running `capy-ports` process serves; with no process
//! there are no routes. A failed restart therefore never leaves a hostname served but unlisted
//! (or listed but dead).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use capy_core::tunnel::{self, AccessCheck};
use serde::Serialize;
use tauri::State;

use crate::webserve::{web_serve_status, WebServer};
use crate::webtunnel::{probe_dev, run_named, start_cloudflare_quick, start_tailscale, Child, Probe, TunnelStatus};

/// Ports one user exposes at a time; each is a process or an ingress rule.
const MAX_EXPOSED: usize = 16;
/// How long a stopped tunnel may take to exit (tailscale removes its serve config on the way).
const STOP_WAIT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Exposure {
    pub port: u16,
    pub kind: String,
    pub url: String,
    pub protected: Option<bool>,
    /// The server listens only on IPv6 loopback (`[::1]`).
    #[serde(skip)]
    pub v6: bool,
}

/// One `capy-ports` route: its hostname and what it exposes.
type Route = (String, Exposure);

#[derive(Default)]
struct Ports {
    /// Tailscale and quick tunnels: one process per port.
    own: HashMap<u16, (Child, Exposure)>,
    /// The `capy-ports` named tunnel and the routes it serves, in order.
    named: Option<Child>,
    routes: Vec<Route>,
}

impl Drop for Ports {
    fn drop(&mut self) {
        for (_, (child, _)) in self.own.drain() {
            child.stop();
        }
        if let Some(child) = self.named.take() {
            child.stop();
        }
    }
}

/// Starts `capy-ports` with some routes: the real one runs cloudflared; tests pass a fake.
type RunNamed<'a> = &'a dyn Fn(&[(String, u16, bool)]) -> Result<(Child, Option<TunnelStatus>), String>;
/// Checks what answers on a hostname: the real one asks it over HTTPS.
type ProbeHost<'a> = &'a dyn Fn(&str) -> Result<AccessCheck, String>;

#[derive(Default, Clone)]
pub struct PortTunnels {
    ports: Arc<Mutex<Ports>>,
    /// Held across a change of `capy-ports`, so two of them never interleave.
    named_turn: Arc<Mutex<()>>,
}

impl PortTunnels {
    fn lock(&self) -> MutexGuard<'_, Ports> {
        self.ports.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Ports exposed but no longer listened on: their server stopped, and anything that binds
    /// the port next must not be served. Own tunnels are stopped here; the named ones returned,
    /// for a restart of `capy-ports` without them.
    fn drop_dead(&self, listening: &HashSet<u16>) -> Vec<u16> {
        let mut ports = self.lock();
        let dead: Vec<u16> = ports.own.keys().copied().filter(|p| !listening.contains(p)).collect();
        for port in dead {
            if let Some((child, _)) = ports.own.remove(&port) {
                child.stop();
            }
        }
        ports.routes.iter().map(|(_, e)| e.port).filter(|p| !listening.contains(p)).collect()
    }

    fn list(&self) -> Vec<Exposure> {
        let mut ports = self.lock();
        ports.own.retain(|_, (child, _)| !child.has_exited());
        if ports.named.as_ref().is_some_and(Child::has_exited) {
            ports.named = None;
            ports.routes.clear();
        }
        let mut out: Vec<Exposure> = ports.own.values().map(|(_, e)| e.clone()).chain(ports.routes.iter().map(|(_, e)| e.clone())).collect();
        out.sort_by_key(|e| e.port);
        out
    }

    /// Restarts `capy-ports` serving exactly `routes` (stopped when empty). The old process goes
    /// first, so a removed hostname stops answering at once; whatever happens, `routes` ends up
    /// matching what runs.
    fn restart_named(&self, routes: Vec<Route>, run: RunNamed) -> Result<Option<TunnelStatus>, String> {
        let old = {
            let mut ports = self.lock();
            ports.routes.clear();
            ports.named.take()
        };
        if let Some(old) = old {
            old.stop_and_wait(STOP_WAIT);
        }
        if routes.is_empty() {
            return Ok(None);
        }
        let pairs: Vec<(String, u16, bool)> = routes.iter().map(|(h, e)| (h.clone(), e.port, e.v6)).collect();
        let (child, problem) = run(&pairs)?;
        if problem.is_some() {
            child.stop();
            return Ok(problem);
        }
        let mut ports = self.lock();
        ports.named = Some(child);
        ports.routes = routes;
        Ok(None)
    }

    /// Stops what exposes `port`, waiting for it. A named port restarts the shared tunnel.
    fn stop(&self, port: u16, run: RunNamed) -> Result<(), String> {
        let own = self.lock().own.remove(&port);
        if let Some((child, _)) = own {
            child.stop_and_wait(STOP_WAIT);
        }
        let _turn = self.named_turn.lock().unwrap_or_else(|e| e.into_inner());
        let (before, remaining): (Vec<Route>, Vec<Route>) = {
            let ports = self.lock();
            (ports.routes.clone(), ports.routes.iter().filter(|(_, e)| e.port != port).cloned().collect())
        };
        if remaining.len() == before.len() {
            return Ok(());
        }
        self.restart_named(remaining, run).map(|_| ())
    }

    /// Adds `host → port` to `capy-ports` and keeps it only once Access answers in front (or the
    /// user allowed it open); otherwise, and on any error, the tunnel goes back to what it had.
    fn start_named(&self, port: u16, v6: bool, host: &str, allow_open: bool, run: RunNamed, probe: ProbeHost) -> Result<TunnelStatus, String> {
        tunnel::validate_hostname(host)?;
        let _turn = self.named_turn.lock().unwrap_or_else(|e| e.into_inner());
        let before = self.lock().routes.clone();
        if before.iter().any(|(h, _)| h.eq_ignore_ascii_case(host)) {
            return Err(format!("{host} ya expone otro puerto"));
        }
        let url = format!("https://{host}");
        let exposure = Exposure { port, kind: "cloudflare".into(), url: url.clone(), protected: None, v6 };
        let mut with = before.clone();
        with.push((host.to_owned(), exposure));
        let restore = |why: Result<TunnelStatus, String>| {
            self.restart_named(before.clone(), run)?;
            why
        };
        match self.restart_named(with, run) {
            Ok(None) => {}
            Ok(Some(problem)) => return restore(Ok(problem)),
            Err(why) => return restore(Err(why)),
        }
        let status = match probe(host) {
            Ok(AccessCheck::Protected) => TunnelStatus::Ready { kind: "cloudflare".into(), url, protected: Some(true) },
            Ok(AccessCheck::Open) if allow_open => TunnelStatus::Ready { kind: "cloudflare".into(), url, protected: Some(false) },
            Ok(AccessCheck::Open) => return restore(Ok(TunnelStatus::Unprotected)),
            Ok(AccessCheck::NotRouted) => return restore(Ok(TunnelStatus::NotRouted)),
            Ok(AccessCheck::Unreachable) => return restore(Ok(TunnelStatus::Unreachable)),
            Err(why) => return restore(Err(why)),
        };
        if let TunnelStatus::Ready { protected, .. } = &status {
            if let Some((_, e)) = self.lock().routes.iter_mut().find(|(h, _)| h == host) {
                e.protected = *protected;
            }
        }
        Ok(status)
    }

    /// Keeps a Tailscale or quick tunnel that came up, unless the cap was reached meanwhile.
    fn keep_own(&self, port: u16, child: Child, exposure: Exposure) -> Result<(), String> {
        let mut ports = self.lock();
        if ports.own.len() + ports.routes.len() >= MAX_EXPOSED {
            drop(ports);
            child.stop();
            return Err(format!("ya hay {MAX_EXPOSED} puertos expuestos: cierra alguno"));
        }
        if let Some((old, _)) = ports.own.insert(port, (child, exposure)) {
            old.stop();
        }
        Ok(())
    }

    fn full(&self) -> bool {
        let ports = self.lock();
        ports.own.len() + ports.routes.len() >= MAX_EXPOSED
    }
}

fn run_ports(routes: &[(String, u16, bool)]) -> Result<(Child, Option<TunnelStatus>), String> {
    run_named(tunnel::PORTS_TUNNEL, routes)
}

fn probe_access(host: &str) -> Result<AccessCheck, String> {
    probe_dev(host, Probe::Access)
}

/// The dev ports exposed now. A tunnel that died, or whose server stopped listening, is closed
/// and dropped (the Ports section asks with every sample, so that happens within seconds).
#[tauri::command]
pub fn port_expose_list(state: State<PortTunnels>) -> Vec<Exposure> {
    let listening = capy_core::sysinfo::listening_tcp_ports();
    let dead = state.drop_dead(&listening);
    if !dead.is_empty() {
        let handle = state.inner().clone();
        std::thread::spawn(move || {
            for port in dead {
                let _ = handle.stop(port, &run_ports);
            }
        });
    }
    // Named routes being closed in the background are not listed meanwhile.
    state.list().into_iter().filter(|e| listening.contains(&e.port)).collect()
}

/// Exposes the loopback `port` through `kind` (`tailscale` | `cloudflare` | `cloudflare-quick`),
/// replacing what exposed it before. `v6`: the server listens only on `[::1]`. capy-web's own
/// port is refused: it has its own dialog.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn port_expose_start(
    port: u16,
    kind: String,
    hostname: Option<String>,
    allowed_mail: Option<String>,
    allow_open: Option<bool>,
    v6: Option<bool>,
    server: State<'_, WebServer>,
    state: State<'_, PortTunnels>,
) -> Result<TunnelStatus, String> {
    if port == 0 {
        return Err("puerto no válido: 0".into());
    }
    if web_serve_status(server).is_some_and(|w| w.port == port) {
        return Err("ese puerto es capy-web: compártelo desde «Abrir esta máquina en un navegador»".into());
    }
    let handle = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        handle.stop(port, &run_ports)?;
        if handle.full() {
            return Err(format!("ya hay {MAX_EXPOSED} puertos expuestos: cierra alguno"));
        }
        let (allow_open, v6) = (allow_open == Some(true), v6 == Some(true));
        let (child, status) = match kind.as_str() {
            "cloudflare" => return handle.start_named(port, v6, hostname.as_deref().unwrap_or_default(), allow_open, &run_ports, &probe_access),
            "tailscale" => start_tailscale(port, None, v6)?,
            "cloudflare-quick" => start_cloudflare_quick(port, None, allowed_mail.as_deref(), allow_open, v6)?,
            other => return Err(format!("tipo de túnel desconocido: {other}")),
        };
        match &status {
            TunnelStatus::Ready { kind, url, protected } => {
                let exposure = Exposure { port, kind: kind.clone(), url: url.clone(), protected: *protected, v6 };
                handle.keep_own(port, child, exposure)?;
            }
            _ => child.stop(),
        }
        Ok(status)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn port_expose_stop(port: u16, state: State<'_, PortTunnels>) -> Result<(), String> {
    let handle = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || handle.stop(port, &run_ports)).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A real child (`sleep`) standing for cloudflared.
    fn sleeper() -> Child {
        let program = capy_core::exec::resolve_program("sleep").expect("sleep");
        crate::webtunnel::spawn(program, vec!["30".into()], libc::SIGTERM, None).expect("spawn sleep").0
    }

    fn hosts(t: &PortTunnels) -> Vec<String> {
        t.lock().routes.iter().map(|(h, _)| h.clone()).collect()
    }

    #[test]
    fn an_exposure_serializes_for_the_dialog() {
        let e = Exposure { port: 5173, kind: "tailscale".into(), url: "https://pc.ts.net:5173".into(), protected: None, v6: true };
        assert_eq!(serde_json::to_value(&e).unwrap(), serde_json::json!({ "port": 5173, "kind": "tailscale", "url": "https://pc.ts.net:5173", "protected": null }));
    }

    #[test]
    fn stopping_a_port_that_is_not_exposed_is_a_no_op() {
        let tunnels = PortTunnels::default();
        assert!(tunnels.stop(5173, &|_| panic!("no restart")).is_ok());
        assert!(tunnels.list().is_empty());
    }

    #[test]
    fn a_protected_port_is_kept_and_listed() {
        let t = PortTunnels::default();
        let runs = RefCell::new(Vec::new());
        let run = |r: &[(String, u16, bool)]| {
            runs.borrow_mut().push(r.to_vec());
            Ok((sleeper(), None))
        };
        let status = t.start_named(5173, true, "dev-5173.example.net", false, &run, &|_| Ok(AccessCheck::Protected)).unwrap();
        assert!(matches!(status, TunnelStatus::Ready { protected: Some(true), .. }));
        assert_eq!(runs.borrow().last().unwrap(), &vec![("dev-5173.example.net".to_string(), 5173, true)]);
        assert_eq!(t.list().iter().map(|e| (e.port, e.protected)).collect::<Vec<_>>(), vec![(5173, Some(true))]);
    }

    #[test]
    fn an_open_or_failed_probe_rolls_back_to_the_previous_routes() {
        let t = PortTunnels::default();
        let run = |_: &[(String, u16, bool)]| Ok((sleeper(), None));
        t.start_named(3000, false, "dev-3000.example.net", false, &run, &|_| Ok(AccessCheck::Protected)).unwrap();
        // Open without consent: not kept, the first port still served.
        let open = t.start_named(5173, false, "dev-5173.example.net", false, &run, &|_| Ok(AccessCheck::Open)).unwrap();
        assert!(matches!(open, TunnelStatus::Unprotected));
        assert_eq!(hosts(&t), vec!["dev-3000.example.net"]);
        // The probe itself failing (no curl): the same rollback, never served-but-unlisted.
        let err = t.start_named(5173, false, "dev-5173.example.net", false, &run, &|_| Err("curl: no".into()));
        assert!(err.is_err());
        assert_eq!(hosts(&t), vec!["dev-3000.example.net"]);
        assert!(t.lock().named.is_some());
        // Open with the red confirmation: kept, marked unprotected.
        let ok = t.start_named(5173, false, "dev-5173.example.net", true, &run, &|_| Ok(AccessCheck::Open)).unwrap();
        assert!(matches!(ok, TunnelStatus::Ready { protected: Some(false), .. }));
        assert_eq!(hosts(&t), vec!["dev-3000.example.net", "dev-5173.example.net"]);
    }

    #[test]
    fn a_restart_that_fails_leaves_no_route_listed() {
        let t = PortTunnels::default();
        let ok = |_: &[(String, u16, bool)]| Ok((sleeper(), None));
        t.start_named(3000, false, "dev-3000.example.net", false, &ok, &|_| Ok(AccessCheck::Protected)).unwrap();
        let broken = |_: &[(String, u16, bool)]| Err("cloudflared: timeout".to_string());
        assert!(t.start_named(5173, false, "dev-5173.example.net", false, &broken, &|_| Ok(AccessCheck::Protected)).is_err());
        assert!(t.list().is_empty(), "nothing runs, so nothing is listed");
        assert!(t.lock().named.is_none());
    }

    #[test]
    fn a_port_nobody_listens_on_any_more_is_closed() {
        let t = PortTunnels::default();
        let e = |port| Exposure { port, kind: "tailscale".into(), url: String::new(), protected: None, v6: false };
        t.keep_own(5173, sleeper(), e(5173)).unwrap();
        t.keep_own(3000, sleeper(), e(3000)).unwrap();
        let run = |_: &[(String, u16, bool)]| Ok((sleeper(), None));
        t.start_named(8080, false, "dev-8080.example.net", false, &run, &|_| Ok(AccessCheck::Protected)).unwrap();
        let named_dead = t.drop_dead(&HashSet::from([3000]));
        assert_eq!(named_dead, vec![8080], "named ones are returned for a restart");
        assert_eq!(t.lock().own.keys().copied().collect::<Vec<_>>(), vec![3000]);
    }

    #[test]
    fn stopping_a_named_port_keeps_the_others() {
        let t = PortTunnels::default();
        let run = |_: &[(String, u16, bool)]| Ok((sleeper(), None));
        for (port, host) in [(3000, "dev-3000.example.net"), (5173, "dev-5173.example.net")] {
            t.start_named(port, false, host, false, &run, &|_| Ok(AccessCheck::Protected)).unwrap();
        }
        assert!(t.start_named(8080, false, "DEV-3000.example.net", false, &run, &|_| Ok(AccessCheck::Protected)).is_err(), "one port per hostname");
        t.stop(3000, &run).unwrap();
        assert_eq!(hosts(&t), vec!["dev-5173.example.net"]);
        t.stop(5173, &run).unwrap();
        assert!(t.lock().named.is_none(), "no route left, no tunnel");
    }
}
