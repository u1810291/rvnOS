//! Minimal debug shell on the boot console, polled once per timer tick. Once the scheduler
//! runs, the shell sleeps between polls so that it does not hold its CPU (a thread woken on
//! that CPU would otherwise wait for the shell's time slice to end).

use alloc::vec::Vec;

use cmdline::{Ahead, Edit, Line, Target};
use cred::{Access, Credentials};
use fdt::Fdt;

use crate::files::Object;
use crate::process::{Job, Pid, SpawnError};

pub fn run(fdt: &Fdt) -> ! {
    kprintln!("shell: type 'help'");
    let mut line = Line::new();
    let mut programs = Programs {
        started: Vec::new(),
        ahead: Ahead::new(),
    };
    kprint!("> ");
    loop {
        let Some(key) = programs.ahead.next_key().or_else(crate::console::read_byte) else {
            pause();
            continue;
        };
        match line.key(key) {
            Edit::Nothing => {}
            Edit::Added(c) => kprint!("{c}"),
            Edit::Removed => kprint!("\x08 \x08"),
            Edit::Cancelled => kprint!("^C\n> "),
            Edit::Entered => {
                kprintln!();
                execute(line.text(), fdt, &mut programs);
                line.clear();
                report_finished(&mut programs.started);
                kprint!("> ");
            }
        }
    }
}

