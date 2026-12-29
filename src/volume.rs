use super::*;
use std::cell::Cell;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::{
    Win32::{Media::Audio::*, System::Com::*},
    core::Interface,
};

thread_local! {pub static PAGED:Cell<bool>=const{Cell::new(false)};}
pub const PAGE: u32 = WM_APP + 89;
pub const SCROLL: u32 = WM_APP + 88;
#[derive(Clone, Copy)]
struct Region {
    origin: POINT,
    cfg: Settings,
    count: usize,
    owner: HWND,
}
thread_local! {static REGION:Cell<Option<Region>>=const{Cell::new(None)};}
unsafe extern "system" fn scroll(code: i32, w: usize, l: isize) -> isize {
    if code == HC_ACTION as i32 && w == WM_MOUSEWHEEL as usize {
        if let Some(region) = REGION.get() {
            let data = &*(l as *const MSLLHOOKSTRUCT);
            let x = (data.pt.x - region.origin.x + 576) as f32;
            let y = (data.pt.y - region.origin.y + 576) as f32;
            for i in 0..region.count {
                let (u, v, r) = node(region.cfg, i, region.count);
                if (x - u).hypot(y - v) <= r {
                    if PostMessageW(
                        region.owner,
                        SCROLL,
                        i,
                        (data.mouseData >> 16) as i16 as isize,
                    ) != 0
                    {
                        return 1;
                    }
                    break;
                }
            }
            if PAGED.get()
                && (x - 576.).hypot(y - 576.) > region.cfg.0[9] as f32 + 40.
                && PostMessageW(
                    region.owner,
                    PAGE,
                    0,
                    (data.mouseData >> 16) as i16 as isize,
                ) != 0
            {
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}
pub struct Listener(HHOOK);
impl Listener {
    pub fn installed(&self) -> bool {
        !self.0.is_null()
    }
    pub unsafe fn begin(h: HWND, origin: POINT, cfg: Settings, count: usize) -> Self {
        REGION.set(Some(Region {
            origin,
            cfg,
            count,
            owner: h,
        }));
        Self(SetWindowsHookExW(
            WH_MOUSE_LL,
            Some(scroll),
            GetModuleHandleW(null_mut()),
            0,
        ))
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        unsafe {
            REGION.set(None);
            PAGED.set(false);
            if !self.0.is_null() {
                UnhookWindowsHookEx(self.0);
            }
        }
    }
}

fn process_path(pid: u32) -> Option<String> {
    unsafe {
        if pid == 0 {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0; 4096];
        let mut len = 4096;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}
fn level(v: f32, ticks: i32) -> f32 {
    (v + ticks as f32 * 0.05).clamp(0., 1.)
}
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub percent: i32,
    pub muted: bool,
}
unsafe fn session(control: IAudioSessionControl, path: &str) -> Option<(ISimpleAudioVolume, f32)> {
    let ctrl: IAudioSessionControl2 = control.cast().ok()?;
    if ctrl.GetState().ok()? == AudioSessionStateExpired {
        return None;
    }
    let pid = ctrl.GetProcessId().ok()?;
    if !process_path(pid)?.eq_ignore_ascii_case(path) {
        return None;
    }
    let volume: ISimpleAudioVolume = ctrl.cast().ok()?;
    let v = volume.GetMasterVolume().ok()?;
    Some((volume, v))
}
unsafe fn adjust(devices: &IMMDeviceEnumerator, path: &str, ticks: i32) -> Option<Reading> {
    let outputs = devices
        .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
        .ok()?;
    let mut targets = vec![];
    for i in 0..outputs.GetCount().ok()? {
        let Ok(output) = outputs.Item(i) else {
            continue;
        };
        let Ok(manager) = output.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            continue;
        };
        let Ok(sessions) = manager.GetSessionEnumerator() else {
            continue;
        };
        for k in 0..sessions.GetCount().unwrap_or(0) {
            if let Some(pair) = sessions.GetSession(k).ok().and_then(|s| session(s, path)) {
                targets.push(pair)
            }
        }
    }
    // Snapshot all levels before writing, including sessions linked by the mixer.
    let mut result = None;
    for (vol, v) in targets {
        if ticks != 0
            && vol
                .SetMasterVolume(level(v, ticks), std::ptr::null())
                .is_err()
        {
            continue;
        }
        if let Ok(actual) = vol.GetMasterVolume() {
            let reading = Reading {
                percent: (100. * actual).round() as i32,
                muted: vol.GetMute().is_ok_and(|m| m.as_bool()),
            };
            if result.is_none_or(|old: Reading| old.percent < reading.percent) {
                result = Some(reading)
            }
        }
    }
    result
}
pub struct Mixer {
    tx: Sender<(u32, usize, String, i32)>,
    rx: Receiver<(u32, usize, Option<Reading>)>,
    generation: u32,
    remainder: i32,
    pub index: Option<usize>,
    pub reading: Option<Reading>,
    pub pending: bool,
}
impl Mixer {
    pub fn start() -> Self {
        let (tx, jobs) = channel::<(u32, usize, String, i32)>();
        let (send, rx) = channel();
        std::thread::spawn(move || unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
            {
                let devices: Option<IMMDeviceEnumerator> =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
                for (g, i, path, ticks) in jobs {
                    let reading = devices.as_ref().and_then(|d| adjust(d, &path, ticks));
                    let _ = send.send((g, i, reading));
                }
            }
            CoUninitialize();
        });
        Self {
            tx,
            rx,
            generation: 0,
            remainder: 0,
            index: None,
            reading: None,
            pending: false,
        }
    }
    pub fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.index = None;
        self.remainder = 0;
        self.reading = None;
        self.pending = false
    }
    pub fn change(&mut self, i: usize, path: &str, delta: i32) {
        if path == DESKTOP_ACTION {
            return;
        }
        if self.index != Some(i) {
            self.reset();
            self.index = Some(i);
        }
        self.remainder += delta;
        let steps = self.remainder / 120;
        self.remainder %= 120;
        if steps != 0 || self.reading.is_none() {
            self.pending = self
                .tx
                .send((self.generation, i, path.into(), steps))
                .is_ok();
        }
    }
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok((g, i, reading)) = self.rx.try_recv() {
            if g == self.generation && self.index == Some(i) {
                self.reading = reading;
                self.pending = false;
                changed = true
            }
        }
        changed
    }
}
#[test]
fn bounded() {
    assert_eq!(level(0.98, 1), 1.);
    assert_eq!(level(0.02, -1), 0.);
    assert_eq!(level(0.5, 2), 0.6)
}
#[test]
fn isolated_stream() {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        let output = devices
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .unwrap();
        let client: IAudioClient = output.Activate(CLSCTX_ALL, None).unwrap();
        let fmt = client.GetMixFormat().unwrap();
        let guid = CoCreateGuid().unwrap();
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, fmt, Some(&guid))
            .unwrap();
        CoTaskMemFree(Some(fmt.cast()));
        let control: ISimpleAudioVolume = client.GetService().unwrap();
        let original = control.GetMasterVolume().unwrap();
        let path = process_path(GetCurrentProcessId()).unwrap();
        let ticks = if original >= 0.1 { -1 } else { 1 };
        let h = CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            null_mut(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            GetModuleHandleW(null_mut()),
            null_mut(),
        );
        assert!(!h.is_null());
        let cfg = Settings::default();
        let center = POINT { x: 1200, y: 500 };
        let listener = Listener::begin(h, center, cfg, 8);
        assert!(listener.installed());
        let input = MSLLHOOKSTRUCT {
            pt: POINT {
                x: 1200 + cfg.0[9] as i32,
                y: 500,
            },
            mouseData: ((ticks * 120) as u32) << 16,
            ..zeroed()
        };
        assert_eq!(
            scroll(
                0,
                WM_MOUSEWHEEL as usize,
                (&input as *const MSLLHOOKSTRUCT) as isize
            ),
            1
        );
        drop(listener);
        let mut msg: MSG = zeroed();
        assert!(PeekMessageW(&mut msg, h, SCROLL, SCROLL, PM_REMOVE) != 0);
        assert_eq!(msg.wParam, 2);
        DestroyWindow(h);
        let mut mixer = Mixer::start();
        mixer.change(msg.wParam, &path, msg.lParam as i32);
        let result = mixer
            .rx
            .recv_timeout(std::time::Duration::from_secs(3))
            .unwrap()
            .2;
        let actual = control.GetMasterVolume().unwrap();
        control.SetMasterVolume(original, std::ptr::null()).unwrap();
        assert!(result.is_some());
        assert!((actual - level(original, ticks)).abs() < 0.001);
        assert!(adjust(&devices, "", 1).is_none());
        drop((control, client, output, devices));
        CoUninitialize();
    }
}
impl Wheel {
    pub fn show_volume(&mut self, m: &Mixer) {
        let bg = self.cfg.surface();
        let fg = ink(bg);
        let accent = self.cfg.0[8] as u32;
        self.dot(576., 576., 50., bg);
        let label = if m.reading.is_some_and(|r| r.muted) {
            tr("Silenciado", "Muted")
        } else {
            tr("Volumen", "Volume")
        };
        self.label(576., 556., label, 12., 81., fg);
        if let Some(r) = m.reading {
            self.label(576., 578., &format!("{}%", r.percent), 21., 84., fg);
            for (w, color) in [
                (68., self.cfg.0[14] as u32),
                (0.68 * r.percent as f32, accent),
            ] {
                if w > 0. {
                    self.rounded(542., 597., w, 5., 2., color, 255);
                }
            }
        } else {
            self.label(
                576.,
                580.,
                if m.pending {
                    "..."
                } else {
                    tr("Sin audio", "No audio")
                },
                14.,
                86.,
                fg,
            );
        }
    }
}
