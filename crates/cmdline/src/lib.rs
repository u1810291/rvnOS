//! What is typed at the kernel's debug shell, as pure code (docs/design/threads-pipes-signals.md,
//! "Shell"). The shell itself reads the console, prints and calls.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use core::fmt;

use signal::Signal;

/// Ctrl-C and Ctrl-\ as a terminal sends them.
pub const CTRL_C: u8 = 3;
pub const CTRL_BACKSLASH: u8 = 28;

/// The longest line, and how many keys typed ahead are kept.
pub const ROOM: usize = 128;

/// Makes `text` safe for a terminal, which answers some sequences as if they were typed: every
/// byte but printable ASCII, newline and tab becomes `.`, 0x80 to 0x9F included.
pub fn to_printable(text: &mut [u8]) {
    for b in text {
        if !matches!(*b, 0x20..=0x7e | b'\n' | b'\t') {
            *b = b'.';
        }
    }
}

/// The signal that a key typed while programs run sends to them.
pub fn signal_of(key: u8) -> Option<Signal> {
    match key {
        CTRL_C => Some(Signal::Interrupt),
        CTRL_BACKSLASH => Some(Signal::Kill),
        _ => None,
    }
}

/// Keys typed while programs run, for the shell to read afterwards.
#[derive(Debug)]
pub struct Ahead {
    keys: [u8; ROOM],
    /// Of the first one kept, in the ring.
    first: usize,
    len: usize,
}

impl Ahead {
    pub const fn new() -> Self {
        Self {
            keys: [0; ROOM],
            first: 0,
            len: 0,
        }
    }

    /// Takes a key typed while programs run, and gives the signal it sends them, if it is Ctrl-C or
    /// Ctrl-\. These two throw away what was typed before them, as a Linux terminal does: a list of
    /// commands that was pasted does not go on. Any other key is kept, or dropped if there is no
    /// room.
    pub fn typed(&mut self, key: u8) -> Option<Signal> {
        let signal = signal_of(key);
        if signal.is_some() {
            self.len = 0;
        } else if self.len < ROOM {
            self.keys[(self.first + self.len) % ROOM] = key;
            self.len += 1;
        }
        signal
    }

    /// The next key kept.
    pub fn next_key(&mut self) -> Option<u8> {
        self.len = self.len.checked_sub(1)?;
        let key = self.keys[self.first];
        self.first = (self.first + 1) % ROOM;
        Some(key)
    }
}

impl Default for Ahead {
    fn default() -> Self {
        Self::new()
    }
}

/// What a key did to the line, for the shell to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    Nothing,
    Added(char),
    /// The last character is gone.
    Removed,
    /// The line is complete: [`Line::text`], until [`Line::clear`].
    Entered,
    /// Ctrl-C: the line is empty now.
    Cancelled,
}

/// The line being typed: printable ASCII.
#[derive(Debug)]
pub struct Line {
    bytes: [u8; ROOM],
    len: usize,
}

impl Line {
    pub const fn new() -> Self {
        Self {
            bytes: [0; ROOM],
            len: 0,
        }
    }

    pub fn key(&mut self, key: u8) -> Edit {
        match key {
            b'\r' | b'\n' => Edit::Entered,
            CTRL_C => {
                self.clear();
                Edit::Cancelled
            }
            0x08 | 0x7f if self.len > 0 => {
                self.len -= 1;
                Edit::Removed
            }
            0x20..=0x7e if self.len < ROOM => {
                self.bytes[self.len] = key;
                self.len += 1;
                Edit::Added(char::from(key))
            }
            _ => Edit::Nothing,
        }
    }

    pub fn text(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }
}

impl Default for Line {
    fn default() -> Self {
        Self::new()
    }
}

/// `command` without a `&` as its last character, and whether there was one: then the shell does not
/// wait. Any other `&` is part of an argument.
pub fn background(command: &str) -> (&str, bool) {
    let command = command.trim_ascii();
    match command.strip_suffix('&') {
        Some(rest) => (rest.trim_ascii_end(), true),
        None => (command, false),
    }
}

/// Why the arguments of `kill` are refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KillError<'a> {
    Usage,
    /// Not a number.
    BadNumber(&'a str),
    NoSuchSignal(u64),
}

impl fmt::Display for KillError<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage => f.write_str("usage: kill PID [SIGNAL]"),
            Self::BadNumber(word) => write!(f, "{word}: not a number"),
            Self::NoSuchSignal(n) => write!(f, "no signal {n}: there are 2, 9, 15 and 17"),
        }
    }
}

