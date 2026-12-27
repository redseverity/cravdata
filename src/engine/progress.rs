use std::io::{self, Write};
use std::time::{Duration, Instant};

pub struct Progress {
    started: Instant,
    last: Instant,
    quiet: bool,
    initial: u128,
    active_line: bool,
}
impl Progress {
    pub fn new(quiet: bool, initial: u128) -> Self {
        Self {
            started: Instant::now(),
            last: Instant::now(),
            quiet,
            initial,
            active_line: false,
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
        let rate = processed as f64 / elapsed;
        let eta = if rate > 0.0 {
            let seconds = ((total.saturating_sub(completed) as f64 / rate).ceil())
                .clamp(0.0, u64::MAX as f64) as u64;
            format_duration(Duration::from_secs(seconds))
        } else {
            "unknown".into()
        };
        eprint!(
            "\rProgress: {percent:6.2}% | {completed}/{total} | {rate:.0} candidates/s | ETA: {eta}"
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
    fn formats_remaining_time() {
        assert_eq!(format_duration(Duration::from_secs(65)), "01:05");
        assert_eq!(format_duration(Duration::from_secs(3_661)), "01:01:01");
    }
}
