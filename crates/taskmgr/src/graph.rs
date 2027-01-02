//! Readings behind the live graphs of the Processes and Performance pages.
//!
//! A graph is drawn either one step per reading or, with smooth graphs on, sliding
//! continuously like the packet engine graphs: it then runs a little behind the
//! readings, so the next one is already there and its line slides in.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Readings a graph shows.
pub const LENGTH: usize = 60;
/// Readings kept beyond that: the ones still sliding in or out at the edges.
const SPARE: usize = 10;
/// A sliding graph moves a fraction of a pixel per frame at this pace; faster looks the same.
pub const FRAME: Duration = Duration::from_millis(33);

/// How far a sliding graph runs behind readings that come every `interval`.
pub const fn lag(interval: Duration) -> Duration {
    interval.saturating_add(Duration::from_millis(500))
}

/// How to draw the graphs in this frame.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub smooth: bool,
    pub now: Instant,
    pub interval: Duration,
}

#[derive(Clone, Debug, Default)]
pub struct Track(VecDeque<(Instant, f64)>);

impl Track {
    pub fn push(&mut self, at: Instant, value: f64, interval: Duration) {
        // Opening a page reads once more right away. Measured over a moment that short, a
        // reading says little and would draw a spike.
        if self.0.back().is_some_and(|(last, _)| at.saturating_duration_since(*last) < interval / 2) {
            return;
        }
        // Readings stop while another page is open. The line then goes on where it
        // stopped, instead of showing a hole or jumping ahead.
        if let Some((last, _)) = self.0.back() {
            let extra = at.saturating_duration_since(*last).saturating_sub(lag(interval));
            if !extra.is_zero() {
                self.0.iter_mut().for_each(|point| point.0 += extra);
            }
        }
        self.0.push_back((at, value));
        while self.0.len() > LENGTH + SPARE {
            self.0.pop_front();
        }
    }

    /// The highest reading, or `minimum`.
    pub fn peak(&self, minimum: f64) -> f64 {
        self.0.iter().rev().take(LENGTH).map(|(_, value)| *value).fold(minimum, f64::max)
    }

    /// The line to draw: how far across the graph (0 to 1), and the value there.
    pub fn line(&self, view: &View) -> Vec<(f32, f64)> {
        let Some((last, _)) = self.0.back() else { return Vec::new() };
        if !view.smooth {
            let count = self.0.len().min(LENGTH);
            let across = |index: usize| if count == 1 { 1.0 } else { index as f32 / (count - 1) as f32 };
            return self.0.iter().skip(self.0.len() - count).enumerate().map(|(index, (_, value))| (across(index), *value)).collect();
        }
        // The right edge never passes the last reading: it waits there for a late one.
        let behind = lag(view.interval).saturating_sub(view.now.saturating_duration_since(*last)).as_secs_f64();
        let window = (view.interval.as_secs_f64() * (LENGTH - 1) as f64).max(0.001);
        let mut line = Vec::with_capacity(self.0.len());
        let mut previous: Option<(f64, f64)> = None;
        for (at, value) in &self.0 {
            let point = (1.0 - (last.saturating_duration_since(*at).as_secs_f64() - behind) / window, *value);
            if let Some(before) = previous {
                // Cut the line exactly at both edges of the graph.
                for edge in [0.0, 1.0] {
                    if before.0 < edge && point.0 > edge {
                        line.push((edge as f32, before.1 + (point.1 - before.1) * (edge - before.0) / (point.0 - before.0)));
                    }
                }
            }
            if point.0 > 1.0 {
                break;
            }
            if point.0 >= 0.0 {
                line.push((point.0 as f32, point.1));
            }
            previous = Some(point);
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn view(smooth: bool, now: Instant) -> View {
        View { smooth, now, interval: SECOND }
    }

    #[test]
    fn steps_fill_the_graph() {
        let start = Instant::now();
        let mut track = Track::default();
        assert!(track.line(&view(false, start)).is_empty());
        for index in 0..100 {
            track.push(start + SECOND * index, index as f64, SECOND);
        }
        let line = track.line(&view(false, start));
        assert_eq!(line.len(), LENGTH);
        assert_eq!((line[0], line[59]), ((0.0, 40.0), (1.0, 99.0)));
        assert_eq!(track.peak(0.0), 99.0);
    }

    #[test]
    fn slides_between_readings_and_waits_for_late_ones() {
        let start = Instant::now();
        let mut track = Track::default();
        for index in 0..70 {
            track.push(start + SECOND * index, index as f64, SECOND);
        }
        let end = start + SECOND * 69;
        let edge = |now| *track.line(&view(true, now)).last().unwrap();
        let (x, value) = edge(end);
        assert!((x - 1.0).abs() < 1e-5 && (value - 67.5).abs() < 1e-3);
        assert!((edge(end + SECOND / 2).1 - 68.0).abs() < 1e-3);
        assert!((edge(end + SECOND * 5).1 - 69.0).abs() < 1e-3);
        let first = track.line(&view(true, end))[0];
        assert!(first.0.abs() < 1e-5 && (first.1 - 8.5).abs() < 1e-3);
    }

    #[test]
    fn skips_an_extra_reading_right_after_another() {
        let start = Instant::now();
        let mut track = Track::default();
        track.push(start, 1.0, SECOND);
        track.push(start + SECOND / 10, 100.0, SECOND);
        track.push(start + SECOND, 2.0, SECOND);
        assert_eq!(track.line(&view(false, start)), vec![(0.0, 1.0), (1.0, 2.0)]);
    }

    #[test]
    fn goes_on_where_it_stopped_after_a_pause() {
        let start = Instant::now();
        let mut track = Track::default();
        track.push(start, 1.0, SECOND);
        track.push(start + SECOND, 2.0, SECOND);
        let later = start + SECOND * 300;
        let before = track.line(&view(true, later));
        track.push(later, 9.0, SECOND);
        let after = track.line(&view(true, later));
        assert_eq!(before.len(), after.len());
        for (a, b) in before.iter().zip(&after) {
            assert!((a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-3, "{before:?} {after:?}");
        }
    }
}
