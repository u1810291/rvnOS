use std::path::PathBuf;
use std::process::Command;

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    // Identifies the build in the panic report: the commit it was built from and the profile.
    let commit = Command::new("git")
        .args(["rev-parse", "--short=12", "HEAD"])
        .current_dir(&dir)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map_or_else(
            || "unknown".to_string(),
            |o| String::from_utf8_lossy(&o.stdout).trim().to_string(),
        );
    println!(
        "cargo:rustc-env=KERNEL_BUILD_ID={commit} ({})",
        std::env::var("PROFILE").unwrap_or_default()
    );
    let git = dir.parent().unwrap().join(".git");
    println!("cargo:rerun-if-changed={}", git.join("HEAD").display());
    if let Ok(head) = std::fs::read_to_string(git.join("HEAD"))
        && let Some(reference) = head.trim().strip_prefix("ref: ")
    {
        println!("cargo:rerun-if-changed={}", git.join(reference).display());
    }
    println!("cargo:rerun-if-changed=link.ld");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("none") {
        return;
    }
    println!("cargo:rustc-link-arg-bins=-T{}/link.ld", dir.display());

    // Build the user programs (separate workspace, own target directory so this nested
    // cargo does not contend for the kernel build's locks) and embed the ELF.
    let root = dir.parent().unwrap();
    let user = root.join("user");
    let target_dir = root.join("target/user");
    let target = "aarch64-unknown-none"; // hard-float: EL0 may use FP/SIMD
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .current_dir(&user) // so cargo finds the repository's .cargo/config.toml
        .args([
            "build",
            "--release",
            "--target",
            target,
            "-p",
            "init",
            "-p",
            "progs", // for the root image (scripts/make-root-image.sh), not embedded
            "--target-dir",
        ])
        .arg(&target_dir)
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET")
        .status()
        .expect("failed to run cargo for user programs");
    assert!(status.success(), "building user programs failed");
    let elf = target_dir.join(target).join("release/init");
    println!("cargo:rustc-env=USER_INIT_ELF={}", elf.display());
    println!("cargo:rerun-if-changed={}", user.join("init").display());
    println!("cargo:rerun-if-changed={}", user.join("progs").display());
    println!("cargo:rerun-if-changed={}", user.join("ulib").display());
    println!(
        "cargo:rerun-if-changed={}",
        root.join("crates/benchcore").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        user.join("Cargo.toml").display()
    );
}
