use std::io::{self, Write};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct RateEstimator {
    last: Instant,
    last_completed: u128,
    smoothed_rate: f64,
}

impl RateEstimator {
    pub fn new(initial_completed: u128) -> Self {
        Self {
            last: Instant::now(),
            last_completed: initial_completed,
            smoothed_rate: 0.0,
        }
    }

    pub fn sample(&mut self, completed: u128) -> f64 {
        let elapsed = self.last.elapsed().as_secs_f64();
        if elapsed > 0.0 {
            let delta = completed.saturating_sub(self.last_completed);
            let current = delta as f64 / elapsed;
            self.smoothed_rate = if self.smoothed_rate == 0.0 {
                current
            } else {
                0.25 * current + 0.75 * self.smoothed_rate
            };
        }
        self.last = Instant::now();
        self.last_completed = completed;
        self.smoothed_rate
    }

    pub fn smoothed_rate(&self) -> f64 {
        self.smoothed_rate
    }
}

pub struct Progress {
    started: Instant,
    last: Instant,
    quiet: bool,
    initial: u128,
    active_line: bool,
    rate: RateEstimator,
}
impl Progress {
    pub fn new(quiet: bool, initial: u128) -> Self {
        Self {
            started: Instant::now(),
            last: Instant::now(),
            quiet,
            initial,
            active_line: false,
            rate: RateEstimator::new(initial),
        }
    }

    pub fn update(&mut self, completed: u128, total: u128) {
        if self.quiet
            || (self.last.elapsed().as_millis() < crate::limits::PROGRESS_INTERVAL_MS
                && completed < total)
        {
            return;
        }
        let elapsed = self.started.elapsed().as_secs_f64().max(0.001);
        let processed = completed.saturating_sub(self.initial);
        let percent = completed as f64 * 100.0 / total.max(1) as f64;
        let average_rate = processed as f64 / elapsed;
        let recent_rate = self.rate.sample(completed);
        let eta = if recent_rate > 0.0 {
            let seconds = ((total.saturating_sub(completed) as f64 / recent_rate).ceil())
                .clamp(0.0, u64::MAX as f64) as u64;
            format_duration(Duration::from_secs(seconds))
        } else {
            "unknown".into()
        };
        eprint!(
            "\rProgress: {percent:6.2}% | {completed}/{total} | {average_rate:.0} avg / {recent_rate:.0} recent candidates/s | ETA: {eta}"
        );
        if completed >= total {
            eprintln!();
            self.active_line = false;
        } else {
            self.active_line = true;
            let _ = io::stderr().flush();
        }
        self.last = Instant::now();
    }

    pub fn finish(&mut self) {
        if self.active_line {
            eprintln!();
            self.active_line = false;
        }
    }
}
impl Drop for Progress {
    fn drop(&mut self) {
        self.finish();
    }
}

fn format_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    let hours = seconds / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let seconds = seconds % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rate_estimator_tracks_recent_throughput_without_negative_deltas() {
        let mut rate = RateEstimator::new(100);
        std::thread::sleep(Duration::from_millis(5));
        let first = rate.sample(200);
        assert!(first > 0.0);
        std::thread::sleep(Duration::from_millis(5));
        let second = rate.sample(150);
        assert!(second > 0.0);
        assert_eq!(second, first * 0.75);
    }

    #[test]
    fn formats_remaining_time() {
        assert_eq!(format_duration(Duration::from_secs(65)), "01:05");
        assert_eq!(format_duration(Duration::from_secs(3_661)), "01:01:01");
    }
}
