//! Boot timeline: counter values at phase boundaries, relative to kernel entry.
//! `TIMELINE <label> <t_us> <delta_us>` lines are parsed by scripts/test-qemu.sh.

use kcore::sync::IrqCell;

const MAX: usize = 32;

struct Timeline {
    entries: [(&'static str, u64); MAX],
    len: usize,
}

static TIMELINE: IrqCell<Timeline> = IrqCell::new(Timeline {
    entries: [("", 0); MAX],
    len: 0,
});

pub fn record(label: &'static str, counter: u64) {
    TIMELINE.with(|t| {
        if let Some(slot) = t.entries.get_mut(t.len) {
            *slot = (label, counter);
            t.len += 1;
        }
    });
}

pub fn mark(label: &'static str) {
    record(label, kcore::timer::counter());
}

fn snapshot() -> ([(&'static str, u64); MAX], usize) {
    TIMELINE.with(|t| (t.entries, t.len))
}

/// Counter value at kernel entry (0 before it is recorded).
pub fn entry_counter() -> u64 {
    TIMELINE.with(|t| if t.len > 0 { t.entries[0].1 } else { 0 })
}

/// Microseconds from kernel entry to the first entry labelled `label` (0 if absent).
pub fn since_entry_us(label: &str) -> u64 {
    let (entries, len) = snapshot();
    let entries = &entries[..len];
    let (Some(first), Some(hit)) = (entries.first(), entries.iter().find(|e| e.0 == label)) else {
        return 0;
    };
    kcore::timer::ticks_to_us(hit.1.saturating_sub(first.1), kcore::timer::frequency())
}

pub fn print() {
    let (entries, len) = snapshot();
    let entries = &entries[..len];
    let freq = kcore::timer::frequency();
    let Some(&(_, t0)) = entries.first() else {
        return;
    };
    kprintln!(
        "boot timeline ({freq} Hz virtual counter; t=0 at kernel entry, T0 = {} us after counter start):",
        kcore::timer::ticks_to_us(t0, freq)
    );
    let mut prev = t0;
    for &(label, t) in entries {
        kprintln!(
            "TIMELINE {:<14} {:>8} {:>8}",
            label,
            kcore::timer::ticks_to_us(t - t0, freq),
            kcore::timer::ticks_to_us(t - prev, freq)
        );
        prev = t;
    }
}
