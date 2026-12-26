use std::path::PathBuf;
use std::process::Command;

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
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
