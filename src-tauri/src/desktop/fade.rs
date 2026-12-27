//! Fades that Rust draws at the same time as the page draws its own.

use std::time::{Duration, Instant};

/// How long a preview takes to come and go, as the page's cards do (`--dock-fade`).
pub const FADE: Duration = Duration::from_millis(120);

#[derive(Clone, Copy)]
pub struct Fade {
    pub from: u8,
    pub to: u8,
    pub started: Instant,
}

impl Fade {
    pub fn towards(self, to: u8, now: Instant) -> Self {
        if self.to == to {
            return self;
        }
        Self {
            from: self.opacity(now),
            to,
            started: now,
        }
    }

    pub fn opacity(self, now: Instant) -> u8 {
        let (from, to) = (f64::from(self.from), f64::from(self.to));
        (from + (to - from) * ease(self.progress(now))).round() as u8
    }

    pub fn is_over(self, now: Instant) -> bool {
        self.from == self.to || self.progress(now) >= 1.0
    }

    fn progress(self, now: Instant) -> f64 {
        let elapsed = now.saturating_duration_since(self.started);
        (elapsed.as_secs_f64() / FADE.as_secs_f64()).min(1.0)
    }
}

/// The curve of the page's fades, `cubic-bezier(0.2, 0, 0, 1)` (`--motion-ease`).
fn ease(progress: f64) -> f64 {
    let bezier = |first: f64, second: f64, t: f64| {
        let rest = 1.0 - t;
        3.0 * rest * rest * t * first + 3.0 * rest * t * t * second + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if bezier(0.2, 0.0, middle) < progress {
            low = middle;
        } else {
            high = middle;
        }
    }
    bezier(0.0, 1.0, high)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fade(from: u8, to: u8) -> Fade {
        Fade {
            from,
            to,
            started: Instant::now(),
        }
    }

    #[test]
    fn the_curve_is_the_one_of_the_page() {
        for (progress, eased) in [
            (0.0, 0.0),
            (0.1, 0.156),
            (0.2, 0.5),
            (0.5, 0.878),
            (1.0, 1.0),
        ] {
            assert!(
                (ease(progress) - eased).abs() < 0.005,
                "{progress}: {}",
                ease(progress)
            );
        }
    }

    #[test]
    fn a_fade_ends_where_it_goes() {
        let fade = fade(0, u8::MAX);

        assert_eq!(fade.opacity(fade.started), 0);
        assert!(!fade.is_over(fade.started + FADE / 2));
        assert_eq!(fade.opacity(fade.started + FADE), u8::MAX);
        assert!(fade.is_over(fade.started + FADE));
    }

    #[test]
    fn a_fade_that_turns_back_goes_on_from_where_it_was() {
        let entering = fade(0, u8::MAX);
        let halfway = entering.started + FADE / 4;

        let leaving = entering.towards(0, halfway);

        assert_eq!(leaving.opacity(halfway), entering.opacity(halfway));
        assert_eq!(leaving.opacity(halfway + FADE), 0);
    }

    #[test]
    fn a_fade_that_goes_there_already_does_not_start_again() {
        let entering = fade(0, u8::MAX);

        let again = entering.towards(u8::MAX, entering.started + FADE / 2);

        assert_eq!(again.started, entering.started);
    }
}
