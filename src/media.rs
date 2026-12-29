use super::*;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
#[derive(Clone, Debug)]
pub struct Player {
    pub id: String,
    pub timeline: Option<timeline::Timeline>,
    pub title: String,
    pub artist: String,
    pub cover: Option<std::sync::Arc<Pixmap>>,
    pub playing: bool,
    pub enabled: [bool; 3],
}
impl Player {
    fn from(s: &Session) -> windows::core::Result<Self> {
        let id = s.SourceAppUserModelId()?.to_string().to_lowercase();
        let info = s.GetPlaybackInfo()?;
        let controls = info.Controls()?;
        let playing = info.PlaybackStatus()? == Status::Playing;
        let props = s.TryGetMediaPropertiesAsync().and_then(|op| op.join()).ok();
        let title = props
            .as_ref()
            .and_then(|p| p.Title().ok())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let artist = props
            .as_ref()
            .and_then(|p| p.Artist().ok())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let cover = props
            .as_ref()
            .and_then(|p| cover::cover(p).ok().flatten())
            .map(std::sync::Arc::new);
        Ok(Self {
            timeline: timeline::Timeline::read(s).ok(),
            title,
            artist,
            cover,
            id,
            playing,
            enabled: [
                controls.IsPreviousEnabled()?,
                controls.IsPlayPauseToggleEnabled()?
                    || if playing {
                        controls.IsPauseEnabled()?
                    } else {
                        controls.IsPlayEnabled()?
                    },
                controls.IsNextEnabled()?,
            ],
        })
    }
    fn matches(&self, a: &App) -> bool {
        let name = a.name.to_lowercase();
        let id = &self.id;
        let aliases = match name.as_str() {
            "msedge" => &["msedge", "microsoftedge", "microsoft.microsoftedge"][..],
            "microsoft.media.player" | "music.ui" | "media.player" => {
                &["microsoft.zunemusic", "microsoft.mediaplayer"][..]
            }
            "video.ui" => &["microsoft.zunevideo"][..],
            "spotify" => &["spotifyab.spotifymusic", "spotify"][..],
            "brave" => &["bravebrowser", "brave"][..],
            "firefox" => &["firefox", "mozilla.firefox"][..],
            _ => &[][..],
        };
        let token = |s: &str| {
            id == s
                || id
                    .strip_prefix(s)
                    .is_some_and(|tail| tail.starts_with(['.', '!', '_', '-']))
        };
        token(&name)
            || aliases.iter().any(|a| token(a))
            || id == &a.path.to_lowercase()
            || (!a.path.is_empty() && id.ends_with(&format!("\\{name}.exe")))
    }
}
fn execute(s: &Session, k: usize) -> windows::core::Result<bool> {
    let info = s.GetPlaybackInfo()?;
    match k {
        0 => s.TrySkipPreviousAsync()?.join(),
        2 => s.TrySkipNextAsync()?.join(),
        _ if info.Controls()?.IsPlayPauseToggleEnabled()? => s.TryTogglePlayPauseAsync()?.join(),
        _ if info.PlaybackStatus()? == Status::Playing => s.TryPauseAsync()?.join(),
        _ => s.TryPlayAsync()?.join(),
    }
}
fn list(m: &Manager) -> windows::core::Result<Vec<(Player, Session)>> {
    let mut out = vec![];
    let sessions = m.GetSessions()?;
    for i in 0..sessions.Size()? {
        if let Ok(s) = sessions.GetAt(i) {
            if let Ok(p) = Player::from(&s) {
                out.push((p, s))
            }
        }
    }
    out.sort_by_key(|(p, _)| !p.playing);
    Ok(out)
}
pub const FAILED: u32 = WM_APP + 66;
enum Job {
    List(u32),
    Act(String, usize),
    Seek(String, String, i64),
}
pub struct Service {
    tx: Sender<Job>,
    rx: Receiver<(u32, Vec<Player>)>,
    generation: u32,
}
impl Service {
    pub fn start() -> Self {
        let (tx, jobs) = channel();
        let (send, rx) = channel();
        let thread = unsafe { GetCurrentThreadId() };
        std::thread::spawn(move || unsafe {
            if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
                return;
            }
            if let Ok(manager) = Manager::RequestAsync().and_then(|op| op.join()) {
                let mut sessions = Vec::new();
                for job in jobs {
                    match job {
                        Job::List(seq) => {
                            sessions = list(&manager).unwrap_or_default();
                            let _ =
                                send.send((seq, sessions.iter().map(|(p, _)| p.clone()).collect()));
                        }
                        Job::Seek(id, title, ticks) => {
                            let ok = sessions
                                .iter()
                                .find(|(p, _)| p.id == id && p.title == title)
                                .is_some_and(|(_, s)| {
                                    let same = s
                                        .TryGetMediaPropertiesAsync()
                                        .and_then(|op| op.join())
                                        .and_then(|m| m.Title())
                                        .is_ok_and(|v| v.to_string() == title);
                                    same && s
                                        .TryChangePlaybackPositionAsync(ticks)
                                        .and_then(|op| op.join())
                                        .unwrap_or(false)
                                });
                            if !ok {
                                PostThreadMessageW(thread, FAILED, 0, 0);
                            }
                        }
                        Job::Act(id, k) => {
                            let ok = sessions
                                .iter()
                                .find(|(p, _)| p.id == id)
                                .is_some_and(|(_, s)| execute(s, k).unwrap_or(false));
                            if !ok {
                                PostThreadMessageW(thread, FAILED, 0, 0);
                            }
                        }
                    }
                }
            }
            RoUninitialize();
        });
        Self {
            tx,
            rx,
            generation: 0,
        }
    }
    pub fn refresh(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        let _ = self.tx.send(Job::List(self.generation));
    }
    pub fn update(&self, w: &mut Wheel, apps: &[App]) -> bool {
        while let Ok((seq, sessions)) = self.rx.try_recv() {
            if seq == self.generation {
                w.players = apps
                    .iter()
                    .map(|a| sessions.iter().find(|p| p.matches(a)).cloned())
                    .collect();
                return w.players.iter().any(Option::is_some);
            }
        }
        false
    }
    pub fn seek(&self, p: &Player, r: f32) {
        if let Some(t) = p.timeline.as_ref().and_then(|v| v.target(r)) {
            let _ = self.tx.send(Job::Seek(p.id.clone(), p.title.clone(), t));
        }
    }
    pub fn act(&self, p: &Player, k: usize) {
        if p.enabled[k] {
            let _ = self.tx.send(Job::Act(p.id.clone(), k));
        }
    }
    pub fn test(&mut self, apps: &[App]) -> Option<(usize, usize, usize, usize, usize, usize)> {
        self.refresh();
        self.rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .ok()
            .map(|(_, v)| {
                (
                    v.len(),
                    v.iter().filter(|p| p.timeline.is_some()).count(),
                    v.iter()
                        .filter(|p| p.timeline.as_ref().is_some_and(|t| t.enabled))
                        .count(),
                    v.iter().filter(|p| !p.title.is_empty()).count(),
                    v.iter().filter(|p| p.cover.is_some()).count(),
                    v.iter()
                        .filter(|p| apps.iter().any(|a| p.matches(a)))
                        .count(),
                )
            })
    }
}
pub fn centers(c: Settings, i: usize, n: usize) -> [(f32, f32); 3] {
    let t = angle(i, n);
    let base = c.0[9] as f32 + if n >= 9 { 24. } else { 0. };
    std::array::from_fn(|k| {
        let delta = k as f32 - 1.;
        if c.0[15] == 1 {
            let radius = base + 72. + 118. * t.cos().abs() + 79. * t.sin().abs();
            (
                576. + radius * t.cos() + delta * 62.,
                576. + radius * t.sin() + 53.,
            )
        } else {
            let radius = base + 96.;
            let a = t + delta * 56. / radius;
            (576. + radius * a.cos(), 576. + radius * a.sin())
        }
    })
}
pub fn target(c: Settings, i: usize, n: usize, dx: f32, dy: f32) -> Option<usize> {
    centers(c, i, n)
        .iter()
        .position(|&(x, y)| (x - 576. - dx).hypot(y - 576. - dy) <= 22.)
}
impl Wheel {
    pub fn player(&self, i: usize) -> Option<&Player> {
        self.players.get(i)?.as_ref()
    }
    pub fn media_controls(&mut self, i: usize, n: usize) {
        let Some(player) = self.player(i).cloned() else {
            return;
        };
        let c = self.cfg;
        let points = centers(c, i, n);
        let (x, y, _) = node(c, i, n);
        let bg = c.surface();
        if c.0[15] == 0 {
            for (k, (u, v)) in points.iter().enumerate() {
                self.link(x, y, *u, *v, self.action == Some(k));
            }
        } else {
            let (u, v) = points[1];
            self.link(x, y, u, v - 53., false);
        }
        let card = timeline::Card::new(c, i, n);
        self.now_playing(&player, card);
        for (k, (u, v)) in points.into_iter().enumerate() {
            let active = self.action == Some(k) && player.enabled[k];
            if c.0[15] == 0 {
                self.button(u, v, 21., active)
            } else if active || k == 1 {
                self.dot(
                    u,
                    v,
                    18.5,
                    if active {
                        c.0[8] as u32
                    } else {
                        c.theme().plate
                    },
                )
            }
            let col = if !player.enabled[k] {
                0x77747a
            } else if active && c.0[15] == 1 {
                ink(c.0[8] as u32)
            } else if active {
                c.0[8] as u32
            } else {
                ink(bg)
            };
            let mut paint = Paint::default();
            paint.set_color_rgba8((col >> 16) as u8, (col >> 8) as u8, col as u8, 255);
            let dir = if k == 0 { -1. } else { 1. };
            if k == 1 && player.playing {
                for d in [-6., 2.] {
                    self.p.fill_rect(
                        tiny_skia::Rect::from_xywh(u + d, v - 8., 4., 16.).unwrap(),
                        &paint,
                        Transform::identity(),
                        None,
                    );
                }
            } else {
                let mut path = PathBuilder::new();
                path.move_to(u - 6. * dir, v - 8.);
                path.line_to(u + 7. * dir, v);
                path.line_to(u - 6. * dir, v + 8.);
                path.close();
                self.p.fill_path(
                    &path.finish().unwrap(),
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
                if k != 1 {
                    self.p.fill_rect(
                        tiny_skia::Rect::from_xywh(u + 8. * dir - 1.5, v - 8., 3., 16.).unwrap(),
                        &paint,
                        Transform::identity(),
                        None,
                    );
                }
            }
        }
    }
}
#[test]
fn buttons() {
    for mode in 0..2 {
        let mut c = Settings::default();
        c.0[15] = mode;
        for i in 0..12 {
            for (k, (x, y)) in centers(c, i, 12).into_iter().enumerate() {
                assert_eq!(target(c, i, 12, x - 576., y - 576.), Some(k))
            }
        }
    }
}
