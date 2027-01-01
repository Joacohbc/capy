//! The screens of the browsers: a file for each `capy-web`, read by the others.

use capy_core::screens::{all, Screen, Screens};
use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::PathBuf;

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("capy-screens-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn screens_dir(&self) -> PathBuf {
        self.0.join("screens")
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn screen(device: &str) -> Screen {
    Screen { device: device.into(), width: 390, height: 800, scale: 3.0, touch: true, visible: true }
}

fn dead_pid() -> u32 {
    let mut child = std::process::Command::new("/bin/sh").args(["-c", "exit 0"]).spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    for _ in 0..100 {
        if !std::path::Path::new(&format!("/proc/{pid}")).exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    pid
}

#[test]
fn clients_are_kept_without_the_others_and_close_removes_the_file() {
    let temp = Dir::new("clients");
    let dir = temp.screens_dir();
    let screens = Screens::new(dir.clone());
    let phone = screen("Chrome · Android");
    let laptop = Screen { device: "Chrome".into(), width: 1400, height: 900, scale: 1.0, touch: false, visible: false };
    screens.set("phone", phone.clone()).unwrap();
    screens.set("laptop", laptop.clone()).unwrap();
    let both = all(&dir);
    assert_eq!(both.len(), 2);
    assert!(both.contains(&phone) && both.contains(&laptop));

    assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
    let file = dir.join(format!("{}.json", std::process::id()));
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);

    screens.forget("phone");
    assert_eq!(all(&dir), vec![laptop]);
    screens.close();
    assert!(all(&dir).is_empty());
    assert!(!file.exists(), "close removes the file of the process");
}

#[test]
fn numbers_of_a_screen_are_limited() {
    let temp = Dir::new("limits");
    let dir = temp.screens_dir();
    let screens = Screens::new(dir.clone());
    let base = screen("Chrome");
    for (width, scale) in [(0, 2.0), (20_001, 2.0), (390, 0.0), (390, 11.0)] {
        let bad = Screen { width, scale, ..base.clone() };
        assert!(screens.set("a", bad).is_err(), "width {width}, scale {scale}");
    }
    assert!(all(&dir).is_empty(), "a refused screen is not written");
}

#[test]
fn a_device_name_is_short_and_plain() {
    let temp = Dir::new("device");
    let dir = temp.screens_dir();
    let screens = Screens::new(dir.clone());
    screens.set("long", Screen { device: "x".repeat(200), ..screen("") }).unwrap();
    screens.set("dirty", Screen { device: "Ch\u{7}rome\nAndroid".into(), ..screen("") }).unwrap();
    let got = all(&dir);
    assert_eq!(got.len(), 2);
    let long = got.iter().find(|s| s.device.starts_with('x')).expect("the long device");
    assert_eq!(long.device.chars().count(), 80);
    let dirty = got.iter().find(|s| s.device.contains("Android")).expect("the dirty device");
    assert!(!dirty.device.chars().any(char::is_control), "{:?}", dirty.device);
}

#[test]
fn a_file_of_a_dead_process_is_ignored_and_removed() {
    let temp = Dir::new("dead");
    let dir = temp.screens_dir();
    let screens = Screens::new(dir.clone());
    screens.set("a", screen("Chrome · Android")).unwrap();
    let live = dir.join(format!("{}.json", std::process::id()));
    assert!(live.exists());
    let dead = dead_pid();
    let dead_file = dir.join(format!("{dead}.json"));
    fs::rename(&live, &dead_file).unwrap();

    assert!(all(&dir).is_empty());
    assert!(!dead_file.exists(), "the file of a dead process is removed");
    screens.close();
}

#[test]
fn a_broken_file_of_a_live_process_is_ignored() {
    let temp = Dir::new("broken");
    let dir = temp.screens_dir();
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).unwrap();
    let file = dir.join(format!("{}.json", std::process::id()));
    fs::write(&file, "{ broken").unwrap();

    assert!(all(&dir).is_empty());
}

#[test]
fn a_process_keeps_at_most_32_clients() {
    let temp = Dir::new("count");
    let dir = temp.screens_dir();
    let screens = Screens::new(dir.clone());
    for i in 0..32 {
        screens.set(&format!("c{i}"), screen(&format!("browser {i}"))).unwrap();
    }
    assert!(screens.set("c32", screen("browser 32")).is_err());
    assert_eq!(all(&dir).len(), 32);
}
