//! Notices for a linked phone, through the service of its browser (D76): Web Push encryption (RFC
//! 8291) and its signature (RFC 8292). The service sees when and how big, not what.

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::Aes128Gcm;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hkdf::Hkdf;
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use p256::{PublicKey, SecretKey};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::Sha256;

use crate::exec;
use crate::notices::{Kind, Notice};
use crate::private_file::{random_bytes, random_hex};
use crate::web_devices::Devices;

/// Who sends, for the service: it asks for an address. Never the user's.
const CONTACT: &str = "https://github.com/Joacohbc/capy";
const MAX_ENDPOINT: usize = 1024;
/// What every service takes in one message.
const MAX_BODY: usize = 4096;
const RECORD: u32 = 4096;
const MAX_SHOWN: usize = 300;
const KEPT_BY_SERVICE: Duration = Duration::from_secs(24 * 3600);
const SIGNED_FOR: Duration = Duration::from_secs(12 * 3600);
const TIMEOUT: Duration = Duration::from_secs(10);
pub const MAX_IN_WINDOW: usize = 30;
/// How the names of the bodies that wait for curl begin.
const DRAFT: &str = ".push.";
const WINDOW: Duration = Duration::from_secs(600);

/// What a browser gives to be reached. Who has it can only write to it with the key of capy.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Subscription {
    pub endpoint: String,
    /// The public key of the browser, and its secret, in base64url.
    pub p256dh: String,
    pub auth: String,
    /// Also when an agent finishes or waits.
    #[serde(default)]
    pub agents: bool,
    /// What a newer capy wrote, kept for it.
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

impl Subscription {
    pub fn check(&self) -> Result<(), String> {
        origin_of(&self.endpoint).ok_or("capy no conoce el servicio de avisos de este navegador")?;
        self.keys().map(|_| ())
    }

    fn keys(&self) -> Result<(PublicKey, Vec<u8>), String> {
        let invalid = || "las claves de avisos del navegador no son válidas".to_string();
        let public = decode(&self.p256dh).and_then(|bytes| PublicKey::from_sec1_bytes(&bytes).ok()).ok_or_else(invalid)?;
        let auth = decode(&self.auth).filter(|bytes| bytes.len() == 16).ok_or_else(invalid)?;
        Ok((public, auth))
    }
}

/// The address of the service, if it is one of a known browser: a browser cannot make capy ask any other.
fn origin_of(endpoint: &str) -> Option<&str> {
    let (host, path) = endpoint.strip_prefix("https://")?.split_once('/')?;
    let is_known = ["fcm.googleapis.com", "web.push.apple.com"].contains(&host) || [".push.services.mozilla.com", ".notify.windows.com"].iter().any(|service| host.ends_with(service));
    let is_name = host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.') && !host.starts_with('.');
    let is_plain = path.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'\\' | b'[' | b']' | b'{' | b'}'));
    (is_known && is_name && is_plain && endpoint.len() <= MAX_ENDPOINT).then(|| &endpoint[..endpoint.len() - path.len() - 1])
}

fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn decode(text: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(text.trim_end_matches('=')).ok()
}

fn new_secret() -> Result<SecretKey, String> {
    loop {
        // Nearly every 32 bytes are a key.
        if let Ok(key) = SecretKey::from_slice(&random_bytes::<32>()?) {
            return Ok(key);
        }
    }
}

pub fn new_key() -> Result<String, String> {
    Ok(encode(&new_secret()?.to_bytes()))
}

fn secret_of(key: &str) -> Result<SecretKey, String> {
    decode(key).and_then(|bytes| SecretKey::from_slice(&bytes).ok()).ok_or_else(|| "la clave de avisos no es válida".into())
}

pub fn public_key(key: &str) -> Result<String, String> {
    Ok(encode(&point(&secret_of(key)?.public_key())))
}

/// 65 bytes, as the browsers want it.
fn point(key: &PublicKey) -> Vec<u8> {
    use p256::elliptic_curve::sec1::ToSec1Point;
    key.to_sec1_point(false).as_bytes().to_vec()
}

