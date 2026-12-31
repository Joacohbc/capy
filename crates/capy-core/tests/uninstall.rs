//! `uninstall.sh` in a home of its own, with a `pgrep` that sees no capy running.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn uninstall(home: &Path, args: &[&str]) -> String {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../uninstall.sh");
    let out = Command::new("sh").arg(script).args(args).env_clear().env("HOME", home).env("TMPDIR", home).env("XDG_RUNTIME_DIR", home.join("run"))
        .env("PATH", format!("{}:/usr/bin:/bin", home.join("bin").display())).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_memory_of_the_spaces_only_goes_away_with_purge() {
    let home = std::env::temp_dir().join(format!("capy-uninstall-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    // Where it really is, seen from this home.
    let root = capy_core::space_memory::root();
    let memory = home.join(".local/state/capy").join(root.strip_prefix(capy_core::state::state_dir()).unwrap()).join("w1/instructions.md");
    for file in [&memory, &home.join(".local/share/capy/uninstall.sh"), &home.join("bin/pgrep"), &home.join("bin/pkill")] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    uninstall(&home, &[]);
    assert!(memory.exists() && !home.join(".local/share/capy").exists());
    // Only told: a real purge also removes a folder that every capy of this user shares.
    let told = uninstall(&home, &["--purge", "--dry-run"]);
    assert!(memory.exists() && told.contains(&format!("would remove {}", home.join(".local/state/capy").display())), "{told}");
    let _ = fs::remove_dir_all(&home);
}
