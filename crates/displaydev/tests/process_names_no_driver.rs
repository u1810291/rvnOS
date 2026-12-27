//! The system call layer (`kernel/src/process.rs`) reaches displays and input devices through
//! their classes only (D2.8), so a second kind of either needs no change there.

#[test]
fn process_names_no_driver() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../kernel/src/process.rs");
    let source = std::fs::read_to_string(path).expect("kernel/src/process.rs");
    assert!(!source.contains("virtio"), "process.rs names virtio");
    // Whole identifiers outside comments, so that every way to import the module is caught.
    let code = source.lines().map(|l| l.split("//").next().unwrap_or(""));
    for (i, line) in code.enumerate() {
        let mut names = line.split(|c: char| !c.is_alphanumeric() && c != '_');
        assert!(
            !names.any(|n| n == "display" || n == "input"),
            "process.rs:{} names a driver module: {line}",
            i + 1
        );
    }
}
