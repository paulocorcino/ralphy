//! The load history of the machine, kept in memory and lost on restart
//! (ADR-0107 D7): the last hour at the reading interval, and the last 24
//! hours at one minute with the mean and the peak.

use std::collections::VecDeque;

/// Readings in the hour ring: 5 s apart.
pub(crate) const HOUR_POINTS: usize = 720;
/// Minute points in the day ring.
pub(crate) const DAY_POINTS: usize = 1_440;
const MINUTE_MS: u64 = 60_000;

/// One reading, as percent of the whole. `None` is a value that was unknown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Point {
    pub(crate) at_ms: u64,
    pub(crate) cpu: Option<f64>,
    pub(crate) memory: Option<f64>,
}

/// The mean and the peak of the known readings in one minute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stat {
    pub(crate) mean: f64,
    pub(crate) peak: f64,
}

/// One closed minute; `at_ms` is the start of the minute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MinutePoint {
    pub(crate) at_ms: u64,
    pub(crate) cpu: Option<Stat>,
    pub(crate) memory: Option<Stat>,
}

#[derive(Debug, Default)]
struct Sum {
    count: u32,
    total: f64,
    peak: f64,
}

impl Sum {
    fn add(&mut self, value: Option<f64>) {
        let Some(value) = value else {
            return;
        };
        self.count += 1;
        self.total += value;
        self.peak = if self.count == 1 {
            value
        } else {
            self.peak.max(value)
        };
    }

    fn stat(&self) -> Option<Stat> {
        (self.count > 0).then(|| Stat {
            mean: self.total / f64::from(self.count),
            peak: self.peak,
        })
    }
}

/// The minute that is still open: readings join it until one comes from a later minute.
#[derive(Debug)]
struct OpenMinute {
    start_ms: u64,
    cpu: Sum,
    memory: Sum,
}

impl OpenMinute {
    fn close(&self) -> MinutePoint {
        MinutePoint {
            at_ms: self.start_ms,
            cpu: self.cpu.stat(),
            memory: self.memory.stat(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct History {
    hour: VecDeque<Point>,
    day: VecDeque<MinutePoint>,
    open: Option<OpenMinute>,
}

impl History {
    pub(crate) fn push(&mut self, point: Point) {
        self.hour.push_back(point);
        if self.hour.len() > HOUR_POINTS {
            self.hour.pop_front();
        }
        let start_ms = point.at_ms - point.at_ms % MINUTE_MS;
        if self
            .open
            .as_ref()
            .is_some_and(|open| open.start_ms != start_ms)
        {
            self.close_minute();
        }
        let open = self.open.get_or_insert_with(|| OpenMinute {
            start_ms,
            cpu: Sum::default(),
            memory: Sum::default(),
        });
        open.cpu.add(point.cpu);
        open.memory.add(point.memory);
    }

    /// The readings of the last hour, oldest first.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the machine `detail` level is its first caller")
    )]
    pub(crate) fn hour(&self) -> impl Iterator<Item = &Point> {
        self.hour.iter()
    }

    /// The closed minutes of the last 24 hours, oldest first.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the machine `detail` level is its first caller")
    )]
    pub(crate) fn day(&self) -> impl Iterator<Item = &MinutePoint> {
        self.day.iter()
    }

    fn close_minute(&mut self) {
        let Some(open) = self.open.take() else {
            return;
        };
        self.day.push_back(open.close());
        if self.day.len() > DAY_POINTS {
            self.day.pop_front();
        }
    }
}