/// The arguments of `kill PID [SIGNAL]`: the signal by its number, 15 if there is none.
pub fn kill(args: &str) -> Result<(u64, Signal), KillError<'_>> {
    let number = |word| str::parse(word).map_err(|_| KillError::BadNumber(word));
    let mut words = args.split_ascii_whitespace();
    let pid = number(words.next().ok_or(KillError::Usage)?)?;
    let signal = match words.next() {
        None => Signal::Terminate,
        Some(word) => {
            let n = number(word)?;
            Signal::from_number(n).ok_or(KillError::NoSuchSignal(n))?
        }
    };
    match words.next() {
        None => Ok((pid, signal)),
        Some(_) => Err(KillError::Usage),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_ahead(ahead: &mut Ahead, keys: &[u8]) {
        for &key in keys {
            assert_eq!(ahead.typed(key), None);
        }
    }

    fn kept(ahead: &mut Ahead) -> Vec<u8> {
        core::iter::from_fn(|| ahead.next_key()).collect()
    }

    #[test]
    fn only_printable_ascii_newline_and_tab_reach_a_terminal() {
        let mut text: Vec<u8> = (0..=255).collect();
        to_printable(&mut text);
        for (byte, shown) in (0..=255u8).zip(text) {
            let kept = byte == b'\n' || byte == b'\t' || (b' '..=b'~').contains(&byte);
            assert_eq!(shown, if kept { byte } else { b'.' }, "byte {byte:#x}");
        }
    }

    #[test]
    fn keys_typed_ahead_are_read_in_order_up_to_the_room() {
        let mut ahead = Ahead::new();
        assert_eq!(ahead.next_key(), None);
        // Several times, so that the ring goes round.
        for _ in 0..5 {
            type_ahead(&mut ahead, b"ls\rrun a\r");
            assert_eq!(ahead.next_key(), Some(b'l'));
            // More come while a line of the first ones runs.
            type_ahead(&mut ahead, b"ps\r");
            assert_eq!(kept(&mut ahead), b"s\rrun a\rps\r");
        }
        let many: Vec<u8> = (0..200).map(|i| b'a' + i % 26).collect();
        type_ahead(&mut ahead, &many);
        assert_eq!(kept(&mut ahead), many[..ROOM]);
        type_ahead(&mut ahead, b"x");
        assert_eq!(kept(&mut ahead), b"x");
    }

    #[test]
    fn ctrl_c_and_ctrl_backslash_throw_away_what_was_typed_before() {
        for (key, signal) in [(3, Signal::Interrupt), (28, Signal::Kill)] {
            let mut ahead = Ahead::new();
            // Full: these two are not dropped.
            type_ahead(&mut ahead, &[b'a'; ROOM + 1]);
            assert_eq!(ahead.typed(key), Some(signal));
            type_ahead(&mut ahead, b"ls\r");
            assert_eq!(kept(&mut ahead), b"ls\r");
        }
    }

    #[test]
    fn a_line_is_edited() {
        let mut line = Line::new();
        assert_eq!(line.key(0x7f), Edit::Nothing);
        assert_eq!(line.key(b'l'), Edit::Added('l'));
        assert_eq!(line.key(b'x'), Edit::Added('x'));
        assert_eq!(line.key(0x08), Edit::Removed);
        for key in [CTRL_BACKSLASH, 0, 0x1b, 0x80, 0xff, b'\t'] {
            assert_eq!(line.key(key), Edit::Nothing);
        }
        line.key(b's');
        assert_eq!(line.key(b'\r'), Edit::Entered);
        assert_eq!(line.text(), "ls");
        assert_eq!(line.key(CTRL_C), Edit::Cancelled);
        assert_eq!(line.text(), "");
        for _ in 0..ROOM {
            assert_eq!(line.key(b'a'), Edit::Added('a'));
        }
        assert_eq!(line.key(b'a'), Edit::Nothing);
        assert_eq!(line.text().len(), ROOM);
        assert_eq!(line.key(b'\n'), Edit::Entered);
        line.clear();
        assert_eq!(line.text(), "");
    }

    #[test]
    fn an_ampersand_counts_only_at_the_end() {
        for (command, want) in [
            ("/bin/a b", ("/bin/a b", false)),
            (" /bin/a b & ", ("/bin/a b", true)),
            ("/bin/a b&", ("/bin/a b", true)),
            ("/bin/a | /bin/b &", ("/bin/a | /bin/b", true)),
            ("&", ("", true)),
            ("", ("", false)),
            ("/bin/a & /bin/b", ("/bin/a & /bin/b", false)),
            ("/bin/a &&", ("/bin/a &", true)),
        ] {
            assert_eq!(background(command), want, "{command:?}");
        }
    }

    #[test]
    fn kill_takes_a_pid_and_the_number_of_a_signal() {
        assert_eq!(kill(" 12 "), Ok((12, Signal::Terminate)));
        for signal in [
            Signal::Interrupt,
            Signal::Kill,
            Signal::Terminate,
            Signal::ChildExit,
        ] {
            assert_eq!(kill(&format!("7  {}", signal.number())), Ok((7, signal)));
        }
        for args in ["", "  ", "1 2 3"] {
            assert_eq!(kill(args), Err(KillError::Usage), "{args:?}");
        }
        for (args, word) in [
            ("x", "x"),
            ("-1", "-1"),
            ("5 INT", "INT"),
            ("5 -9", "-9"),
            ("18446744073709551616", "18446744073709551616"),
        ] {
            assert_eq!(kill(args), Err(KillError::BadNumber(word)), "{args:?}");
        }
        for n in [0, 1, 3, 16, u64::MAX] {
            let args = format!("5 {n}");
            assert_eq!(kill(&args), Err(KillError::NoSuchSignal(n)));
        }
        assert_eq!(
            KillError::NoSuchSignal(3).to_string(),
            "no signal 3: there are 2, 9, 15 and 17"
        );
    }
}
