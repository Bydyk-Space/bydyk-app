//! Hybrid logical clock.
//!
//! Every field edit gets a stamp. Stamps order edits across devices for
//! "latest edit wins" without trusting any single wall clock: a stamp is the
//! wall time, a counter that breaks ties and absorbs a clock that stands still
//! or runs backwards, and the device that made the edit.
//!
//! The text form sorts the same way the stamps compare:
//!
//! ```text
//! 0193b2c4d5e6-0000-9f8e7d6c5b4a39281706f5e4d3c2b1a0
//! └ millis ──┘ └ctr┘ └ device id ─────────────────┘
//! ```

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{Error, Result};

const MAX_MILLIS: u64 = (1 << 48) - 1;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hlc {
    // Field order matters: the derived ordering compares them top to bottom.
    millis: u64,
    counter: u16,
    device: String,
}

impl Hlc {
    pub fn millis(&self) -> u64 {
        self.millis
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    pub fn parse(text: &str) -> Result<Self> {
        let invalid = || Error::Internal(format!("not a valid clock stamp: {text:?}"));
        let mut parts = text.splitn(3, '-');
        let (Some(millis), Some(counter), Some(device)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(invalid());
        };
        if millis.len() != 12 || counter.len() != 4 || !is_device_id(device) {
            return Err(invalid());
        }
        Ok(Self {
            millis: u64::from_str_radix(millis, 16).map_err(|_| invalid())?,
            counter: u16::from_str_radix(counter, 16).map_err(|_| invalid())?,
            device: device.to_string(),
        })
    }
}

impl fmt::Display for Hlc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:012x}-{:04x}-{}",
            self.millis, self.counter, self.device
        )
    }
}

/// A device id is 32 lowercase hex digits (a UUID without dashes).
pub fn is_device_id(text: &str) -> bool {
    text.len() == 32
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn new_device_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Issues stamps for one device. Stamps from a clock only ever increase.
#[derive(Debug)]
pub struct Clock {
    device: String,
    millis: u64,
    counter: u16,
}

impl Clock {
    /// `latest` is the highest stamp already in the change log, if any, so a
    /// restarted clock continues after everything it has seen.
    pub fn new(device: impl Into<String>, latest: Option<&Hlc>) -> Result<Self> {
        let device = device.into();
        if !is_device_id(&device) {
            return Err(Error::Internal(format!(
                "not a valid device id: {device:?}"
            )));
        }
        Ok(Self {
            device,
            millis: latest.map_or(0, |hlc| hlc.millis),
            counter: latest.map_or(0, |hlc| hlc.counter),
        })
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    /// The stamp for a new local edit.
    pub fn tick(&mut self) -> Hlc {
        self.tick_at(now_millis())
    }

    pub fn tick_at(&mut self, wall_millis: u64) -> Hlc {
        let wall = wall_millis.min(MAX_MILLIS);
        if wall > self.millis {
            self.millis = wall;
            self.counter = 0;
        } else {
            self.bump();
        }
        self.stamp()
    }

    /// Takes note of a stamp from another device, so later local stamps sort after it.
    pub fn observe(&mut self, remote: &Hlc) {
        if (remote.millis, remote.counter) > (self.millis, self.counter) {
            self.millis = remote.millis;
            self.counter = remote.counter;
        }
    }

    fn bump(&mut self) {
        if let Some(next) = self.counter.checked_add(1) {
            self.counter = next;
        } else {
            self.millis += 1;
            self.counter = 0;
        }
    }

    fn stamp(&self) -> Hlc {
        Hlc {
            millis: self.millis,
            counter: self.counter,
            device: self.device.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn clock(device: &str) -> Clock {
        Clock::new(device, None).expect("valid device id")
    }

    #[test]
    fn stamps_increase_even_when_time_stands_still_or_goes_back() {
        let mut clock = clock(A);
        let first = clock.tick_at(1_000);
        let same_instant = clock.tick_at(1_000);
        let clock_went_back = clock.tick_at(500);
        let later = clock.tick_at(2_000);

        assert!(first < same_instant);
        assert!(same_instant < clock_went_back);
        assert!(clock_went_back < later);
        assert_eq!(later.millis(), 2_000);
    }

    #[test]
    fn text_form_round_trips_and_sorts_like_the_stamps() {
        let mut clock = clock(A);
        let stamps: Vec<Hlc> = [5, 5, 5, 70_000, 1 << 40]
            .into_iter()
            .map(|t| clock.tick_at(t))
            .collect();

        for stamp in &stamps {
            assert_eq!(&Hlc::parse(&stamp.to_string()).expect("parse"), stamp);
        }
        let texts: Vec<String> = stamps.iter().map(Hlc::to_string).collect();
        let mut sorted = texts.clone();
        sorted.sort();
        assert_eq!(texts, sorted);
    }

    #[test]
    fn the_same_instant_on_two_devices_gives_different_ordered_stamps() {
        let a = clock(A).tick_at(1_000);
        let b = clock(B).tick_at(1_000);
        assert_ne!(a, b);
        assert!(a < b, "ties break on device id");
    }

    #[test]
    fn local_stamps_sort_after_an_observed_remote_stamp() {
        let mut ahead = clock(B);
        let remote = ahead.tick_at(9_000);

        let mut local = clock(A);
        local.observe(&remote);
        let next = local.tick_at(1_000);
        assert!(next > remote);
    }

    #[test]
    fn a_restarted_clock_continues_after_the_log() {
        let mut first_run = clock(A);
        let last = first_run.tick_at(9_000);

        let mut second_run = Clock::new(A, Some(&last)).expect("clock");
        assert!(second_run.tick_at(1_000) > last);
    }

    #[test]
    fn counter_overflow_rolls_into_the_next_millisecond() {
        let mut clock = clock(A);
        let mut previous = clock.tick_at(1_000);
        for _ in 0..70_000 {
            let next = clock.tick_at(1_000);
            assert!(next > previous);
            previous = next;
        }
        assert_eq!(previous.millis(), 1_001);
    }

    #[test]
    fn rejects_malformed_input() {
        assert!(Hlc::parse("").is_err());
        assert!(Hlc::parse("123-0000-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").is_err());
        assert!(Hlc::parse("0000000003e8-0000-short").is_err());
        assert!(Hlc::parse("zzzzzzzzzzzz-0000-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").is_err());
        assert!(Clock::new("not-a-device", None).is_err());
    }
}
