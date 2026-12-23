//! The colour of the text on the menu bar. The bar is clear, so its text sits right on the
//! wallpaper, and the two ends of the bar can need different colours.

use serde::Serialize;
use ts_rs::TS;
use windows::Win32::Foundation::RECT;

use super::backdrop::{Layout, Tone, luminance};

/// Logical pixels at each end of the bar that hold text. Fixed, and not what the widgets take at
/// the moment, so that the colour never changes with the title of a song. `--bar-ink-left` and
/// `--bar-ink-right` in `src/theme/tokens.css` shade the same areas.
const LEFT: f64 = 60.0;
const RIGHT: f64 = 580.0;
/// Logical pixels between samples, about the detail that the copy of the wallpaper keeps.
const STEP: f64 = 2.0;

/// Contrast (WCAG) that text needs to be made out, and to be read with ease.
const VISIBLE: f32 = 3.0;
const EASY: f32 = 4.5;
/// Share of the wallpaper under the text that may fall short before it counts.
const TOLERATED: f32 = 0.05;
/// How many times more of the wallpaper white text may lose than black text. The page can darken the
/// wallpaper behind white text a lot, while whitening it behind black text washes its colours out.
const WHITE_HELP: f32 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct BarInk {
    pub left: Ink,
    pub right: Ink,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Ink {
    /// What the wallpaper counts as: light takes black text and dark takes white text.
    pub tone: Tone,
    /// Part of the wallpaper is too close to the colour of the text, which needs help to stand out.
    pub weak: bool,
}

/// The text colours for `bar`, a rectangle in physical screen pixels.
pub fn read(layout: &Layout, bar: RECT, scale: f64) -> BarInk {
    let half = (bar.right - bar.left) / 2;
    let physical = |length: f64| ((length * scale).round() as i32).min(half);
    let left = RECT {
        right: bar.left + physical(LEFT),
        ..bar
    };
    let right = RECT {
        left: bar.right - physical(RIGHT),
        ..bar
    };
    BarInk {
        left: choose(&luminances(layout, left, scale)),
        right: choose(&luminances(layout, right, scale)),
    }
}

fn luminances(layout: &Layout, area: RECT, scale: f64) -> Vec<f32> {
    let step = (STEP * scale).max(1.0);
    let centers = |from: i32, to: i32| {
        let count = (f64::from(to - from) / step).ceil().max(0.0) as usize;
        (0..count).map(move |i| f64::from(from) + (i as f64 + 0.5) * step)
    };
    centers(area.top, area.bottom)
        .flat_map(|y| centers(area.left, area.right).map(move |x| (x, y)))
        .map(|(x, y)| luminance(layout.color_at(x, y)))
        .collect()
}

/// White text wherever it can be made out, as on macOS: on a mid tone black has more contrast on
/// paper but looks dirty. Then black, and if neither can everywhere, the one that help saves.
fn choose(luminances: &[f32]) -> Ink {
    let white = |l: f32| 1.05 / (l + 0.05);
    let black = |l: f32| (l + 0.05) / 0.05;
    let short = |contrast: fn(f32) -> f32, needed: f32| {
        let count = luminances.iter().filter(|l| contrast(**l) < needed).count();
        count as f32 / luminances.len().max(1) as f32
    };

    let white_lost = short(white, VISIBLE);
    let black_lost = short(black, VISIBLE);
    let white_wins = white_lost <= TOLERATED
        || (black_lost > TOLERATED && white_lost <= WHITE_HELP * black_lost);
    if white_wins {
        Ink {
            tone: Tone::Dark,
            weak: short(white, EASY) > TOLERATED,
        }
    } else {
        Ink {
            tone: Tone::Light,
            weak: short(black, EASY) > TOLERATED,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::backdrop::{Image, Picture, Placement};

    const BLACK: f32 = 0.0;
    const WHITE: f32 = 1.0;
    /// A saturated red, on which black has more contrast than white.
    const RED: f32 = 0.21;

    const LIGHT: Ink = Ink {
        tone: Tone::Light,
        weak: false,
    };
    const DARK: Ink = Ink {
        tone: Tone::Dark,
        weak: false,
    };

    fn mixed(parts: &[(f32, usize)]) -> Vec<f32> {
        parts
            .iter()
            .flat_map(|(l, count)| std::iter::repeat_n(*l, *count))
            .collect()
    }

    #[test]
    fn plain_wallpapers_need_no_help() {
        assert_eq!(choose(&[BLACK; 100]), DARK);
        assert_eq!(choose(&[WHITE; 100]), LIGHT);
    }

    #[test]
    fn a_strong_mid_tone_takes_white_text_with_help() {
        assert_eq!(choose(&[RED; 100]), Ink { weak: true, ..DARK });
    }

    #[test]
    fn a_stray_highlight_changes_nothing() {
        assert_eq!(choose(&mixed(&[(BLACK, 96), (WHITE, 4)])), DARK);
    }

    #[test]
    fn a_dark_wallpaper_with_a_bright_streak_keeps_white_text() {
        assert_eq!(
            choose(&mixed(&[(0.08, 80), (WHITE, 20)])),
            Ink { weak: true, ..DARK }
        );
    }

    #[test]
    fn white_text_wins_when_both_colours_are_lost_somewhere() {
        const YELLOW: f32 = 0.8;
        assert_eq!(
            choose(&mixed(&[(0.02, 16), (YELLOW, 34), (RED, 50)])),
            Ink { weak: true, ..DARK }
        );
    }

    #[test]
    fn a_mostly_white_wallpaper_never_takes_white_text() {
        assert_eq!(
            choose(&mixed(&[(WHITE, 75), (BLACK, 25)])),
            Ink {
                weak: true,
                ..LIGHT
            }
        );
    }

    #[test]
    fn a_light_wallpaper_with_a_dark_streak_keeps_black_text() {
        assert_eq!(
            choose(&mixed(&[(WHITE, 92), (BLACK, 8)])),
            Ink {
                weak: true,
                ..LIGHT
            }
        );
    }

    #[test]
    fn fine_black_and_white_detail_needs_help() {
        assert_eq!(
            choose(&mixed(&[(BLACK, 50), (WHITE, 50)])),
            Ink { weak: true, ..DARK }
        );
    }

    #[test]
    fn nothing_under_the_text_is_not_a_crash() {
        assert_eq!(choose(&[]), DARK);
    }

    /// White on the left half and black on the right half of the monitor.
    fn halves() -> Picture {
        Picture {
            thumbnail: Image {
                width: 100,
                height: 1,
                pixels: (0..100)
                    .flat_map(|x| if x < 50 { [255; 4] } else { [0, 0, 0, 255] })
                    .collect(),
            },
            width: 1920,
            height: 1080,
        }
    }

    fn rect(left: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top: 0,
            right,
            bottom,
        }
    }

    fn layout(picture: &Picture, monitor: RECT) -> Layout<'_> {
        Layout {
            picture: Some(picture),
            placement: Placement::Stretch,
            background: [0.0; 3],
            monitor,
            desktop: monitor,
        }
    }

    #[test]
    fn each_end_of_the_bar_takes_its_own_colour() {
        let picture = halves();
        let layout = layout(&picture, rect(-1920, 0, 1080));

        let ink = read(&layout, rect(-1920, 0, 32), 1.0);

        assert_eq!((ink.left, ink.right), (LIGHT, DARK));
    }

    #[test]
    fn the_ends_never_cross_the_middle_of_a_narrow_bar() {
        let picture = halves();
        let layout = layout(&picture, rect(0, 800, 600));

        let ink = read(&layout, rect(0, 800, 64), 2.0);

        assert_eq!((ink.left, ink.right), (LIGHT, DARK));
    }
}
