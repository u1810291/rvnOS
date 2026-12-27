//! Liveness arithmetic for the soft watchdog (`kernel/src/watchdog.rs`, F4).
//!
//! Kept free of hardware access so the decisions are tested on the host: when is a heartbeat
//! stale, how do milliseconds map to counter values, and what does `watchdog=` on the command
//! line mean.

/// Shortest limit `watchdog=<ms>` accepts: a few 10 ms ticks, so a single late tick cannot trip it.
pub const MIN_MS: u64 = 50;

/// What `watchdog=` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Off,
    Ms(u64),
}

/// Parses the value of `watchdog=`: `off`, or a limit in milliseconds (at least [`MIN_MS`]).
/// `None` (no argument) selects `default_ms`.
pub fn parse(arg: Option<&str>, default_ms: u64) -> Result<Setting, &'static str> {
    match arg {
        None => Ok(Setting::Ms(default_ms)),
        Some("off") => Ok(Setting::Off),
        Some(v) => match v.parse::<u64>() {
            Ok(ms) if ms >= MIN_MS => Ok(Setting::Ms(ms)),
            Ok(_) => Err("limit below the minimum"),
            Err(_) => Err("not \"off\" or a number of milliseconds"),
        },
    }
}

/// Counter values in `ms` milliseconds at `freq` Hz (saturating).
pub fn ms_to_counts(ms: u64, freq: u64) -> u64 {
    u64::try_from(u128::from(ms) * u128::from(freq) / 1000).unwrap_or(u64::MAX)
}

/// Milliseconds in `counts` counter values at `freq` Hz (0 when `freq` is 0).
pub fn counts_to_ms(counts: u64, freq: u64) -> u64 {
    if freq == 0 {
        return 0;
    }
    u64::try_from(u128::from(counts) * 1000 / u128::from(freq)).unwrap_or(u64::MAX)
}

/// How long a heartbeat has been stale, if that is longer than `limit`.
///
/// `last` is the counter value the CPU stored at its latest timer interrupt (0: it has not
/// ticked yet), `now` is read by the checking CPU. The two reads race, so `last` can be newer
/// than `now`: that is a live CPU, not a stale one. A `limit` of 0 means the check is off.
pub fn stalled_for(now: u64, last: u64, limit: u64) -> Option<u64> {
    if limit == 0 || last == 0 || last >= now {
        return None;
    }
    let age = now - last;
    (age > limit).then_some(age)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_off_numbers_and_the_default() {
        assert_eq!(parse(None, 800), Ok(Setting::Ms(800)));
        assert_eq!(parse(Some("off"), 800), Ok(Setting::Off));
        assert_eq!(parse(Some("250"), 800), Ok(Setting::Ms(250)));
        assert_eq!(parse(Some("50"), 800), Ok(Setting::Ms(50)));
    }

    #[test]
    fn parse_rejects_a_limit_that_one_late_tick_could_trip() {
        assert!(parse(Some("49"), 800).is_err());
        assert!(parse(Some("0"), 800).is_err());
        assert!(parse(Some("fast"), 800).is_err());
        assert!(parse(Some("-5"), 800).is_err());
        assert!(parse(Some(""), 800).is_err());
    }

    #[test]
    fn conversions_round_trip_at_the_qemu_and_pixel_frequencies() {
        for freq in [62_500_000, 24_576_000] {
            assert_eq!(counts_to_ms(ms_to_counts(1000, freq), freq), 1000);
            assert_eq!(counts_to_ms(ms_to_counts(50, freq), freq), 50);
        }
        assert_eq!(ms_to_counts(10, 62_500_000), 625_000);
        assert_eq!(counts_to_ms(5, 0), 0);
        assert_eq!(ms_to_counts(u64::MAX, u64::MAX), u64::MAX);
    }

    #[test]
    fn a_heartbeat_is_stale_only_beyond_the_limit() {
        assert_eq!(stalled_for(1_000, 100, 800), Some(900));
        assert_eq!(
            stalled_for(900, 100, 800),
            None,
            "exactly the limit is not beyond it"
        );
        assert_eq!(stalled_for(901, 100, 800), Some(801));
    }

    #[test]
    fn a_cpu_that_has_not_ticked_yet_or_a_racing_newer_beat_is_not_stale() {
        assert_eq!(stalled_for(u64::MAX, 0, 1), None, "never ticked");
        assert_eq!(
            stalled_for(100, 500, 1),
            None,
            "the beat is newer than our read of now"
        );
        assert_eq!(stalled_for(500, 500, 1), None);
    }

    #[test]
    fn a_zero_limit_turns_the_check_off() {
        assert_eq!(stalled_for(u64::MAX, 1, 0), None);
    }
}
