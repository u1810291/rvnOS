//! Checks the rules every driver crate must follow (docs/driver-framework/DRIVER-GUIDE.md), for
//! every crate under `crates/drivers/`, so a new driver cannot silently skip them.

use std::fs;
use std::path::PathBuf;

fn drivers_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn driver_crates() -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(drivers_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("Cargo.toml").is_file())
        .collect();
    v.sort();
    v
}

fn name(p: &std::path::Path) -> String {
    p.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn the_check_finds_the_drivers() {
    // Guards against the walk silently checking nothing.
    assert!(driver_crates().len() >= 12, "{:?}", driver_crates());
}

#[test]
fn every_driver_forbids_unsafe_code() {
    for c in driver_crates() {
        let lib = fs::read_to_string(c.join("src/lib.rs")).unwrap();
        assert!(
            lib.contains("#![forbid(unsafe_code)]"),
            "{}: src/lib.rs must start with #![forbid(unsafe_code)]",
            name(&c)
        );
    }
}

#[test]
fn every_driver_uses_the_workspace_lints_and_not_the_trusted_core() {
    for c in driver_crates() {
        let toml = fs::read_to_string(c.join("Cargo.toml")).unwrap();
        assert!(
            toml.contains("[lints]") && toml.contains("workspace = true"),
            "{}: Cargo.toml must have [lints] workspace = true",
            name(&c)
        );
        assert!(
            !toml.lines().any(|l| l.trim_start().starts_with("kcore")),
            "{}: a driver must not depend on kcore; reach hardware through mmio::Io",
            name(&c)
        );
    }
}

#[test]
fn every_driver_has_host_tests() {
    for c in driver_crates() {
        let mut found = false;
        let mut stack = vec![c.join("src"), c.join("tests")];
        while let Some(d) = stack.pop() {
            let Ok(rd) = fs::read_dir(&d) else { continue };
            for e in rd {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else if fs::read_to_string(&p).is_ok_and(|s| s.contains("#[test]")) {
                    found = true;
                }
            }
        }
        assert!(found, "{}: no #[test] found", name(&c));
    }
}

#[test]
fn every_driver_is_a_workspace_member() {
    let root = drivers_dir()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let ws = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    for c in driver_crates() {
        let entry = format!("\"crates/drivers/{}\"", name(&c));
        assert!(
            ws.contains(&entry),
            "{} is not in the workspace members",
            name(&c)
        );
    }
}