/// Between two looks at the console.
fn pause() {
    if crate::sched::is_running() {
        crate::sched::sleep_ms(10);
    } else if crate::tick::running() {
        kcore::cpu::wait_for_interrupt();
    } else {
        core::hint::spin_loop(); // no timer to wake us: poll the console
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
    let (mode, user, group) = (meta.mode & 0o7777, meta.user, meta.group);
    kprintln!(
        "{kind} {mode:04o} {user:>5} {group:>5} {:>10} {name}",
        meta.size
    );
}

fn ls(path: &str) {
    if let Err(e) = list_directory(path) {
        kprintln!("ls: {e}");
    }
}

fn list_directory(path: &str) -> Result<(), vfs::Error> {
    let inode = crate::fs::lookup(path.as_bytes(), &Credentials::ROOT)?;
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

/// The `ps` command. One entry at a time and nothing allocated, so that it works with a full heap;
/// a process that ends meanwhile is not shown.
pub fn ps() {
    let mut after = 0;
    while let Some(p) = crate::process::next_after(after) {
        let (pid, user, name) = (p.pid, p.user, p.name);
        let (status, written) = (p.status, p.written);
        kprintln!("{pid:>3} {user:>5} {name:<8} {status:?}, wrote {written} bytes");
        after = pid;
    }
}

/// The `threads` command, like [`ps`].
pub fn threads() {
    let mut after = None;
    while let Some(t) = crate::sched::next_after(after) {
        after = Some(t.tid);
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

fn cat(path: &str) {
    if let Err(e) = print_file(path) {
        kprintln!("cat: {e}");
    }
}

/// Writes the file to the console, with every byte that is not printable ASCII, newline or tab
/// shown as '.': a terminal would act on others, 0x80 to 0x9F included.
fn print_file(path: &str) -> Result<(), vfs::Error> {
    let file = crate::fs::open(path.as_bytes(), &Credentials::ROOT, Access::Read)?;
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
        cmdline::to_printable(chunk);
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

/// What the shell knows of the programs of `run`.
struct Programs {
    /// Those started with `&` that are not yet reported.
    started: Vec<Pid>,
    /// What was typed while it waited for others.
    ahead: Ahead,
}

/// Starts the programs of `A | B | ...`, each a path and its arguments, and tells `report` the path
/// and the outcome of each. The output of one is the input of the next: a pipe as its 1 and the
/// other's 0. Every other of the descriptors 0 to 2 is the console.
///
/// No end is kept here. So if one cannot start, the one before it gets `EPIPE` and the one after
/// it the end of the data. `false` if one of them is empty; then nothing starts. They and their
/// descendants belong to `job`, and every one of them has the IDs `who`.
pub fn start_pipeline(
    job: Job,
    who: Credentials,
    command: &str,
    mut report: impl FnMut(&str, Result<Pid, SpawnError>),
) -> bool {
    let stages = || command.split('|').map(str::trim_ascii);
    if stages().any(str::is_empty) {
        return false;
    }
    let mut input = Object::Console;
    let mut stages = stages().peekable();
    while let Some(stage) = stages.next() {
        let path = stage.split_ascii_whitespace().next().unwrap_or_default();
        let (output, next) = match stages.peek().map(|_| crate::pipe::new()) {
            None => (Ok(Object::Console), Object::Console),
            Some(Some((reader, writer))) => (Ok(Object::Writer(writer)), Object::Reader(reader)),
            // The next one finds the end of the data at once: that is what the console gives.
            Some(None) => (Err(SpawnError::NoMemory), Object::Console),
        };
        let input = core::mem::replace(&mut input, next);
        report(
            path,
            output.and_then(|output| start_stage(job, who, path, stage, input, output)),
        );
    }
    true
}

/// Starts one program of a pipeline. argv[0] is the path.
fn start_stage(
    job: Job,
    who: Credentials,
    path: &str,
    words: &str,
    input: Object,
    output: Object,
) -> Result<Pid, SpawnError> {
    let mut args = proc::ArgBlock::new();
    for word in words.split_ascii_whitespace() {
        args.push(word.as_bytes())?;
    }
    let mut files = crate::process::console_files()?;
    for (number, object) in [(0, input), (1, output)] {
        files.set(number, object)?;
    }
    crate::process::spawn_in_job(
        job,
        who,
        path.as_bytes(),
        &args,
        crate::process::next_cpu(),
        files,
    )
}

/// The user `run` starts programs as, and the group of the same number.
const RUN_USER: u32 = 1000;

/// `run PATH [ARGS...] [| PATH [ARGS...]]... [&]`, and the same after `as USER[:GROUP]`: starts the
/// programs with the IDs `who`, prints their pids and, without `&`, waits until all have ended.
fn run_programs(who: Credentials, command: &str, programs: &mut Programs) {
    report_finished(&mut programs.started);
    let (command, background) = cmdline::background(command);
    if command.is_empty() {
        kprintln!("run: no path");
        return;
    }
    let mut waited = Vec::new();
    let pids = if background {
        &mut programs.started
    } else {
        &mut waited
    };
    // First, so that no program runs that the shell cannot wait for or report.
    if pids.try_reserve(command.split('|').count()).is_err() {
        kprintln!("run: {}", SpawnError::NoMemory);
        return;
    }
    let job = crate::process::new_job();
    let whole = start_pipeline(job, who, command, |path, started| match started {
        Ok(pid) => {
            kprintln!("started pid {pid}");
            pids.push(pid);
        }
        Err(e) => kprintln!("run: {path}: {e}"),
    });
    if !whole {
        kprintln!("run: a program is missing before or after |");
    }
    wait_for(&mut waited, job, &mut programs.ahead);
}

/// Waits until these programs of `job` have ended, and reports each. Their descendants may go on.
/// Ctrl-C and Ctrl-\ go to the whole job; other keys are kept.
fn wait_for(waited: &mut Vec<Pid>, job: Job, ahead: &mut Ahead) {
    loop {
        report_finished(waited);
        if waited.is_empty() {
            return;
        }
        while let Some(key) = crate::console::read_byte() {
            if let Some(signal) = ahead.typed(key) {
                let shown = if key == cmdline::CTRL_C { 'C' } else { '\\' };
                kprintln!("^{shown}");
                crate::process::signal_job(job, signal);
            }
        }
        pause();
    }
}

/// `run`: user [`RUN_USER`]. A number that is no ID starts nothing: there is no other user to fall
/// back to.
fn run_ordinary(command: &str, programs: &mut Programs) {
    if let Some(who) = Credentials::new(RUN_USER, RUN_USER, &[]) {
        run_programs(who, command, programs);
    }
}

/// `as USER[:GROUP] ...`. A bad or missing number starts nothing.
fn run_as(args: &str, programs: &mut Programs) {
    match cmdline::run_as(args) {
        Ok((who, command)) => run_programs(who, command, programs),
        Err(e) => kprintln!("as: {e}"),
    }
}

/// `kill PID [SIGNAL]`, for any process: nothing else reaches those of `&` and those whose parent
/// has ended. `kill user USER [SIGNAL]` reaches all of a user at once, so that one that keeps
/// forking does not outrun it.
fn kill(args: &str) {
    match cmdline::kill(args) {
        Ok((Target::Process(pid), signal)) => {
            if !crate::process::send(pid, signal) {
                kprintln!("kill: no process {pid}");
            }
        }
        Ok((Target::User(user), signal)) => match crate::process::signal_user(user, signal) {
            0 => kprintln!("kill: no process of user {user}"),
            n => kprintln!("kill: signalled {n} processes of user {user}"),
        },
        Err(e) => kprintln!("kill: {e}"),
    }
}

fn execute(command: &str, fdt: &Fdt, programs: &mut Programs) {
    match command.trim() {
        "" => {}
        "help" => kprintln!(
            "commands: uptime, cpus, threads, ps, timeline, mem, devices, bind PATH, unbind PATH, ls [PATH], cat PATH, run PATH [ARGS...] [| PATH [ARGS...]]... [&], as USER[:GROUP] PATH ..., kill PID [SIGNAL], kill user USER [SIGNAL], dt, date, selftest, poweroff, reboot"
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
        "ps" => ps(),
        "threads" => threads(),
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
        "kill" => kill(""),
        "as" => run_as("", programs),
        "poweroff" => crate::power::shutdown(crate::power::Action::Off),
        "reboot" => crate::power::shutdown(crate::power::Action::Reset),
        other => match other.split_once(' ') {
            Some(("unbind", path)) => report(crate::devices::unbind(path.trim())),
            Some(("bind", path)) => report(crate::devices::bind(path.trim())),
            Some(("ls", path)) => ls(path.trim()),
            Some(("cat", path)) => cat(path.trim()),
            Some(("run", words)) => run_ordinary(words, programs),
            Some(("as", args)) => run_as(args, programs),
            Some(("kill", args)) => kill(args),
            _ => kprintln!("unknown command: {other}"),
        },
    }
}