fn expand<const N: usize>(salt: &[u8], secret: &[u8], info: &[u8]) -> Result<[u8; N], String> {
    let mut out = [0; N];
    Hkdf::<Sha256>::new(Some(salt), secret).expand(info, &mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// RFC 8291 §3.4, in one record (RFC 8188). `ours` and `salt` are for this message only.
fn seal(subscription: &Subscription, text: &[u8], ours: &SecretKey, salt: &[u8; 16]) -> Result<Vec<u8>, String> {
    let (theirs, auth) = subscription.keys()?;
    let (their_point, our_point) = (point(&theirs), point(&ours.public_key()));
    let shared = ours.diffie_hellman(&theirs);
    let info = [b"WebPush: info\0".as_slice(), &their_point, &our_point].concat();
    let secret: [u8; 32] = expand(&auth, shared.raw_secret_bytes(), &info)?;
    let key: [u8; 16] = expand(salt, &secret, b"Content-Encoding: aes128gcm\0")?;
    let nonce: [u8; 12] = expand(salt, &secret, b"Content-Encoding: nonce\0")?;
    let sealed = Aes128Gcm::new(&key.into()).encrypt(&nonce.into(), [text, &[2]].concat().as_slice()).map_err(|e| e.to_string())?;
    let body = [salt.as_slice(), &RECORD.to_be_bytes(), &[our_point.len() as u8], &our_point, &sealed].concat();
    if body.len() > MAX_BODY {
        return Err("el aviso es demasiado largo".into());
    }
    Ok(body)
}

/// Says to the service that it is capy, for 12 hours and only to that service.
fn signed(key: &str, origin: &str, now: u64) -> Result<String, String> {
    let secret = secret_of(key)?;
    let claims = json!({ "aud": origin, "exp": now + SIGNED_FOR.as_secs(), "sub": CONTACT });
    let said = format!("{}.{}", encode(br#"{"typ":"JWT","alg":"ES256"}"#), encode(claims.to_string().as_bytes()));
    let signature: Signature = SigningKey::from(&secret).sign(said.as_bytes());
    Ok(format!("vapid t={said}.{}, k={}", encode(&signature.to_bytes()), encode(&point(&secret.public_key()))))
}

#[derive(Debug, PartialEq)]
enum Sent {
    Yes,
    /// The browser left: it never comes back.
    Gone,
    /// The code of the answer.
    Refused(String),
}

/// What is sent, to a service or to a test.
struct Request<'a> {
    endpoint: &'a str,
    authorization: String,
    body: Vec<u8>,
}

/// What a capy that was ended while it sent left there.
fn remove_old(folder: &Path) {
    let is_old = |entry: &fs::DirEntry| {
        let age = entry.metadata().and_then(|meta| meta.modified()).ok().and_then(|at| at.elapsed().ok());
        entry.file_name().to_string_lossy().starts_with(DRAFT) && age.is_some_and(|age| age > 2 * TIMEOUT)
    };
    for entry in fs::read_dir(folder).into_iter().flatten().flatten().filter(is_old) {
        let _ = fs::remove_file(entry.path());
    }
}

/// `folder` is private. The signature and the address go by the standard input, out of the list of processes.
fn post(request: &Request, folder: &Path, scheme: &str) -> Result<Sent, String> {
    let program = exec::resolve_program("curl").ok_or("no se encontró «curl»")?;
    remove_old(folder);
    let body = folder.join(format!("{DRAFT}{}.tmp", random_hex(8)?));
    let result = (|| {
        OpenOptions::new().write(true).create_new(true).mode(0o600).open(&body).and_then(|mut file| file.write_all(&request.body)).map_err(|e| e.to_string())?;
        let (reader, mut writer) = std::io::pipe().map_err(|e| e.to_string())?;
        // Short: it fits in the pipe without a reader.
        write!(writer, "url = \"{}\"\nheader = \"Authorization: {}\"\n", request.endpoint, request.authorization).map_err(|e| e.to_string())?;
        drop(writer);
        let ttl = format!("TTL: {}", KEPT_BY_SERVICE.as_secs());
        let args: Vec<String> = [
            // First: without the configuration of the user, which could follow redirects. `-g`: one address, not a pattern.
            "-q", "-g", "-sS", "--proto", scheme, "--max-redirs", "0", "--max-time", &TIMEOUT.as_secs().to_string(), "-o", "/dev/null", "-w", "%{http_code}", "-K", "-",
            "-X", "POST", "-H", "Content-Type: application/octet-stream", "-H", "Content-Encoding: aes128gcm", "-H", &ttl, "-H", "Urgency: high", "-H", "Expect:", "-A", "capy", "--data-binary",
        ]
        .iter()
        .map(|arg| arg.to_string())
        .chain([format!("@{}", body.display())])
        .collect();
        let mut curl = exec::command(&program, &args);
        curl.stdin(Stdio::from(reader));
        let done = exec::capture(curl, "curl", TIMEOUT + Duration::from_secs(2))?;
        Ok(match (done.code, done.stdout.trim()) {
            (Some(0), "200" | "201" | "202" | "204") => Sent::Yes,
            (Some(0), "404" | "410") => Sent::Gone,
            (Some(0), code) => Sent::Refused(code.into()),
            // What curl writes can have the address.
            (code, _) => Sent::Refused(format!("curl {}", code.unwrap_or(-1))),
        })
    })();
    let _ = fs::remove_file(&body);
    result
}

/// At most 30 notices each 10 minutes: an agent in a loop must not fill the phone.
#[derive(Default)]
pub struct Limit(VecDeque<Instant>);

impl Limit {
    pub fn take(&mut self, now: Instant) -> bool {
        while self.0.front().is_some_and(|first| now.duration_since(*first) >= WINDOW) {
            self.0.pop_front();
        }
        let has_room = self.0.len() < MAX_IN_WINDOW;
        if has_room {
            self.0.push_back(now);
        }
        has_room
    }
}

/// Sends it to each linked device that wants it, if `limit` has room. Gives what failed, without addresses, for the log. It blocks.
pub fn send(devices: &Devices, notice: &Notice, limit: &mut Limit) -> Vec<String> {
    let ids = match devices.subscribed(notice.kind == Kind::Agent) {
        Ok(ids) => ids,
        Err(e) => return vec![e],
    };
    // One that nobody gets does not take the place of another.
    if ids.is_empty() || !limit.take(Instant::now()) {
        return vec![];
    }
    ids.iter().filter_map(|id| send_to(devices, id, notice).err()).collect()
}

/// To one device, if it wants it. Whether its service took it.
pub fn send_to(devices: &Devices, id: &str, notice: &Notice) -> Result<bool, String> {
    send_with(devices, id, notice, |request, folder| post(request, folder, "=https"))
}

fn send_with(devices: &Devices, id: &str, notice: &Notice, post: impl Fn(&Request, &Path) -> Result<Sent, String>) -> Result<bool, String> {
    // Read now: it may have been revoked while the one before was sent.
    let Some((key, subscription)) = devices.subscription(id)? else { return Ok(false) };
    if notice.kind == Kind::Agent && !subscription.agents {
        return Ok(false);
    }
    let origin = origin_of(&subscription.endpoint).ok_or("capy no conoce el servicio de avisos de ese navegador")?;
    let text: String = notice.text.chars().take(MAX_SHOWN).collect();
    let told = json!({ "id": notice.id, "title": notice.title, "text": text });
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let request = Request {
        endpoint: &subscription.endpoint,
        authorization: signed(&key, origin, now)?,
        body: seal(&subscription, told.to_string().as_bytes(), &new_secret()?, &random_bytes()?)?,
    };
    match post(&request, devices.folder()?)? {
        Sent::Yes => Ok(true),
        Sent::Gone => devices.end_subscription(id, &subscription.endpoint).map(|()| false),
        Sent::Refused(code) => Err(format!("el servicio de avisos no lo aceptó ({code})")),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use p256::ecdsa::{signature::Verifier, VerifyingKey};
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;
    use std::path::PathBuf;

    const THEIR_SECRET: &str = "q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94";
    const FCM: &str = "https://fcm.googleapis.com/fcm/send/abc:DEF-1_2";

    /// The browser of the example of RFC 8291 §5.
    pub fn subscription(endpoint: &str) -> Subscription {
        Subscription {
            endpoint: endpoint.into(),
            p256dh: "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4".into(),
            auth: "BTBZMqHH6r4Tts7J_aSIgg".into(),
            agents: false,
            other: Default::default(),
        }
    }

    /// What the browser does with it.
    fn open(body: &[u8]) -> String {
        let (salt, our_point) = (&body[..16], &body[21..86]);
        let theirs = SecretKey::from_slice(&decode(THEIR_SECRET).unwrap()).unwrap();
        let shared = theirs.diffie_hellman(&PublicKey::from_sec1_bytes(our_point).unwrap());
        let info = [b"WebPush: info\0".as_slice(), &point(&theirs.public_key()), our_point].concat();
        let secret: [u8; 32] = expand(&decode("BTBZMqHH6r4Tts7J_aSIgg").unwrap(), shared.raw_secret_bytes(), &info).unwrap();
        let key: [u8; 16] = expand(salt, &secret, b"Content-Encoding: aes128gcm\0").unwrap();
        let nonce: [u8; 12] = expand(salt, &secret, b"Content-Encoding: nonce\0").unwrap();
        let mut text = Aes128Gcm::new(&key.into()).decrypt(&nonce.into(), &body[86..]).unwrap();
        assert_eq!(text.pop(), Some(2));
        String::from_utf8(text).unwrap()
    }

    #[test]
    fn seals_as_the_example_of_the_standard() {
        let ours = secret_of("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw").unwrap();
        let salt: [u8; 16] = decode("DGv6ra1nlYgDCS1FRnbzlw").unwrap().try_into().unwrap();
        let body = seal(&subscription(FCM), b"When I grow up, I want to be a watermelon", &ours, &salt).unwrap();
        assert_eq!(
            encode(&body),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
        );
        assert_eq!(open(&body), "When I grow up, I want to be a watermelon");
        assert!(seal(&subscription(FCM), &[b'x'; 4000], &ours, &salt).is_err());
    }

    #[test]
    fn signs_for_one_service_and_less_than_a_day() {
        let key = new_key().unwrap();
        let header = signed(&key, "https://fcm.googleapis.com", 1000).unwrap();
        let (token, public) = header.strip_prefix("vapid t=").unwrap().split_once(", k=").unwrap();
        assert_eq!(public, public_key(&key).unwrap());
        let (said, signature) = token.rsplit_once('.').unwrap();
        let verifier = VerifyingKey::from_sec1_bytes(&decode(public).unwrap()).unwrap();
        verifier.verify(said.as_bytes(), &Signature::from_slice(&decode(signature).unwrap()).unwrap()).unwrap();
        let claims: serde_json::Value = serde_json::from_slice(&decode(said.split_once('.').unwrap().1).unwrap()).unwrap();
        assert_eq!(claims, json!({ "aud": "https://fcm.googleapis.com", "exp": 1000 + 12 * 3600, "sub": CONTACT }));
    }

    #[test]
    fn only_the_services_of_the_browsers_are_asked() {
        for good in [FCM, "https://updates.push.services.mozilla.com/wpush/v2/a", "https://web.push.apple.com/Qx", "https://wns2-par02p.notify.windows.com/w/?token=a%2b"] {
            assert!(subscription(good).check().is_ok(), "{good}");
        }
        for bad in [
            "http://fcm.googleapis.com/a", "https://fcm.googleapis.com:444/a", "https://fcm.googleapis.com", "https://me@fcm.googleapis.com/a", "https://fcm.googleapis.com.evil.com/a",
            "https://evilfcm.googleapis.com/a", "https://127.0.0.1/a", "https://.notify.windows.com/a", "https://evil.com#.notify.windows.com/a", "https://evil.com\\.notify.windows.com/a",
            "https://FCM.googleapis.com/a", "https://fcm.googleapis.com/a\"\nurl = \"file:///etc/passwd", "https://fcm.googleapis.com/a b", "https://fcm.googleapis.com/[1-1000]", "https://fcm.googleapis.com/{a,b}", "",
        ] {
            assert!(subscription(bad).check().is_err(), "{bad}");
        }
        assert!(subscription(&format!("https://fcm.googleapis.com/{}", "a".repeat(2000))).check().is_err());
        assert!(Subscription { auth: "AAAA".into(), ..subscription(FCM) }.check().is_err());
        assert!(Subscription { p256dh: encode(&[4; 65]), ..subscription(FCM) }.check().is_err());
    }

    #[test]
    fn no_more_than_thirty_each_ten_minutes() {
        let (mut limit, start) = (Limit::default(), Instant::now());
        assert!((0..MAX_IN_WINDOW).all(|_| limit.take(start)));
        assert!(!limit.take(start + WINDOW - Duration::from_secs(1)));
        assert!(limit.take(start + WINDOW));
    }

    #[test]
    fn a_notice_that_no_device_wants_does_not_take_the_place_of_another() {
        let dir = Dir::new("limit");
        let devices = Devices::new(&dir.0);
        let linked = devices.link("Chrome", "https://capy.example.com").unwrap();
        devices.subscribe(&linked.id, Some(subscription(FCM))).unwrap();
        assert!(devices.subscribed(true).unwrap().is_empty());
        assert_eq!(devices.subscribed(false).unwrap(), vec![linked.id.clone()]);
        let mut limit = Limit::default();
        for _ in 0..MAX_IN_WINDOW {
            assert!(send(&devices, &notice(Kind::Agent), &mut limit).is_empty());
        }
        assert!(limit.take(Instant::now()));
        devices.subscribe(&linked.id, Some(Subscription { agents: true, ..subscription(FCM) })).unwrap();
        assert_eq!(devices.subscribed(true).unwrap(), vec![linked.id]);
    }

    #[test]
    fn what_was_left_by_a_capy_that_ended_goes_away() {
        let dir = Dir::new("old");
        let (old, new) = (dir.0.join(".push.1.tmp"), dir.0.join(".push.2.tmp"));
        for file in [&old, &new, &dir.0.join("devices.json")] {
            fs::write(file, "x").unwrap();
        }
        fs::File::options().write(true).open(&old).unwrap().set_modified(SystemTime::now() - Duration::from_secs(600)).unwrap();
        remove_old(&dir.0);
        assert!(!old.exists() && new.exists());
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
    }

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("capy-push-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn notice(kind: Kind) -> Notice {
        Notice { id: "n1".into(), at: 0, kind, title: "Claude".into(), text: "ñ\"\\".repeat(300), tab: "t".into() }
    }

    #[test]
    fn a_device_gets_what_it_asked_for_until_it_is_revoked() {
        let dir = Dir::new("device");
        let devices = Devices::new(&dir.0);
        let linked = devices.link("Chrome", "https://capy.example.com").unwrap();
        devices.push_key().unwrap();
        let sent = std::cell::RefCell::new(vec![]);
        let answer = |with: fn() -> Sent| {
            let sent = &sent;
            move |request: &Request, _: &Path| {
                sent.borrow_mut().push(open(&request.body));
                Ok(with())
            }
        };
        send_with(&devices, &linked.id, &notice(Kind::Message), answer(|| Sent::Yes)).unwrap();
        assert!(sent.borrow().is_empty());

        devices.subscribe(&linked.id, Some(subscription(FCM))).unwrap();
        send_with(&devices, &linked.id, &notice(Kind::Agent), answer(|| Sent::Yes)).unwrap();
        assert!(sent.borrow().is_empty());
        send_with(&devices, &linked.id, &notice(Kind::Message), answer(|| Sent::Yes)).unwrap();
        let told: serde_json::Value = serde_json::from_str(&sent.borrow()[0]).unwrap();
        assert_eq!((told["id"].as_str(), told["title"].as_str(), told["text"].as_str().map(|text| text.chars().count())), (Some("n1"), Some("Claude"), Some(MAX_SHOWN)));

        assert!(send_with(&devices, &linked.id, &notice(Kind::Question), answer(|| Sent::Refused("500".into()))).is_err_and(|e| e.contains("500") && !e.contains("fcm")));
        assert!(devices.subscription(&linked.id).unwrap().is_some());
        send_with(&devices, &linked.id, &notice(Kind::Question), answer(|| Sent::Gone)).unwrap();
        assert!(devices.subscription(&linked.id).unwrap().is_none());

        devices.subscribe(&linked.id, Some(subscription(FCM))).unwrap();
        assert!(send_with(&devices, &linked.id, &notice(Kind::Message), answer(|| Sent::Yes)).unwrap());
        sent.borrow_mut().pop();
        devices.revoke(&linked.id).unwrap();
        send_with(&devices, &linked.id, &notice(Kind::Message), answer(|| Sent::Yes)).unwrap();
        assert_eq!(sent.borrow().len(), 3);
        fs::write(dir.0.join("web-devices/devices.json"), "{ broken").unwrap();
        assert!(send_with(&devices, &linked.id, &notice(Kind::Message), answer(|| Sent::Yes)).is_err());
        assert_eq!(sent.borrow().len(), 3);
    }

    /// Answers once and gives what it heard.
    fn service(answer: &'static str) -> (String, std::thread::JoinHandle<(String, Vec<u8>)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/send", listener.local_addr().unwrap());
        let heard = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                reader.read_line(&mut head).unwrap();
            }
            let length = head.lines().find_map(|line| line.to_lowercase().strip_prefix("content-length: ").map(|n| n.parse().unwrap())).unwrap();
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            reader.into_inner().write_all(answer.as_bytes()).unwrap();
            (head, body)
        });
        (address, heard)
    }

    #[test]
    fn what_reaches_the_service_is_read_only_by_that_browser() {
        let dir = Dir::new("whole");
        let devices = Devices::new(&dir.0);
        let linked = devices.link("Chrome", "https://capy.example.com").unwrap();
        devices.push_key().unwrap();
        devices.subscribe(&linked.id, Some(subscription(FCM))).unwrap();
        let (endpoint, heard) = service("HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n");
        let sent = send_with(&devices, &linked.id, &notice(Kind::Message), |request, folder| post(&Request { endpoint: &endpoint, authorization: request.authorization.clone(), body: request.body.clone() }, folder, "=http"));
        assert_eq!(sent, Ok(true));
        let (head, body) = heard.join().unwrap();
        assert!(head.contains("Authorization: vapid t=") && !String::from_utf8_lossy(&body).contains("Claude"));
        assert!(open(&body).contains("\"title\":\"Claude\""));
    }

    #[test]
    fn curl_sends_it_whole_and_leaves_nothing() {
        let dir = Dir::new("curl");
        for (answer, expected) in [
            ("HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n", Sent::Yes),
            ("HTTP/1.1 410 Gone\r\nContent-Length: 0\r\n\r\n", Sent::Gone),
            ("HTTP/1.1 500 No\r\nContent-Length: 0\r\n\r\n", Sent::Refused("500".into())),
            ("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\n\r\n", Sent::Refused("302".into())),
        ] {
            let (endpoint, heard) = service(answer);
            let body: Vec<u8> = (0..=255).cycle().take(2000).collect();
            let sent = post(&Request { endpoint: &endpoint, authorization: "vapid t=a.b.c, k=d".into(), body: body.clone() }, &dir.0, "=http").unwrap();
            assert_eq!(sent, expected);
            let (head, got) = heard.join().unwrap();
            assert_eq!(got, body);
            for line in ["POST /send HTTP/1.1", "Authorization: vapid t=a.b.c, k=d", "Content-Encoding: aes128gcm", "TTL: 86400", "Urgency: high"] {
                assert!(head.contains(line), "{line}: {head}");
            }
        }
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
        let unsafe_one = post(&Request { endpoint: "http://127.0.0.1:1/", authorization: "a".into(), body: vec![1] }, &dir.0, "=https").unwrap();
        assert!(matches!(unsafe_one, Sent::Refused(_)));
    }
}
