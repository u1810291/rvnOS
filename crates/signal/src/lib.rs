//! Signals as plain values: the numbers, sets of them, what a process does with one, and the frame
//! that holds the interrupted state while a handler runs
//! (docs/design/threads-pipes-signals.md, P3.5). Who gets a signal is decided in
//! `crates/proctable`.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod frame;

pub use frame::{CONDITION_FLAGS, Frame, return_state};

/// The signals there are, with Linux's numbers (`include/uapi/asm-generic/signal.h`, v6.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Signal {
    Interrupt = 2,
    Kill = 9,
    Terminate = 15,
    ChildExit = 17,
}

impl Signal {
    /// Those a program may handle, ignore and block, the lowest number first.
    pub const CATCHABLE: [Self; 3] = [Self::Interrupt, Self::Terminate, Self::ChildExit];

    pub const fn number(self) -> u8 {
        self as u8
    }

    pub fn from_number(number: u64) -> Option<Self> {
        match number {
            2 => Some(Self::Interrupt),
            9 => Some(Self::Kill),
            15 => Some(Self::Terminate),
            17 => Some(Self::ChildExit),
            _ => None,
        }
    }
}

/// A set of signals a program may block. Bit n-1 is signal n, as in the `signal_mask` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Set(u64);

impl Set {
    pub const EMPTY: Self = Self(0);
    /// All that can be in a set. Signal 9 is not among them, so that nothing keeps it out.
    pub const ALL: Self = Self(
        Self::bit(Signal::Interrupt) | Self::bit(Signal::Terminate) | Self::bit(Signal::ChildExit),
    );

    const fn bit(signal: Signal) -> u64 {
        1 << (signal.number() - 1)
    }

    /// The set a program means. Signal 9 and unknown numbers are left out.
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits & Self::ALL.0)
    }

    pub const fn bits(self) -> u64 {
        self.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, signal: Signal) -> bool {
        self.0 & Self::bit(signal) != 0
    }

    pub const fn with(self, signal: Signal) -> Self {
        Self::from_bits(self.0 | Self::bit(signal))
    }

    pub const fn without(self, signal: Signal) -> Self {
        Self(self.0 & !Self::bit(signal))
    }

    /// Its signals, the lowest number first.
    pub fn iter(self) -> impl Iterator<Item = Signal> {
        Signal::CATCHABLE
            .into_iter()
            .filter(move |&s| self.contains(s))
    }
}

/// How a thread changes its mask, the set of signals it does not take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Block(Set),
    Unblock(Set),
    Replace(Set),
}

impl Change {
    pub fn apply(self, mask: Set) -> Set {
        match self {
            Self::Block(set) => Set(mask.0 | set.0),
            Self::Unblock(set) => Set(mask.0 & !set.0),
            Self::Replace(set) => set,
        }
    }
}

/// What a program has said is to happen with a signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Action {
    #[default]
    Default,
    Ignore,
    /// Runs the function at `entry`, which returns to `restorer`.
    Handler {
        entry: u64,
        restorer: u64,
    },
}

/// What comes of a signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// The process ends.
    End,
    Nothing,
    Handler {
        entry: u64,
        restorer: u64,
    },
}

/// The actions of one process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Actions([Action; Signal::CATCHABLE.len()]);

impl Actions {
    pub const DEFAULT: Self = Self([Action::Default; Signal::CATCHABLE.len()]);

    fn place(signal: Signal) -> Option<usize> {
        Signal::CATCHABLE.iter().position(|&s| s == signal)
    }

    /// Always the default for signal 9.
    pub fn get(&self, signal: Signal) -> Action {
        Self::place(signal).map_or(Action::Default, |at| self.0[at])
    }

    /// Sets an action and gives the one before; `None`, with nothing changed, for signal 9.
    pub fn set(&mut self, signal: Signal, action: Action) -> Option<Action> {
        let at = Self::place(signal)?;
        Some(core::mem::replace(&mut self.0[at], action))
    }

    pub fn effect(&self, signal: Signal) -> Effect {
        match (self.get(signal), signal) {
            (Action::Handler { entry, restorer }, _) => Effect::Handler { entry, restorer },
            (Action::Ignore, _) | (Action::Default, Signal::ChildExit) => Effect::Nothing,
            (Action::Default, _) => Effect::End,
        }
    }

    /// For a new program: the handlers were functions of the old one. What is ignored stays so.
    pub fn without_handlers(self) -> Self {
        Self(self.0.map(|action| match action {
            Action::Handler { .. } => Action::Default,
            other => other,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_SIGNALS: [Signal; 4] = [
        Signal::Interrupt,
        Signal::Kill,
        Signal::Terminate,
        Signal::ChildExit,
    ];
    const HANDLER: Action = Action::Handler {
        entry: 0x1000,
        restorer: 0x2000,
    };

    #[test]
    fn numbers_are_linuxs_and_come_back() {
        assert_eq!(ALL_SIGNALS.map(Signal::number), [2, 9, 15, 17]);
        for n in 0..300u64 {
            let known = Signal::from_number(n);
            assert_eq!(
                known,
                ALL_SIGNALS.into_iter().find(|s| s.number() as u64 == n)
            );
        }
        assert_eq!(Signal::from_number((1 << 32) + 2), None);
    }

    #[test]
    fn a_set_holds_no_signal_that_cannot_be_blocked() {
        let all = Set::from_bits(u64::MAX);
        assert_eq!(all.bits(), 1 << 1 | 1 << 14 | 1 << 16);
        assert_eq!(all, Set::ALL);
        assert!(all.iter().eq(Signal::CATCHABLE));
        assert_eq!(Set::EMPTY.with(Signal::Kill), Set::EMPTY);
        assert!(!all.contains(Signal::Kill));
        assert!(Set::from_bits(!Set::ALL.bits()).is_empty());
    }

    #[test]
    fn changes_of_a_mask() {
        let two = Set::EMPTY.with(Signal::Interrupt);
        let both = two.with(Signal::Terminate);
        assert_eq!(Change::Block(two).apply(both), both);
        assert_eq!(Change::Unblock(two).apply(both).bits(), 1 << 14);
        assert_eq!(Change::Replace(two).apply(both), two);
        assert_eq!(both.without(Signal::Terminate), two);
    }

    #[test]
    fn effects() {
        let mut a = Actions::DEFAULT;
        assert_eq!(
            ALL_SIGNALS.map(|s| a.effect(s)),
            [Effect::End, Effect::End, Effect::End, Effect::Nothing]
        );
        assert_eq!(a.set(Signal::Interrupt, HANDLER), Some(Action::Default));
        assert_eq!(a.set(Signal::Interrupt, Action::Ignore), Some(HANDLER));
        assert_eq!(a.effect(Signal::Interrupt), Effect::Nothing);
        assert_eq!(a.set(Signal::Kill, Action::Ignore), None);
        assert_eq!(a.effect(Signal::Kill), Effect::End);
        a.set(Signal::ChildExit, HANDLER);
        assert!(matches!(
            a.effect(Signal::ChildExit),
            Effect::Handler { entry: 0x1000, .. }
        ));
        let new = a.without_handlers();
        assert_eq!(new.get(Signal::Interrupt), Action::Ignore);
        assert_eq!(new.get(Signal::ChildExit), Action::Default);
    }
}
