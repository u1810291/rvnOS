//! Kernel: boot orchestration and services, written in safe Rust on top of `kcore`.
//!
//! Boot phases (each boundary is timestamped, see `timeline`):
//! 0. kernel entry (T0, counter read by the first instruction in `entry.s`)
//! 1. DTB → console (stdout-path) → banner
//! 2. memory plan → page tables → MMU + caches on → frames → heap
//! 3. device graph from the DT (GIC, timer, RTC, GPIO, keys, virtio disk/display/input, ...),
//!    each probe after its suppliers; the display probe shows the first frame → IRQs on →
//!    scheduler (boot context becomes a thread) → secondary CPUs (PSCI CPU_ON, each adopting
//!    its context as its idle thread) → `ready`
//! 4. optional self-test (`selftest` on the command line)
//! 5. the first user process, `init` (user/init: `/sbin/init` of the root filesystem, or the
//!    embedded copy), runs at EL0, then the debug shell.
//!
//! No hard-coded board addresses: the same binary discovers QEMU `virt` and the Pixel 6 Pro
//! (GS101) from the device tree the bootloader passes.

#![no_std]
#![no_main]
#![deny(unsafe_code)]

extern crate alloc;

macro_rules! kprint {
    ($($arg:tt)*) => { $crate::console::print(format_args!($($arg)*)) };
}

macro_rules! kprintln {
    () => { $crate::console::print(format_args!("\n")) };
    ($($arg:tt)*) => { $crate::console::print(format_args!("{}\n", format_args!($($arg)*))) };
}

mod bench;
mod block;
mod cmdline;
mod console;
mod crashtest;
mod devices;
mod disks;
mod display;
mod displays;
mod dma;
mod fatal;
mod files;
mod fs;
mod fstest;
mod gpio;
mod input;
mod inputs;
mod interrupts;
mod iommu;
mod memory;
mod pci;
mod pipe;
mod power;
mod process;
mod rtc;
mod sched;
mod selftest;
mod shell;
mod smp;
mod stackcrash;
mod tick;
mod timeline;
mod trace;
mod virtio;
mod wait;
mod watchdog;

use fdt::Fdt;
use kcore::boot::BootInfo;

// The two symbols the trusted core calls; everything below them is safe Rust.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "Rust" fn kernel_main(info: &'static BootInfo) -> ! {
    boot(info)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "Rust" fn kernel_secondary_main(cpu: usize) -> ! {
    smp::secondary_main(cpu)
}

fn boot(info: &'static BootInfo) -> ! {
    timeline::record("kernel-entry", info.t0);

    // Without a DTB there is no console to complain on: park. On the Pixel, a silent hang
    // here is diagnosed with experiment E3 (UART adapter attached).
    let Some(fdt) = info.dtb.and_then(|d| Fdt::new(d).ok()) else {
        kcore::cpu::halt()
    };
    for ram in fdt.memory() {
        let _ = kcore::resources::add_ram(ram.base, ram.size);
    }
    match devices::console_from_dt(&fdt) {
        Ok(console) => console::install(console),
        Err(_) => kcore::cpu::halt(),
    }
    timeline::mark("console");
    banner(info, &fdt);

    let cmdline = cmdline::Cmdline::new(fdt.bootargs().unwrap_or(""));
    kprintln!("  cmdline    : \"{}\"", cmdline.as_str());
    power::init(
        &fdt,
        cmdline.has("selftest")
            || cmdline.has("fstest")
            || cmdline.has("poweroff")
            || cmdline.has("bench")
            || cmdline.has("benchsleep"),
    );
    trace::set_enabled(cmdline.value("trace") != Some("off"));
    fatal::init(cmdline.value("panic"));
    kcore::exception::set_sync_handler(selftest::sync_hook);

    if let Err(e) = memory::init(&fdt, info) {
        panic!("memory: {e}");
    }
    timeline::mark("memory");
    kprintln!(
        "  pan        : {}",
        if kcore::cpu::enable_pan() {
            "enabled (kernel cannot touch user pages except via LDTR/STTR copies)"
        } else {
            "not implemented by this CPU"
        }
    );
    kcore::cpu::deny_el0_timers();

    tick::init(cmdline.value("tick"));
    let devices = devices::probe_all(fdt, &cmdline);
    timeline::mark("devices");
    if interrupts::is_ready() {
        kcore::irq::enable();
    } else {
        kprintln!("boot: no interrupt controller bound; interrupts stay masked");
    }
    if !devices.healthy() {
        kprintln!("boot: continuing with a degraded device set");
    }
    if interrupts::is_ready() {
        kcore::mm::kstack::set_linear(cmdline.value("kstack") == Some("linear"));
        match sched::init() {
            Ok(()) => {
                timeline::mark("sched");
                power::start(cmdline.has("shutdown.stall"));
            }
            Err(e) => kprintln!("boot: scheduler not started: {e}"),
        }
        process::init();
        process::set_thread_limit(cmdline.value("threads"));
    }
    if interrupts::is_ready() && !cmdline.has("nosmp") {
        smp::start(&fdt);
        timeline::mark("smp");
    }
    watchdog::init(cmdline.value("watchdog"));
    timeline::mark("ready");
    kprintln!(
        "boot: ready, {} us after kernel entry",
        timeline::since_entry_us("ready")
    );

    // Disk reads sleep, so mounting needs the scheduler.
    if sched::is_running() {
        fs::mount_root(cmdline.value("root"));
    }
    if cmdline.has("selftest") {
        let ok = selftest::run(&fdt, Some(info), cmdline.has("selftest.slow"));
        timeline::print();
        kprintln!("SELFTEST: {}", if ok { "PASS" } else { "FAIL" });
    }
    if cmdline.has("fstest") {
        let ok = fstest::run(cmdline.has("fstest.long"));
        kprintln!("FSTEST: {}", if ok { "PASS" } else { "FAIL" });
    }
    if cmdline.has("bench") {
        bench::run();
        power::off();
    }
    if cmdline.has("benchsleep") {
        let samples = cmdline
            .value("benchsleep")
            .and_then(|v| v.parse().ok())
            .unwrap_or(100);
        bench::run_sleep(samples);
        power::off();
    }
    if cmdline.has("crashtest") {
        crashtest::run(
            cmdline.value("crashtest"),
            cmdline.value("soak"),
            cmdline.value("allocfail"),
        );
    }
    if cmdline.has("stackcrash") {
        stackcrash::run();
    }
    if cmdline.has("poweroff") {
        power::shutdown(power::Action::Off);
    }
    if sched::is_running() && !cmdline.has("noinit") {
        start_init();
    }
    shell::run(&fdt)
}

