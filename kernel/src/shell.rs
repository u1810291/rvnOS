//! Minimal debug shell on the boot console, polled once per timer tick. Once the scheduler
//! runs, the shell sleeps between polls so that it does not hold its CPU (a thread woken on
//! that CPU would otherwise wait for the shell's time slice to end).

use fdt::Fdt;

pub fn run(fdt: &Fdt) -> ! {
    kprintln!("shell: type 'help'");
    let mut line = [0u8; 64];
    let mut len = 0;
    kprint!("> ");
    loop {
        if crate::sched::is_running() {
            crate::sched::sleep_ms(10);
        } else if crate::tick::running() {
            kcore::cpu::wait_for_interrupt();
        } else {
            core::hint::spin_loop(); // no timer to wake us: poll the console
        }
        while let Some(byte) = crate::console::read_byte() {
            match byte {
                b'\r' | b'\n' => {
                    kprintln!();
                    execute(core::str::from_utf8(&line[..len]).unwrap_or(""), fdt);
                    len = 0;
                    kprint!("> ");
                }
                0x08 | 0x7f if len > 0 => {
                    len -= 1;
                    kprint!("\x08 \x08");
                }
                0x20..=0x7e if len < line.len() => {
                    line[len] = byte;
                    len += 1;
                    kprint!("{}", byte as char);
                }
                _ => {}
            }
        }
    }
}

fn report(result: Result<(), crate::devices::LifecycleError>) {
    match result {
        Ok(()) => kprintln!("ok"),
        Err(e) => kprintln!("refused: {e}"),
    }
}

fn execute(command: &str, fdt: &Fdt) {
    match command.trim() {
        "" => {}
        "help" => kprintln!(
            "commands: uptime, cpus, threads, ps, timeline, mem, devices, bind PATH, unbind PATH, dt, date, selftest, poweroff, reboot"
        ),
        "cpus" => {
            for (cpu, d) in crate::smp::cpus().iter().enumerate() {
                kprintln!(
                    "cpu{cpu}: MPIDR {:#x} {} {}, {} ticks",
                    d.mpidr,
                    d.core,
                    if crate::smp::is_ready(cpu) {
                        "ready"
                    } else {
                        "offline"
                    },
                    crate::tick::ticks_on(cpu)
                );
            }
        }
        "ps" => {
            for (pid, name, status, written) in crate::process::list() {
                kprintln!("{pid:>3} {name:<8} {status:?}, wrote {written} bytes");
            }
        }
        "threads" => {
            for t in crate::sched::threads() {
                kprintln!(
                    "{:>3} {:<10} cpu{} prio {} {:?}, runtime {} ticks, {} switches",
                    t.tid,
                    t.name,
                    t.cpu,
                    t.priority,
                    t.state,
                    t.runtime,
                    t.switches
                );
            }
        }
        "devices" => crate::devices::print(),
        "date" => match crate::rtc::now() {
            Some(t) => kprintln!("{}", pl031::DateTime::from_unix(u64::from(t))),
            None => kprintln!("no RTC"),
        },
        "mem" => {
            let (free, total) = kcore::mm::frame_stats();
            let (heap_free, heap_total) = kcore::mm::heap_stats();
            kprintln!(
                "frames {free}/{total} free ({} MiB free); heap {heap_free}/{heap_total} bytes free",
                free >> 8
            );
        }
        "uptime" => {
            let ticks = crate::tick::ticks();
            kprintln!(
                "{} ticks ({} s), {} late",
                ticks,
                ticks / crate::tick::HZ,
                crate::tick::late_ticks()
            );
        }
        "timeline" => crate::timeline::print(),
        "dt" => {
            for node in fdt.nodes().filter(|n| n.depth() <= 2) {
                kprintln!("{}", node.path());
            }
        }
        "selftest" => {
            crate::selftest::run(fdt, None, true);
        }
        "poweroff" => crate::power::shutdown(crate::power::Action::Off),
        "reboot" => crate::power::shutdown(crate::power::Action::Reset),
        other => match other.split_once(' ') {
            Some(("unbind", path)) => report(crate::devices::unbind(path.trim())),
            Some(("bind", path)) => report(crate::devices::bind(path.trim())),
            _ => kprintln!("unknown command: {other}"),
        },
    }
}
