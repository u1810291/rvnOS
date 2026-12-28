//! Minimal debug shell on the boot console, polled once per timer tick. Once the scheduler
//! runs, the shell sleeps between polls so that it does not hold its CPU (a thread woken on
//! that CPU would otherwise wait for the shell's time slice to end).

use alloc::vec::Vec;

use fdt::Fdt;

use crate::process::Pid;

pub fn run(fdt: &Fdt) -> ! {
    kprintln!("shell: type 'help'");
    let mut line = [0u8; 64];
    let mut len = 0;
    // The programs `run` started that are not yet reported.
    let mut started = Vec::new();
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
                    let command = core::str::from_utf8(&line[..len]).unwrap_or("");
                    execute(command, fdt, &mut started);
                    len = 0;
                    report_finished(&mut started);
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

/// Bytes from the disk never reach the terminal as escape sequences: everything that is not
/// printable ASCII in a name becomes '.'.
fn printable(name: &mut [u8]) -> &str {
    for b in name.iter_mut() {
        if !(0x20..=0x7e).contains(b) {
            *b = b'.';
        }
    }
    core::str::from_utf8(name).unwrap_or(".")
}

fn ls_line(meta: Option<vfs::Metadata>, name: &str) {
    let Some(meta) = meta else {
        kprintln!("?          ? {name}");
        return;
    };
    let kind = match meta.kind {
        vfs::Kind::File => '-',
        vfs::Kind::Directory => 'd',
        vfs::Kind::Symlink => 'l',
        vfs::Kind::Other => '?',
    };
    kprintln!("{kind} {:>10} {name}", meta.size);
}

fn ls(path: &str) {
    if let Err(e) = list_directory(path) {
        kprintln!("ls: {e}");
    }
}

fn list_directory(path: &str) -> Result<(), vfs::Error> {
    let inode = crate::fs::lookup(path.as_bytes())?;
    if inode.metadata().kind != vfs::Kind::Directory {
        ls_line(Some(inode.metadata()), path);
        return Ok(());
    }
    inode.clone().reader().read_dir(0, &mut |entry| {
        let meta = inode.lookup(entry.name).map(|i| i.metadata());
        let mut name = Vec::new();
        name.try_reserve_exact(entry.name.len())
            .map_err(|_| vfs::Error::NoMemory)?;
        name.extend_from_slice(entry.name);
        ls_line(meta.ok(), printable(&mut name));
        Ok(true)
    })
}

fn cat(path: &str) {
    if let Err(e) = print_file(path) {
        kprintln!("cat: {e}");
    }
}

/// Writes the file to the console, with every byte that is not printable ASCII, newline or tab
/// shown as '.': a terminal would act on others, 0x80 to 0x9F included.
fn print_file(path: &str) -> Result<(), vfs::Error> {
    let file = crate::fs::open(path.as_bytes())?;
    let mut buf = Vec::new();
    buf.try_reserve_exact(4096)
        .map_err(|_| vfs::Error::NoMemory)?;
    buf.resize(4096, 0);
    let mut open = file.lock()?;
    loop {
        let n = open.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        let chunk = buf.get_mut(..n).ok_or(vfs::Error::Io)?;
        for b in chunk.iter_mut() {
            if !matches!(*b, 0x20..=0x7e | b'\n' | b'\t') {
                *b = b'.';
            }
        }
        crate::console::write_bytes(chunk);
    }
}

/// Says once how each of the shell's programs ended, and removes it.
fn report_finished(started: &mut Vec<Pid>) {
    started.retain(|&pid| match crate::process::reap(pid) {
        Some(status) => {
            kprintln!("pid {pid} exited: {status:?}");
            false
        }
        None => crate::process::status(pid).is_some(),
    });
}

/// `run PATH [ARGS...]`: starts the program and prints its pid. argv[0] is the path.
fn run_program(words: &str, running: &mut Vec<Pid>) {
    report_finished(running);
    let mut args = proc::ArgBlock::new();
    let mut words = words.split_ascii_whitespace();
    let Some(path) = words.next() else {
        kprintln!("run: no path");
        return;
    };
    let started = core::iter::once(path)
        .chain(words)
        .try_for_each(|word| args.push(word.as_bytes()))
        .map_err(crate::process::SpawnError::from)
        .and_then(|()| {
            crate::process::spawn_path(path.as_bytes(), &args, crate::process::next_cpu())
        });
    match started {
        Ok(pid) => {
            kprintln!("started pid {pid}");
            // Without memory to remember it, its entry just stays.
            if running.try_reserve(1).is_ok() {
                running.push(pid);
            }
        }
        Err(e) => kprintln!("run: {e}"),
    }
}

fn execute(command: &str, fdt: &Fdt, started: &mut Vec<Pid>) {
    match command.trim() {
        "" => {}
        "help" => kprintln!(
            "commands: uptime, cpus, threads, ps, timeline, mem, devices, bind PATH, unbind PATH, ls [PATH], cat PATH, run PATH [ARGS...], dt, date, selftest, poweroff, reboot"
        ),
        "ls" => ls("/"),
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
            Some(("ls", path)) => ls(path.trim()),
            Some(("cat", path)) => cat(path.trim()),
            Some(("run", words)) => run_program(words, started),
            _ => kprintln!("unknown command: {other}"),
        },
    }
}
