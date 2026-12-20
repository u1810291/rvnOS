//! Kernel command line (`/chosen/bootargs`): whitespace-separated `flag` or `key=value`.

pub struct Cmdline<'a>(&'a str);

impl<'a> Cmdline<'a> {
    pub fn new(s: &'a str) -> Self {
        Self(s)
    }

    pub fn as_str(&self) -> &'a str {
        self.0
    }

    /// Value of the first `key=value` word.
    pub fn value(&self, key: &str) -> Option<&'a str> {
        self.0
            .split_whitespace()
            .find_map(|w| w.strip_prefix(key)?.strip_prefix('='))
    }

    pub fn has(&self, flag: &str) -> bool {
        self.0
            .split_whitespace()
            .any(|w| w == flag || w.split_once('=').is_some_and(|(k, _)| k == flag))
    }
}