/// `/sbin/init` of the root filesystem; without one, or if it does not load, the copy built
/// into the kernel.
fn start_init() {
    if fs::is_mounted() {
        let mut args = proc::ArgBlock::new();
        let started = args
            .push(process::INIT_PATH)
            .map_err(process::SpawnError::from)
            .and_then(|()| process::spawn_path(process::INIT_PATH, &args, 0));
        match started {
            Ok(pid) => {
                kprintln!("boot: started init from /sbin/init (pid {pid})");
                return;
            }
            Err(e) => kprintln!("boot: cannot start /sbin/init: {e}; using the embedded init"),
        }
    }
    match process::spawn("init", process::INIT_ELF, 0, process::INIT_SESSION, 0) {
        Ok(pid) => kprintln!("boot: started init (embedded, pid {pid})"),
        Err(e) => kprintln!("boot: cannot start init: {e}"),
    }
}

fn banner(info: &BootInfo, fdt: &Fdt) {
    let freq = kcore::timer::frequency();
    let midr = kcore::cpu::midr();
    let root = fdt.root();
    kprintln!();
    kprintln!(
        "kernel {} ({} build)",
        env!("CARGO_PKG_VERSION"),
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
    );
    kprintln!(
        "  model      : {}",
        root.and_then(|r| r.prop_str("model")).unwrap_or("?")
    );
    kprintln!(
        "  compatible : {}",
        root.and_then(|r| r.prop_str("compatible")).unwrap_or("?")
    );
    kprintln!(
        "  cpu        : {} (MIDR {:#010x}, MPIDR {:#x})",
        kcore::cpu::core_name(midr),
        midr,
        kcore::cpu::mpidr()
    );
    kprintln!(
        "  entry EL   : EL{}{}",
        info.entry_el,
        if info.entry_el == 2 {
            " (dropped to EL1)"
        } else {
            ""
        }
    );
    kprintln!(
        "  image      : {:#x}..{:#x} ({} KiB incl. BSS and boot stack)",
        info.load_base,
        info.load_base + info.image_size,
        info.image_size / 1024
    );
    kprintln!(
        "  dtb        : {:#x} ({} bytes)",
        info.dtb_phys,
        fdt.total_size()
    );
    if let Some((node, _)) = fdt.stdout() {
        kprintln!("  console    : {} ({})", node.path(), console::kind());
    }
    kprintln!(
        "  counter    : {} Hz, T0 = {} ticks = {} us since counter start",
        freq,
        info.t0,
        kcore::timer::ticks_to_us(info.t0, freq)
    );
    for r in fdt.memory() {
        kprintln!(
            "  memory     : {:#x}..{:#x} ({} MiB)",
            r.base,
            r.base + r.size,
            r.size >> 20
        );
    }
    for r in fdt.reservations() {
        kprintln!("  memreserve : {:#x}..{:#x}", r.base, r.base + r.size);
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    kcore::irq::disable();
    fatal::fatal(info)
}
