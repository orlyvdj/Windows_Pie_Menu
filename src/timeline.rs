use super::*;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use windows::Media::Control::GlobalSystemMediaTransportControlsSession as Session;
const TICKS: f64 = 10_000_000.;
#[derive(Clone, Debug)]
pub struct Timeline {
    start: i64,
    end: i64,
    position: i64,
    stamp: Instant,
    rate: f64,
    lo: i64,
    hi: i64,
    pub enabled: bool,
}
impl Timeline {
    pub fn read(session: &Session) -> windows::core::Result<Self> {
        let t = session.GetTimelineProperties()?;
        let info = session.GetPlaybackInfo()?;
        let start = t.StartTime()?.Duration;
        let end = t.EndTime()?.Duration;
        let lo = t.MinSeekTime()?.Duration.max(start);
        let hi = t.MaxSeekTime()?.Duration;
        let hi = if hi <= lo { end } else { end.min(hi) };
        let rate=if info.PlaybackStatus()?==windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing{
 info.PlaybackRate().and_then(|r|r.Value()).unwrap_or(1.).clamp(0.,16.)
 }else{0.};
        let then = t.LastUpdatedTime()?.UniversalTime;
        let now = 116444736000000000_i64
            + (SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
                / 100) as i64;
        let delta = now.saturating_sub(then);
        let age = if then > 0 && delta > 0 && delta < 864000000000 {
            delta
        } else {
            0
        };
        let pos = t
            .Position()?
            .Duration
            .saturating_add((rate * age as f64) as i64);
        Ok(Self {
            start,
            end,
            position: pos,
            rate,
            stamp: Instant::now(),
            lo,
            hi,
            enabled: info.Controls()?.IsPlaybackPositionEnabled()? && hi > lo && end > start,
        })
    }
    pub fn sample() -> Self {
        Self {
            start: 0,
            end: 2270000000,
            position: 830000000,
            stamp: Instant::now(),
            rate: 0.,
            lo: 0,
            hi: 2270000000,
            enabled: true,
        }
    }
    fn len(&self) -> i64 {
        self.end.saturating_sub(self.start).max(0)
    }
    pub fn target(&self, ratio: f32) -> Option<i64> {
        if !self.enabled || self.len() <= 0 || self.hi <= self.lo {
            return None;
        }
        Some(
            self.start
                .saturating_add((ratio.clamp(0., 1.) as f64 * self.len() as f64).round() as i64)
                .clamp(self.lo, self.hi),
        )
    }
    fn elapsed(&self) -> i64 {
        self.position
            .saturating_add((self.stamp.elapsed().as_secs_f64() * TICKS * self.rate) as i64)
            .saturating_sub(self.start)
            .clamp(0, self.len())
    }
}
fn clock(t: i64) -> String {
    let s = t.max(0) / 10_000_000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
#[derive(Clone, Copy)]
pub struct Card {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Card {
    pub fn new(c: Settings, i: usize, n: usize) -> Self {
        let (u, v) = media::centers(c, i, n)[1];
        if c.0[15] == 1 {
            Self {
                x: (u - 118.).round(),
                y: (v - 132.).round(),
                w: 236.,
                h: 158.,
            }
        } else {
            let t = angle(i, n);
            let dist = 35. + 107. * t.cos().abs() + 55. * t.sin().abs();
            Self {
                x: (u + dist * t.cos() - 107.).round(),
                y: (v + dist * t.sin() - 55.).round(),
                w: 214.,
                h: 110.,
            }
        }
    }
    pub fn contains(&self, dx: f32, dy: f32) -> bool {
        let x = dx + 576. - self.x;
        let y = dy + 576. - self.y;
        x >= -6. && x <= self.w + 6. && y >= -6. && y <= self.h + 6.
    }
    pub fn track(&self, dx: f32, dy: f32) -> bool {
        let x = dx + 576. - self.x;
        let y = dy + 576. - self.y;
        x >= 6. && x <= self.w - 6. && (y - 80.).abs() <= 10.
    }
    pub fn ratio(&self, dx: f32) -> f32 {
        ((dx + 576. - self.x - 14.) / (self.w - 28.)).clamp(0., 1.)
    }
}
impl Wheel {
    pub fn timeline(
        &mut self,
        player: &media::Player,
        x: f32,
        y: f32,
        w: f32,
        fg: u32,
        muted: u32,
    ) {
        let t = &player.timeline;
        let span = w - 28.;
        let left = x + 14.;
        let y = y + 80.;
        let len = t.as_ref().map_or(0, Timeline::len);
        let current = t.as_ref().map_or(0, |t| {
            self.scrub
                .and_then(|r| t.target(r))
                .map_or_else(|| t.elapsed(), |p| p.saturating_sub(t.start))
        });
        let ratio = if len > 0 {
            current as f32 / len as f32
        } else {
            0.
        };
        let enabled = t.as_ref().is_some_and(|t| t.enabled);
        let accent = if enabled { self.cfg.0[8] as u32 } else { muted };
        self.rounded(left, y - 2., span, 4., 2., muted, 110);
        if ratio > 0. {
            self.rounded(left, y - 2., ratio * span, 4., 2., accent, 255);
        }
        if enabled {
            self.dot(
                left + ratio * span,
                y,
                if self.scrub.is_some() { 6. } else { 4. },
                accent,
            )
        }
        let a = if len > 0 {
            clock(current)
        } else {
            "--:--".into()
        };
        let b = if len > 0 { clock(len) } else { "--:--".into() };
        self.label(left + 21., y + 15., &a, 11., 53., fg);
        self.label(x + w - 35., y + 15., &b, 11., 53., fg);
        if !enabled {
            self.label(
                x + w / 2.,
                y + 15.,
                if len == 0 {
                    tr("Sin duración", "No duration")
                } else {
                    tr("Solo lectura", "Read only")
                },
                10.,
                86.,
                muted,
            )
        }
    }
}
#[test]
fn timeline_limits() {
    let mut t = Timeline::sample();
    assert_eq!(t.target(0.5), Some(1135000000));
    assert_eq!(t.target(-0.2), Some(0));
    assert_eq!(t.target(1.3), Some(t.end));
    assert_eq!(clock(36610000000), "1:01:01");
    assert_eq!(clock(650000000), "1:05");
    t.lo = 10000;
    t.hi = 20000;
    assert_eq!(t.target(1.), Some(20000));
    t.enabled = false;
    assert_eq!(t.target(0.5), None);
}
