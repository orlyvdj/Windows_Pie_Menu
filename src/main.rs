#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
mod config;
mod cover;
mod demo;
mod explorer;
mod favicon;
mod keys;
mod media;
mod picker;
mod presets;
mod tabs;
mod theme;
mod thumb;
mod timeline;
mod tray;
mod volume;
use config::*;
use fontdue::Font;
use std::{
    f32::consts::{PI, TAU},
    mem::{size_of, zeroed},
    ptr::null_mut,
};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Transform};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{LibraryLoader::*, Threading::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
struct App {
    deck: tabs::Deck,
    path: String,
    name: String,
    wins: Vec<(HWND, String)>,
    icon: Option<Pixmap>,
}
const DESKTOP_ACTION: &str = "::desktop";

impl App {
    fn is_desktop(&self) -> bool {
        self.path == DESKTOP_ACTION
    }

    unsafe fn desktop() -> Self {
        let mut info: SHSTOCKICONINFO = zeroed();
        info.cbSize = size_of::<SHSTOCKICONINFO>() as u32;
        let icon = if SHGetStockIconInfo(SIID_DESKTOPPC, SHGSI_ICON, &mut info) >= 0 {
            icon_bitmap(info.hIcon)
        } else {
            None
        };
        let name = tr("Escritorio", "Desktop").to_owned();
        Self {
            deck: Default::default(),
            path: DESKTOP_ACTION.into(),
            wins: vec![(null_mut(), name.clone())],
            name,
            icon,
        }
    }
}

unsafe fn toggle_desktop() -> bool {
    use windows::Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        UI::Shell::{IShellDispatch4, Shell},
    };
    let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    if initialized.is_err() {
        return false;
    }
    let result = CoCreateInstance::<_, IShellDispatch4>(&Shell, None, CLSCTX_INPROC_SERVER)
        .and_then(|shell| shell.ToggleDesktop());
    CoUninitialize();
    result.is_ok()
}

unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> i32 {
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if IsWindowVisible(h) == 0
        || ex & WS_EX_TOOLWINDOW != 0
        || (!GetWindow(h, GW_OWNER).is_null() && ex & WS_EX_APPWINDOW == 0)
    {
        return 1;
    }
    let mut cloak = 0u32;
    DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, (&mut cloak as *mut u32).cast(), 4);
    let mut title = [0; 512];
    let n = GetWindowTextW(h, title.as_mut_ptr(), 512);
    if cloak != 0 || n == 0 || h == GetShellWindow() {
        return 1;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if proc.is_null() {
        return 1;
    }
    let mut buf = [0; 2048];
    let mut len = 2048;
    let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
    CloseHandle(proc);
    if ok == 0 {
        return 1;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    let name = std::path::Path::new(&path)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let apps = &mut *(l as *mut Vec<App>);
    let win = (h, String::from_utf16_lossy(&title[..n as usize]));
    if let Some(a) = apps.iter_mut().find(|a| a.path.eq_ignore_ascii_case(&path)) {
        a.wins.push(win)
    } else {
        apps.push(App {
            deck: Default::default(),
            path,
            name,
            wins: vec![win],
            icon: icon(r"C:\Windows\System32\notepad.exe"),
        })
    }
    1
}
struct Dib {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    data: *mut u8,
}
impl Dib {
    unsafe fn new(n: i32) -> Self {
        Self::rect(n, n)
    }
    unsafe fn rect(n: i32, height: i32) -> Self {
        let dc = CreateCompatibleDC(null_mut());
        let mut b: BITMAPINFO = zeroed();
        b.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        b.bmiHeader.biWidth = n;
        b.bmiHeader.biHeight = -height;
        b.bmiHeader.biPlanes = 1;
        b.bmiHeader.biBitCount = 32;
        let mut data = null_mut();
        let bmp = CreateDIBSection(dc, &b, DIB_RGB_COLORS, &mut data, null_mut(), 0);
        assert!(!data.is_null());
        let old = SelectObject(dc, bmp);
        Self {
            dc,
            bmp,
            old,
            data: data.cast(),
        }
    }
}
impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
unsafe fn icon(path: &str) -> Option<Pixmap> {
    let mut info: SHFILEINFOW = zeroed();
    if SHGetFileInfoW(
        wide(path).as_ptr(),
        0,
        &mut info,
        size_of::<SHFILEINFOW>() as u32,
        SHGFI_ICON,
    ) == 0
    {
        return None;
    }
    icon_bitmap(info.hIcon)
}
unsafe fn icon_bitmap(handle: HICON) -> Option<Pixmap> {
    if handle.is_null() {
        return None;
    }
    let d = Dib::new(48);
    std::ptr::write_bytes(d.data, 0, 48 * 48 * 4);
    DrawIconEx(d.dc, 0, 0, handle, 48, 48, 0, null_mut(), DI_NORMAL);
    DestroyIcon(handle);
    GdiFlush();
    let mut p = Pixmap::new(48, 48)?;
    p.data_mut()
        .copy_from_slice(std::slice::from_raw_parts(d.data, 48 * 48 * 4));
    for c in p.data_mut().chunks_exact_mut(4) {
        c.swap(0, 2);
        c[3] = *c.iter().max().unwrap()
    }
    Some(p)
}
fn angle(i: usize, n: usize) -> f32 {
    PI / 2. + TAU * (i as f32 - (n / 2) as f32) / n as f32
}
fn spread(n: usize) -> f32 {
    0.62_f32.min(PI / (n - 1) as f32)
}
#[derive(Default, Copy, Clone, PartialEq, Debug)]
struct Pick {
    app: Option<usize>,
    child: Option<usize>,
}
impl Pick {
    #[cfg(test)]
    fn update(&mut self, x: f32, y: f32, apps: &[App]) {
        self.moved(x, y, apps, Settings::default())
    }
    fn moved(&mut self, x: f32, y: f32, apps: &[App], cfg: Settings) {
        let r = x.hypot(y);
        if r < cfg.0[6] as f32 || apps.is_empty() {
            *self = Self::default();
            return;
        }
        let t = y.atan2(x);
        if self.child.is_none() || r < cfg.0[7] as f32 - 29. {
            let i = (((t - angle(0, apps.len())).rem_euclid(TAU) / TAU * apps.len() as f32).round()
                as usize)
                % apps.len();
            self.app = Some(i);
            self.child = None;
            if r < cfg.0[7] as f32 || !apps[i].expandable() {
                return;
            }
        }
        let i = self.app.unwrap();
        let n = apps[i].wins.len().min(tabs::PAGE);
        let delta = (t - apps[i].fan_angle(i, apps.len()) + PI).rem_euclid(TAU) - PI;
        self.child = Some(
            (delta / apps[i].step(n) + (n - 1) as f32 / 2.)
                .round()
                .clamp(0., (n - 1) as f32) as usize,
        );
    }
}
fn node(c: Settings, i: usize, n: usize) -> (f32, f32, f32) {
    let t = angle(i, n);
    let base = c.0[9] as f32;
    let offset = if n >= 9 { 24. } else { 0. };
    let radius = base + if i % 2 == 1 { offset } else { 0. };
    let chord = (2. * base * (PI / n.max(4) as f32).sin()).hypot(offset);
    let r = (c.0[10] as f32 * 0.66 + 6.)
        .min(chord / 2. - 3.)
        .min(if n % 2 == 1 {
            base * (PI / n.max(4) as f32).sin() - 2.
        } else {
            f32::MAX
        })
        .min(base - 55.);
    (576. + radius * t.cos(), 576. + radius * t.sin(), r)
}
fn hit(c: Settings, apps: &[App], pick: Pick, x: f32, y: f32) -> Option<(usize, Option<usize>)> {
    if let (Some(i), Some(_)) = (pick.app, pick.child) {
        let n = apps[i].wins.len().min(tabs::PAGE);
        for j in 0..n {
            let (u, v, w, h) = apps[i].card(c, apps[i].fan_angle(i, apps.len()), n, j);
            if (u..u + w).contains(&(x as i32)) && (v..v + h).contains(&(y as i32)) {
                return Some((i, Some(j)));
            }
        }
    }
    for i in 0..apps.len() {
        let (u, v, r) = node(c, i, apps.len());
        if (x - u).hypot(y - v) <= r {
            return Some((i, None));
        }
    }
    None
}
struct Wheel {
    scrub: Option<f32>,
    players: Vec<Option<media::Player>>,
    action: Option<usize>,
    cfg: Settings,
    p: Pixmap,
    font: Font,
    backdrop: Option<Dib>,
}
impl Wheel {
    fn new() -> Self {
        Self {
            players: vec![],
            backdrop: None,
            scrub: None,
            action: None,
            cfg: Settings::default(),
            p: Pixmap::new(1152, 1152).unwrap(),
            font: Font::from_bytes(
                std::fs::read(
                    std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap())
                        .join("Fonts/segoeui.ttf"),
                )
                .unwrap(),
                Default::default(),
            )
            .unwrap(),
        }
    }
    fn dot(&mut self, x: f32, y: f32, r: f32, c: u32) {
        let mut paint = Paint::default();
        paint.set_color_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, 255);
        self.p.fill_path(
            &PathBuilder::from_circle(x, y, r).unwrap(),
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    fn link(&mut self, x: f32, y: f32, u: f32, v: f32, active: bool) {
        let color = if active {
            self.cfg.0[8]
        } else {
            self.cfg.0[13]
        };
        let (width, transparency) = if active {
            (self.cfg.0[31], self.cfg.0[33])
        } else {
            (self.cfg.0[32], self.cfg.0[34])
        };
        if transparency == 100 {
            return;
        }
        let alpha = ((100 - transparency) * 255 / 100) as u8;
        let mut paint = Paint::default();
        paint.set_color_rgba8((color >> 16) as u8, (color >> 8) as u8, color as u8, alpha);
        if self.cfg.0[27] == 1 {
            let rgba = |rgb: usize| {
                tiny_skia::Color::from_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, alpha)
            };
            let angle = (self.cfg.0[30] as f32).to_radians();
            let (sin, cos) = angle.sin_cos();
            let (dx, dy) = ((u - x) * 0.5, (v - y) * 0.5);
            let (gx, gy) = (dx * cos - dy * sin, dx * sin + dy * cos);
            let (cx, cy) = ((x + u) * 0.5, (y + v) * 0.5);
            if let Some(shader) = tiny_skia::LinearGradient::new(
                tiny_skia::Point::from_xy(cx - gx, cy - gy),
                tiny_skia::Point::from_xy(cx + gx, cy + gy),
                vec![
                    tiny_skia::GradientStop::new(0., rgba(color)),
                    tiny_skia::GradientStop::new(1., rgba(self.cfg.0[28])),
                ],
                tiny_skia::SpreadMode::Pad,
                Transform::identity(),
            ) {
                paint.shader = shader;
            }
        }
        let mut path = PathBuilder::new();
        path.move_to(x, y);
        path.line_to(u, v);
        self.p.stroke_path(
            &path.finish().unwrap(),
            &paint,
            &tiny_skia::Stroke {
                width: width as f32 / 10.,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    }
    fn button(&mut self, x: f32, y: f32, r: f32, on: bool) {
        let bg = self.cfg.surface();
        let edge = if self.cfg.outline() {
            self.cfg.0[if on { 8 } else { 14 }] as u32
        } else {
            bg
        };
        if let Some(corner) = self.cfg.node_corner() {
            let outer = r * 0.81;
            let inset = if on { 2.5 } else { 1.3 };
            let inner = outer - inset;
            self.rounded(
                x - outer,
                y - outer,
                2. * outer,
                2. * outer,
                outer * corner,
                edge,
                255,
            );
            self.rounded(
                x - inner,
                y - inner,
                2. * inner,
                2. * inner,
                inner * corner,
                bg,
                255,
            );
            if self.cfg.0[12] == 4 && self.cfg.outline() {
                self.rounded(
                    x - inner * 0.52,
                    y - inner + 2.,
                    inner * 1.04,
                    1.2,
                    0.6,
                    0xffffff,
                    205,
                );
            }
        } else {
            self.dot(x, y, r, edge);
            self.dot(x, y, r - if on { 2.5 } else { 1.4 }, bg);
            if on && self.cfg.outline() {
                self.dot(x, y, r - 4., edge);
                self.dot(x, y, r - 5., bg);
            }
        }
    }
    fn label(&mut self, x: f32, y: f32, s: &str, size: f32, max: f32, c: u32) {
        let mut chars: Vec<_> = s.chars().take(80).collect();
        let width = |v: &[char]| {
            v.iter()
                .map(|&ch| self.font.metrics(ch, size).advance_width)
                .sum::<f32>()
        };
        if width(&chars) > max {
            while !chars.is_empty() && width(&chars) > max - size {
                chars.pop();
            }
            chars.push('…')
        }
        let mut left = x - width(&chars) / 2.;
        for ch in chars {
            let (m, mask) = self.font.rasterize(ch, size);
            for (i, a) in mask.into_iter().enumerate() {
                if a == 0 {
                    continue;
                }
                let u = left.round() as i32 + m.xmin + (i % m.width) as i32;
                let v = (y + size * 0.35) as i32 - m.ymin - m.height as i32 + (i / m.width) as i32;
                if !(0..1152).contains(&u) || !(0..1152).contains(&v) {
                    continue;
                }
                let j = ((v * 1152 + u) * 4) as usize;
                let alpha = self.p.data()[j + 3] as u32;
                self.p.data_mut()[j + 3] = (a as u32 + alpha * (255 - a as u32) / 255) as u8;
                for (k, b) in [(c >> 16) as u8, (c >> 8) as u8, c as u8]
                    .iter()
                    .enumerate()
                {
                    let dst = &mut self.p.data_mut()[j + k];
                    *dst = ((*dst as u32 * (255 - a as u32) + *b as u32 * a as u32) / 255) as u8;
                }
            }
            left += m.advance_width;
        }
    }
    fn render(&mut self, apps: &[App], pick: Pick) {
        self.p.data_mut().fill(0);
        let cfg = self.cfg;
        let bg = cfg.surface();
        let fg = ink(bg);
        let highlight = if ink(cfg.0[8] as u32) == ink(bg) {
            fg
        } else {
            cfg.0[8] as u32
        };
        for i in 0..apps.len() {
            let (x, y, _) = node(cfg, i, apps.len());
            self.link(576., 576., x, y, pick.app == Some(i));
            if let Some(j) = pick.child.filter(|_| pick.app == Some(i)) {
                let (x, y) = if apps[i].deck.parent.is_some() {
                    self.parents(&apps[i], i, apps.len(), x, y, fg, false)
                } else {
                    (x, y)
                };
                let n = apps[i].wins.len().min(tabs::PAGE);
                for k in 0..n {
                    let (u, v, w, h) = apps[i].card(cfg, apps[i].fan_angle(i, apps.len()), n, k);
                    self.link(x, y, (u + w / 2) as f32, (v + h / 2) as f32, j == k);
                }
            }
        }
        if let Some(i) = pick
            .app
            .filter(|&i| pick.child.is_some() && apps[i].deck.parent.is_some())
        {
            let (x, y, _) = node(cfg, i, apps.len());
            self.parents(&apps[i], i, apps.len(), x, y, fg, true);
        }
        if let Some(i) = pick.app.filter(|_| pick.child.is_none()) {
            self.media_controls(i, apps.len());
        }
        for (i, a) in apps.iter().enumerate() {
            let t = a.fan_angle(i, apps.len());
            let (x, y, r) = node(cfg, i, apps.len());
            self.button(x, y, r, pick.app == Some(i));
            if let Some(p) = &a.icon {
                let size = (cfg.0[10] as f32).min((r - 5.) * 1.41);
                self.p.draw_pixmap(
                    0,
                    0,
                    p.as_ref(),
                    &PixmapPaint {
                        quality: tiny_skia::FilterQuality::Bilinear,
                        ..Default::default()
                    },
                    Transform::from_row(
                        size / 48.,
                        0.,
                        0.,
                        size / 48.,
                        x - size / 2.,
                        y - size / 2.,
                    ),
                    None,
                )
            } else {
                self.label(x, y, &a.name, 12., r * 1.6, fg)
            }
            if a.expandable() {
                self.dot(x + r * 0.73, y - r * 0.73, 11., self.cfg.0[8] as u32);
                self.label(
                    x + r * 0.73,
                    y - r * 0.73,
                    &a.total().to_string(),
                    13.,
                    21.,
                    ink(cfg.0[8] as u32),
                );
                if let Some(j) = pick.child.filter(|_| pick.app == Some(i)) {
                    let n = a.wins.len().min(tabs::PAGE);
                    for k in 0..n {
                        let (u, v, w, h) = a.card(cfg, t, n, k);
                        let (x, y, w, h) = (u as f32, v as f32, w as f32, h as f32);
                        for (d, c) in [
                            (
                                0.,
                                if !cfg.outline() {
                                    bg
                                } else if j == k {
                                    self.cfg.0[8] as u32
                                } else {
                                    self.cfg.0[14] as u32
                                },
                            ),
                            (if j == k { 3. } else { 1.5 }, bg),
                        ] {
                            self.rounded(
                                x + d,
                                y + d,
                                w - 2. * d,
                                h - 2. * d,
                                (cfg.thumbnail_corner() - d).max(0.),
                                c,
                                255,
                            );
                        }
                        if let Some(tab) = a.tab(k) {
                            self.tab_card(x, y, w, h, tab, j == k, fg);
                            continue;
                        }
                        self.label(
                            x + w / 2.,
                            y + h - 11.,
                            &a.caption(k),
                            11.,
                            w - 9.,
                            if j == k { highlight } else { fg },
                        );
                    }
                }
            }
        }
        self.button(576., 576., 51., false);
        if let Some(i) = pick.app {
            let a = &apps[i];
            let title = if let (Some(k), Some(player)) = (self.action, self.player(i)) {
                if !player.enabled[k] {
                    tr("No disponible", "Unavailable")
                } else {
                    match k {
                        0 => tr("Anterior", "Previous"),
                        2 => tr("Siguiente", "Next"),
                        _ if player.playing => tr("Pausa", "Pause"),
                        _ => tr("Reproducir", "Play"),
                    }
                }
            } else if let Some(p) = self.player(i).filter(|_| pick.child.is_none()) {
                if p.playing {
                    tr("En curso", "Playing")
                } else {
                    tr("En pausa", "Paused")
                }
            } else {
                &a.wins[pick.child.unwrap_or(0)].1
            };
            let title = title.to_owned();
            let heading = if pick.child.is_some() && a.pages() > 1 {
                format!(
                    "{} {}/{}",
                    tr("Pág.", "Page"),
                    a.deck.offset / tabs::PAGE + 1,
                    a.pages()
                )
            } else if let Some(k) = pick.child.and_then(|k| a.tab(k)) {
                if k.selected {
                    tr("Activa", "Active").into()
                } else {
                    tr("Pestaña", "Tab").into()
                }
            } else {
                a.name.clone()
            };
            self.label(576., 560., &heading, 14., 86., highlight);
            let mut parts = title.chars();
            let first: String = parts.by_ref().take(12).collect();
            self.label(576., 579., &first, 12., 92., fg);
            self.label(576., 594., &parts.collect::<String>(), 11., 81., fg)
        } else {
            self.label(576., 568., "Windows", 16., 90., fg);
            self.label(576., 590., "Pie Menu", 12., 80., highlight)
        }
    }
}

unsafe fn scan() -> Vec<App> {
    let mut apps: Vec<App> = vec![];
    EnumWindows(Some(collect), (&mut apps as *mut Vec<App>) as isize);
    apps.truncate(11);
    apps.sort_by_key(|a| a.name.to_lowercase());
    for a in &mut apps {
        a.icon = icon(&a.path)
    }
    let total = apps.len() + 1;
    apps.insert(total / 2, App::desktop());
    apps
}
unsafe fn show(h: HWND, d: &Dib, w: &Wheel, o: POINT) -> bool {
    let bytes = std::slice::from_raw_parts_mut(d.data, 1152 * 1152 * 4);
    bytes.copy_from_slice(w.p.data());
    if w.cfg.opacity() == 255 {
        for pixel in bytes.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
    } else {
        let [_, red, green, blue] = w.cfg.surface().to_be_bytes();
        let opacity = u16::from(w.cfg.opacity());
        let backdrop = w
            .backdrop
            .as_ref()
            .map(|dib| std::slice::from_raw_parts(dib.data, bytes.len()));
        for (index, pixel) in bytes.chunks_exact_mut(4).enumerate() {
            pixel.swap(0, 2);
            if pixel == [blue, green, red, 255] {
                for (channel, fill) in [blue, green, red].into_iter().enumerate() {
                    let tint = u16::from(fill) * opacity;
                    let behind = backdrop.map_or(0, |image| u16::from(image[index * 4 + channel]));
                    pixel[channel] = ((tint + behind * (255 - opacity)) / 255) as u8;
                }
                if backdrop.is_none() {
                    pixel[3] = w.cfg.opacity();
                }
            }
        }
    }
    let ok = UpdateLayeredWindow(
        h,
        null_mut(),
        &POINT {
            x: o.x - 576,
            y: o.y - 576,
        },
        &SIZE { cx: 1152, cy: 1152 },
        d.dc,
        &POINT { x: 0, y: 0 },
        0,
        &BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        },
        ULW_ALPHA,
    );
    ShowWindow(h, SW_SHOWNOACTIVATE);
    ok != 0
}
unsafe fn origin(cfg: Settings, apps: &[App]) -> POINT {
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    let mut m: MONITORINFO = zeroed();
    m.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut m);
    let b = m.rcMonitor;
    let extent = apps
        .iter()
        .filter(|a| a.expandable())
        .map(|a| {
            let (b, s, w) = thumb::layout(cfg, a.wins.len().min(tabs::PAGE));
            (b + s + w / 2.).ceil() as i32
        })
        .max()
        .unwrap_or(0)
        .max(cfg.0[9] as i32 + if cfg.0[15] == 1 { 356 } else { 374 })
        .max(if cfg.0[20] == 0 { 550 } else { 0 });
    let fit = |v: i32, a: i32, b: i32| {
        if b - a >= 2 * extent {
            v.clamp(a + extent, b - extent)
        } else {
            (a + b) / 2
        }
    };
    let x = fit(p.x, b.left, b.right);
    let y = fit(p.y, b.top, b.bottom);
    if x != p.x || y != p.y {
        SetCursorPos(x, y);
        GetCursorPos(&mut p);
    }
    p
}
unsafe fn request_close(target: HWND) -> bool {
    !target.is_null() && IsWindow(target) != 0 && PostMessageW(target, WM_CLOSE, 0, 0) != 0
}
unsafe fn verify_close(h: HWND, cfg: Settings, wheel: &mut Wheel, d: &Dib) {
    let class = wide("WindowsPieRust");
    let make = || {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            null_mut(),
            WS_POPUP,
            0,
            0,
            150,
            90,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null_mut()),
            null_mut(),
        )
    };
    let a = make();
    let b = make();
    assert!(!a.is_null() && !b.is_null());
    let mut apps = [App {
        deck: Default::default(),
        path: String::new(),
        name: "Test".into(),
        icon: None,
        wins: vec![(a, "A".into()), (b, "B".into())],
    }];
    let pick = Pick {
        app: Some(0),
        child: Some(0),
    };
    let origin = POINT { x: 576, y: 576 };
    wheel.render(&apps, pick);
    assert!(show(h, d, wheel, origin));
    let (x, y, _) = node(cfg, 0, 1);
    assert_eq!(hit(cfg, &apps, pick, x, y), Some((0, None)));
    assert_eq!(
        WindowFromPoint(POINT {
            x: x as i32,
            y: y as i32
        }),
        h
    );
    let previews = thumb::open(cfg, h, &apps, 0, origin);
    let (u, v, w, t) = thumb::card(cfg, angle(0, 1), 2, 1);
    let pt = POINT {
        x: u + w / 2,
        y: v + t / 2 - 7,
    };
    let which = WindowFromPoint(pt);
    assert!(which == h || GetWindow(which, GW_OWNER) == h);
    let (i, k) = hit(cfg, &apps, pick, pt.x as f32, pt.y as f32).unwrap();
    assert_eq!(k, Some(1));
    drop(previews);
    assert!(request_close(apps[i].wins[k.unwrap()].0));
    let mut msg = zeroed();
    assert!(PeekMessageW(&mut msg, b, WM_CLOSE, WM_CLOSE, PM_REMOVE) != 0);
    DispatchMessageW(&msg);
    assert!(IsWindow(b) == 0 && IsWindow(a) != 0);
    apps[0].wins.pop();
    assert_eq!(hit(cfg, &apps, Pick::default(), x, y), Some((0, None)));
    assert!(request_close(a));
    assert!(PeekMessageW(&mut msg, a, WM_CLOSE, WM_CLOSE, PM_REMOVE) != 0);
    DispatchMessageW(&msg);
    assert!(IsWindow(a) == 0);
}
fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut wheel = Wheel::new();
        if std::env::args().any(|x| x == "--tab-probe") {
            tabs::probe(&scan());
            return;
        }
        let class = wide("WindowsPieRust");
        let existing = FindWindowW(class.as_ptr(), class.as_ptr());
        if !existing.is_null() {
            if std::env::args().any(|a| a == "--smoke") {
                std::process::exit(3)
            }
            PostMessageW(existing, OPEN, 0, 0);
            return;
        }
        let inst = GetModuleHandleW(null_mut());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray::proc),
            hIcon: LoadIconW(inst, 101 as _),
            hInstance: inst,
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            1152,
            1152,
            null_mut(),
            null_mut(),
            inst,
            null_mut(),
        );
        assert!(!h.is_null());
        let d = Dib::new(1152);
        let smoke = std::env::args().any(|a| a == "--smoke");
        let down = |k: u16| GetAsyncKeyState(k as i32) < 0;
        let mut cfg = Settings::load();
        let panel = Panel::new();
        let mut views = Vec::new();
        if std::env::args().any(|a| a == "--panel-preview") {
            for theme in 0..5 {
                cfg.0[12] = theme % 2;
                if theme == 3 {
                    SendMessageW(panel.h, WM_COMMAND, 502, GetDlgItem(panel.h, 502) as isize);
                    SendMessageW(panel.h, WM_COMMAND, 501, GetDlgItem(panel.h, 501) as isize);
                    SendMessageW(panel.h, WM_COMMAND, 503, GetDlgItem(panel.h, 503) as isize);
                }
                if theme == 4 {
                    cfg.0[15] = 1;
                }
                if theme == 2 {
                    SendMessageW(panel.h, WM_COMMAND, 502, GetDlgItem(panel.h, 502) as isize);
                }
                panel.fill(cfg);
                ShowWindow(panel.h, SW_SHOWNOACTIVATE);
                if theme == 1 {
                    panel.check_monitors(cfg);
                    SendMessageW(panel.h, WM_COMMAND, 501, GetDlgItem(panel.h, 501) as isize);
                }
                RedrawWindow(
                    panel.h,
                    null_mut(),
                    null_mut(),
                    RDW_UPDATENOW | RDW_ALLCHILDREN | RDW_INVALIDATE | RDW_ERASE,
                );
                DwmFlush();
                let mut bounds = zeroed();
                GetClientRect(panel.h, &mut bounds);
                let (w, h) = (bounds.right, bounds.bottom);
                let side = w.max(h);
                let d = Dib::new(side);
                let dc = GetDC(panel.h);
                BitBlt(d.dc, 0, 0, w, h, dc, 0, 0, SRCCOPY);
                GdiFlush();
                ReleaseDC(panel.h, dc);
                let mut pix = Pixmap::new(w as u32, h as u32).unwrap();
                for (row, line) in pix.data_mut().chunks_mut(w as usize * 4).enumerate() {
                    line.copy_from_slice(std::slice::from_raw_parts(
                        d.data.add(row * side as usize * 4),
                        w as usize * 4,
                    ));
                    for c in line.chunks_mut(4) {
                        c.swap(0, 2);
                        c[3] = 255
                    }
                }
                pix.save_png(format!("panel-{theme}.png")).unwrap();
                if theme == 4 {
                    panel.verify_drag();
                }
            }
            return;
        }
        let conflicts = cfg.register(h);
        if !conflicts.is_empty() {
            if smoke {
                std::process::exit(2)
            }
            alert(panel.h, &conflicts);
            panel.show(cfg);
        }
        let mut key = VK_SPACE;
        let mut mods = MOD_CONTROL;
        wheel.cfg = cfg;
        if smoke {
            let mut check = media::Service::start();
            let count = check.test(&scan());
            std::fs::write("target/media-check.txt", format!("{count:?}")).unwrap();
            let apps = scan();
            assert!(!apps.is_empty());
            let old = GetForegroundWindow();
            wheel.render(&apps, Pick::default());
            assert!(show(h, &d, &wheel, POINT { x: 350, y: 350 }));
            panel.fill(cfg);
            assert_eq!(panel.read(), Some(cfg));
            let mut sample = App {
                deck: Default::default(),
                path: String::new(),
                name: "Windows".into(),
                icon: None,
                wins: apps
                    .iter()
                    .filter(|app| !app.is_desktop())
                    .flat_map(|a| a.wins.iter().cloned())
                    .take(3)
                    .collect(),
            };
            assert!(!sample.wins.is_empty());
            sample.wins.push(sample.wins[0].clone());
            let count = sample.wins.len();
            let sample = [sample];
            wheel.render(
                &sample,
                Pick {
                    app: Some(0),
                    child: Some(0),
                },
            );
            assert!(show(h, &d, &wheel, POINT { x: 350, y: 350 }));
            let testviews = thumb::open(cfg, h, &sample, 0, POINT { x: 350, y: 350 });
            assert_eq!(testviews.len(), count);
            DwmFlush();
            drop(testviews);
            thumb::verify(h);
            verify_close(h, cfg, &mut wheel, &d);
            let mut next = cfg;
            next.0[0] = 6;
            next.0[1] = 7;
            assert_ne!(
                RegisterHotKey(panel.h, 12, MOD_CONTROL | MOD_SHIFT | MOD_ALT, VK_F7 as u32),
                0
            );
            assert!(!next.bind(h));
            UnregisterHotKey(panel.h, 12);
            assert!(cfg.bind(h));
            keys::verify(h, panel.h, cfg);
            let icon = tray::Tray::new(h);
            assert!(icon.present());
            drop(icon);
            assert!(IsWindowVisible(h) != 0 && old == GetForegroundWindow());
            views.clear();
            ShowWindow(h, SW_HIDE);
            DestroyWindow(h);
            return;
        }
        let mut tabs = tabs::Service::start();
        let mut media = media::Service::start();
        let mut mixer = volume::Mixer::start();
        let mut listener: Option<volume::Listener> = None;
        let mut refreshed = std::time::Instant::now();
        let mut shortcut = explorer::Shortcut::default();
        let hook_error = tr("No se pudo activar Win + E.", "Could not enable Win + E.");
        if !shortcut.set(cfg) {
            alert(panel.h, hook_error);
        }
        if !tray::initialize_startup() {
            alert(
                panel.h,
                tr(
                    "No se pudo configurar el inicio automático.",
                    "Could not configure startup.",
                ),
            );
        }
        let tray = tray::Tray::new(h);
        let mut focus = keys::Focus::new();
        focus.update(h, cfg, true);
        let mut msg: MSG = zeroed();
        let mut active = false;
        let mut apps: Vec<App> = vec![];
        let mut o: POINT = zeroed();
        let mut pick = Pick::default();
        let mut closing_tabs = false;
        let mut pending_tab = None;
        let mut pinned = None;
        let mut dragging: Option<timeline::Card> = None;
        let mut last_clock = std::time::Instant::now();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == explorer::OPEN_TAB {
                tabs.new_tab(explorer::target());
                continue;
            }
            if matches!(msg.message, tabs::CLOSED | tabs::CLOSE_FAILED) {
                if !active || !tabs.current(msg.wParam) || pending_tab != Some(msg.lParam as usize)
                {
                    continue;
                }
                pending_tab = None;
                if msg.message == tabs::CLOSED {
                    if let Some(i) = apps
                        .iter_mut()
                        .enumerate()
                        .find_map(|(i, app)| app.remove_tab(msg.lParam as usize).then_some(i))
                    {
                        if pick.app == Some(i)
                            && let Some(slot) = pick.child
                        {
                            pick.child = Some(slot.min(apps[i].wins.len() - 1));
                            if apps[i].deck.parent.is_none() {
                                views = thumb::open(cfg, h, &apps, i, o);
                            }
                            volume::PAGED.set(apps[i].pages() > 1);
                        }
                        wheel.render(&apps, pick);
                        show(h, &d, &wheel, o);
                    }
                    continue;
                }
                alert(
                    panel.h,
                    tr(
                        "No se pudo cerrar esa pestaña de forma segura. Se conserva la ventana.",
                        "Could not safely close that tab. The window was kept open.",
                    ),
                );
                continue;
            }
            if msg.message == tabs::FAILED {
                alert(
                    panel.h,
                    tr(
                        "La pestaña ya no está disponible.",
                        "This tab is no longer available.",
                    ),
                );
                continue;
            }
            if msg.message == media::FAILED {
                alert(
                    panel.h,
                    tr(
                        "El reproductor rechazó el comando.",
                        "Player rejected this action.",
                    ),
                );
                continue;
            }
            if msg.message == tray::RESTORE {
                tray.add();
                continue;
            }
            if msg.message == tray::MENU {
                if !active && tray.menu(panel.h) {
                    break;
                }
                continue;
            }
            if msg.message == keys::FOCUS {
                focus.update(h, cfg, false);
                continue;
            }
            if !active && (msg.message == OPEN || (msg.message == WM_HOTKEY && msg.wParam == 4)) {
                panel.show(cfg);
                continue;
            }
            if msg.message == RESET {
                panel.fill(Settings::default());
                panel.set_rules(&Default::default());
                continue;
            }
            if msg.message == SAVE && !active {
                if let Some(next) = panel.read() {
                    if !focus.mouse_available()
                        && (0..5).any(|i| {
                            keys::chord(next, i).is_some_and(|(_, key)| keys::mouse_button(key))
                        })
                    {
                        alert(
                            panel.h,
                            tr(
                                "No se pudieron habilitar los botones laterales.",
                                "Could not enable the mouse side buttons.",
                            ),
                        );
                        continue;
                    }
                    let conflicts = next.register(h);
                    if !conflicts.is_empty() {
                        cfg.bind(h);
                        focus.update(h, cfg, true);
                        alert(panel.h, &conflicts);
                        continue;
                    }
                    if !shortcut.set(next) {
                        cfg.bind(h);
                        focus.update(h, cfg, true);
                        alert(panel.h, hook_error);
                        continue;
                    }
                    let rules = panel.rules();
                    if next.save(&rules).is_err() {
                        shortcut.set(cfg);
                        cfg.bind(h);
                        focus.update(h, cfg, true);
                        alert(
                            panel.h,
                            tr(
                                "No se pudo guardar la configuración.",
                                "Could not save preferences.",
                            ),
                        );
                        continue;
                    }
                    cfg = next;
                    focus.rules = rules;
                    focus.update(h, cfg, true);
                    wheel.cfg = cfg;
                } else {
                    alert(
                        panel.h,
                        tr(
                            "Revisa los rangos y evita atajos repetidos o Mayús sola con letras, números o espacio.",
                            "Check ranges and duplicate shortcuts. Shift alone requires a function key.",
                        ),
                    );
                }
                continue;
            }
            if IsWindowVisible(panel.h) != 0
                && msg.hwnd != h
                && IsDialogMessageW(panel.h, &msg) != 0
            {
                continue;
            }
            match msg.message {
                WM_HOTKEY if msg.wParam == 2 => break,
                WM_HOTKEY if matches!(msg.wParam, 1 | 5 | 6) && !active => {
                    mixer.reset();
                    dragging = None;
                    wheel.scrub = None;
                    refreshed = std::time::Instant::now();
                    media.refresh();
                    wheel.players.clear();
                    wheel.action = None;
                    mods = msg.lParam as u32 & 0xf;
                    key = (msg.lParam as u32 >> 16) as u16;
                    closing_tabs = false;
                    pending_tab = None;
                    apps = scan();
                    tabs.scan(&apps, cfg.0[20]);
                    for a in &mut apps {
                        a.paginate();
                    }
                    o = origin(cfg, &apps);
                    if apps.is_empty() {
                        continue;
                    }
                    wheel.backdrop = (cfg.0[22] > 0 && cfg.0[23] > 0)
                        .then(|| theme::backdrop(o, cfg.0[23]))
                        .flatten();
                    pinned = None;
                    pick = Pick::default();
                    wheel.render(&apps, pick);
                    if !show(h, &d, &wheel, o) {
                        break;
                    }
                    active = true;
                    listener = Some(volume::Listener::begin(h, o, cfg, apps.len()));
                    RegisterHotKey(h, 3, mods | MOD_NOREPEAT, VK_ESCAPE as u32);
                    SetTimer(h, 1, 10, None);
                }
                WM_MOUSEWHEEL if active && listener.as_ref().is_some_and(|l| !l.installed()) => {
                    let dx = (msg.lParam as i16 as i32 - o.x + 576) as f32;
                    let dy = ((msg.lParam >> 16) as i16 as i32 - o.y + 576) as f32;
                    if let Some((i, None)) = hit(cfg, &apps, pick, dx, dy) {
                        mixer.change(i, &apps[i].path, (msg.wParam >> 16) as i16 as i32);
                    }
                }
                volume::SCROLL if active && msg.wParam < apps.len() => {
                    let i = msg.wParam;
                    mixer.change(i, &apps[i].path, msg.lParam as i32);
                }
                volume::PAGE if active && pick.child.is_some() => {
                    let i = pick.app.unwrap();
                    apps[i].flip(msg.lParam > 0);
                    pick.child = Some(0);
                    if apps[i].deck.parent.is_none() {
                        views.clear();
                        views = thumb::open(cfg, h, &apps, i, o);
                    }
                    wheel.render(&apps, pick);
                    show(h, &d, &wheel, o);
                }
                WM_MBUTTONDOWN if active && dragging.is_none() => {
                    if msg.hwnd != h && GetWindow(msg.hwnd, GW_OWNER) != h {
                        continue;
                    }
                    let point = GetMessagePos();
                    let x = (point as i16 as i32 - o.x + 576) as f32;
                    let y = ((point >> 16) as i16 as i32 - o.y + 576) as f32;
                    if let Some((i, k)) = hit(cfg, &apps, pick, x, y) {
                        if apps[i].is_desktop() {
                            continue;
                        }
                        if apps[i].expandable() && k.is_none() {
                            wheel.action = None;
                            apps[i].page(None, 0);
                            pinned = Some(i);
                            pick = Pick {
                                app: Some(i),
                                child: Some(0),
                            };
                            views = thumb::open(cfg, h, &apps, i, o);
                            wheel.render(&apps, pick);
                            show(h, &d, &wheel, o);
                        } else {
                            let target = apps[i].wins[k.unwrap_or(0)].0;
                            if let Some(tab) = k.and_then(|j| apps[i].tab(j)) {
                                if pending_tab.is_none() {
                                    closing_tabs = true;
                                    pending_tab = Some(tab.id);
                                    tabs.close(target, tab);
                                }
                                continue;
                            }
                            views.clear();
                            ShowWindow(h, SW_HIDE);
                            KillTimer(h, 1);
                            UnregisterHotKey(h, 3);
                            active = false;
                            wheel.backdrop = None;
                            drop(listener.take());
                            if !request_close(target) {
                                alert(
                                    h,
                                    tr(
                                        "Windows no pudo enviar la solicitud de cierre.",
                                        "Windows could not send the close request.",
                                    ),
                                );
                            }
                            tabs.clear();
                            apps.clear();
                        }
                    }
                }
                WM_TIMER | WM_HOTKEY | WM_LBUTTONDOWN | WM_LBUTTONUP if active => {
                    let cancel = down(VK_ESCAPE) || (msg.message == WM_HOTKEY && msg.wParam == 3);
                    let mut p: POINT = zeroed();
                    GetCursorPos(&mut p);
                    let prev = pick;
                    let dx = (p.x - o.x) as f32;
                    let dy = (p.y - o.y) as f32;
                    let card = prev
                        .app
                        .filter(|&i| prev.child.is_none() && wheel.player(i).is_some())
                        .map(|i| timeline::Card::new(cfg, i, apps.len()));
                    if msg.message == WM_LBUTTONDOWN && dragging.is_none() {
                        if let Some(c) = card.filter(|c| c.track(dx, dy)) {
                            if prev
                                .app
                                .and_then(|i| wheel.player(i))
                                .and_then(|p| p.timeline.as_ref())
                                .is_some_and(|t| t.enabled)
                            {
                                dragging = Some(c);
                                SetCapture(h);
                                wheel.action = None;
                            } else {
                                continue;
                            }
                        }
                    }
                    if let Some(c) = dragging {
                        let ratio = c.ratio(dx);
                        if cancel || msg.message == WM_LBUTTONUP || !down(VK_LBUTTON) {
                            if !cancel {
                                if let Some(player) = prev.app.and_then(|i| wheel.player(i)) {
                                    media.seek(player, ratio);
                                }
                            }
                            ReleaseCapture();
                            dragging = None;
                            wheel.scrub = None;
                            views.clear();
                            ShowWindow(h, SW_HIDE);
                            KillTimer(h, 1);
                            UnregisterHotKey(h, 3);
                            active = false;
                            wheel.backdrop = None;
                            drop(listener.take());
                            apps.clear();
                            tabs.clear();
                        } else if wheel.scrub != Some(ratio) {
                            wheel.scrub = Some(ratio);
                            wheel.render(&apps, pick);
                            show(h, &d, &wheel, o);
                        }
                        continue;
                    }
                    let mut gesture = cfg;
                    if pinned.is_some() {
                        if dx.hypot(dy) < cfg.0[6] as f32 {
                            pinned = None
                        } else {
                            gesture.0[7] = cfg.0[6] + 28
                        }
                    }
                    if refreshed.elapsed().as_millis() > 1800 {
                        media.refresh();
                        refreshed = std::time::Instant::now();
                    }
                    let loaded = tabs.poll(&mut apps, cfg.0[20], pick);
                    if loaded
                        && pick.child.is_some()
                        && let Some(i) = pick.app
                        && apps[i].deck.parent.is_none()
                    {
                        views = thumb::open(cfg, h, &apps, i, o);
                    }
                    let mut changed = media.update(&mut wheel, &apps) | mixer.poll() | loaded;
                    if card.is_some() && last_clock.elapsed().as_millis() > 250 {
                        changed = true;
                        last_clock = std::time::Instant::now();
                    }
                    let old_action = wheel.action;
                    wheel.action = None;
                    pick.moved(dx, dy, &apps, gesture);
                    if card.is_some_and(|c| c.contains(dx, dy)) {
                        let i = prev.app.unwrap();
                        pick = prev;
                        wheel.action = media::target(cfg, i, apps.len(), dx, dy);
                    } else if pinned.is_none() && prev.child.is_none() {
                        let radius = dx.hypot(dy);
                        let player = prev
                            .app
                            .filter(|&i| {
                                wheel.player(i).is_some() && radius > cfg.0[9] as f32 + 34. && {
                                    let a = angle(i, apps.len());
                                    (dy.atan2(dx) - a).cos() > 0.85
                                }
                            })
                            .or(pick.app.filter(|&i| wheel.player(i).is_some()));
                        if let Some(i) = player {
                            let centers = media::centers(cfg, i, apps.len());
                            let edge = centers
                                .iter()
                                .map(|(x, y)| (x - 576.).hypot(y - 576.))
                                .fold(0., f32::max)
                                + if cfg.0[15] == 0 { 48. } else { 27. };
                            if radius < edge {
                                pick = Pick {
                                    app: Some(i),
                                    child: None,
                                };
                                wheel.action = media::target(cfg, i, apps.len(), dx, dy);
                            } else if apps[i].expandable() {
                                pick.app = Some(i);
                                pick.child = Some(0);
                                pick.moved(dx, dy, &apps, gesture);
                            }
                        }
                    }
                    if let Some((_, Some(k))) = hit(cfg, &apps, pick, dx + 576., dy + 576.) {
                        pick.child = Some(k);
                    }

                    let mut returned = false;
                    if let Some(i) = prev.app.filter(|&i| apps[i].deck.parent.is_some()) {
                        let radius = dx.hypot(dy);
                        if radius > apps[i].deck.boundary + 5. {
                            apps[i].deck.armed = true
                        }
                        let back = if apps[i].deck.armed {
                            apps[i].deck.boundary - 22.
                        } else {
                            apps[i].deck.boundary - 78.
                        };
                        if radius < back || pick.child.is_none() {
                            let slot = apps[i].deck.parent_slot;
                            let offset = apps[i].deck.parent_offset;
                            apps[i].page(None, offset);
                            if pick.child.is_some() {
                                pick.child = Some(slot);
                            }
                            returned = true;
                            changed = true;
                        }
                    }
                    let mut click_tab = false;
                    if let (Some(i), Some(k)) = (pick.app, pick.child) {
                        let intersect =
                            hit(cfg, &apps, pick, dx + 576., dy + 576.) == Some((i, Some(k)));
                        click_tab =
                            intersect && msg.message == WM_LBUTTONDOWN && apps[i].tab(k).is_some();
                        if let Some((parent, _)) = apps[i].group(k) {
                            let n = apps[i].wins.len().min(tabs::PAGE);
                            let (base, offset, width) = thumb::layout(apps[i].tier(cfg), n);
                            let limit = base + offset * (k % 2) as f32 + width * 0.52;
                            if (intersect && msg.message == WM_LBUTTONDOWN)
                                || (!returned && prev.child == Some(k) && dx.hypot(dy) > limit)
                            {
                                apps[i].enter(parent, k, limit);
                                pick.child = Some(0);
                                pick.moved(dx, dy, &apps, gesture);
                                changed = true;
                            }
                        }
                    } else if let Some(i) = prev.app.filter(|_| prev.child.is_some()) {
                        apps[i].page(None, 0);
                    }
                    volume::PAGED
                        .set(pick.child.is_some() && pick.app.is_some_and(|i| apps[i].pages() > 1));
                    let click_desktop = msg.message == WM_LBUTTONDOWN
                        && pick.app.is_some_and(|i| {
                            apps[i].is_desktop()
                                && hit(cfg, &apps, pick, dx + 576., dy + 576.) == Some((i, None))
                        });
                    if cancel
                        || click_desktop
                        || (closing_tabs && pick.app.is_none() && pending_tab.is_none())
                        || click_tab
                        || (msg.message == WM_LBUTTONDOWN && wheel.action.is_some())
                        || (!closing_tabs
                            && (!keys::held(key)
                                || [
                                    (MOD_CONTROL, VK_CONTROL),
                                    (MOD_SHIFT, VK_SHIFT),
                                    (MOD_ALT, VK_MENU),
                                ]
                                .iter()
                                .any(|&(m, k)| mods & m != 0 && !down(k))))
                    {
                        views.clear();
                        ShowWindow(h, SW_HIDE);
                        KillTimer(h, 1);
                        UnregisterHotKey(h, 3);
                        active = false;
                        wheel.backdrop = None;
                        drop(listener.take());
                        if !cancel
                            && pick.app.is_some()
                            && (mixer.index.is_none()
                                || wheel.action.is_some()
                                || pick.app.is_some_and(|i| apps[i].is_desktop()))
                            && (pinned.is_none() || dx.hypot(dy) > cfg.0[9] as f32 + 45.)
                        {
                            if let Some(i) = pick.app {
                                if let (Some(k), Some(player)) = (wheel.action, wheel.player(i)) {
                                    media.act(player, k);
                                    tabs.clear();
                                    apps.clear();
                                    continue;
                                }
                                if apps[i].is_desktop() {
                                    if !toggle_desktop() {
                                        alert(
                                            panel.h,
                                            tr(
                                                "Windows no pudo mostrar el escritorio.",
                                                "Windows could not show the desktop.",
                                            ),
                                        );
                                    }
                                    tabs.clear();
                                    apps.clear();
                                    continue;
                                }
                                let target = pick
                                    .child
                                    .map_or_else(|| apps[i].base_window(), |j| apps[i].wins[j].0);
                                if IsWindow(target) != 0 {
                                    if IsIconic(target) != 0 {
                                        ShowWindowAsync(target, SW_RESTORE);
                                    }
                                    SetForegroundWindow(target);
                                    if let Some(tab) = pick.child.and_then(|k| apps[i].tab(k)) {
                                        tabs.activate(target, tab);
                                    }
                                }
                            }
                        }
                        tabs.clear();
                        apps.clear();
                    } else if pick != prev || changed || wheel.action != old_action {
                        if pick.child.is_none() {
                            views.clear();
                        } else if prev.child.is_none() || returned {
                            views = thumb::open(cfg, h, &apps, pick.app.unwrap(), o);
                        }

                        wheel.render(&apps, pick);
                        if mixer.index.is_some()
                            && mixer.index == pick.app
                            && wheel.action.is_none()
                        {
                            wheel.show_volume(&mixer);
                        }
                        show(h, &d, &wheel, o);
                    }
                }
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        drop(tray);
        drop(focus);
        DestroyWindow(h);
    }
}
#[test]
fn gestures() {
    for count in 1..=12 {
        let t = angle(count / 2, count);
        assert!((t - PI / 2.).abs() < f32::EPSILON);
    }
    let a: Vec<_> = (0..8)
        .map(|i| App {
            deck: Default::default(),
            name: String::new(),
            path: String::new(),
            icon: None,
            wins: vec![(null_mut(), String::new()); if i == 2 { 5 } else { 1 }],
        })
        .collect();
    let mut p = Pick::default();
    for i in 0..8 {
        let t = angle(i, 8);
        p.update(t.cos() * 110., t.sin() * 110., &a);
        assert_eq!(p.app, Some(i));
    }
    p.update(180., 0., &a);
    assert_eq!(p.child, Some(2));
    for j in 0..5 {
        let t = (j as f32 - 2.) * spread(5);
        p.update(160. * t.cos(), 160. * t.sin(), &a);
        assert_eq!(
            p,
            Pick {
                app: Some(2),
                child: Some(j)
            }
        )
    }
    p.update(120., 0., &a);
    assert_eq!(p.child, None);
    p.update(0., -400., &a);
    assert_eq!(p.app, Some(0));
    assert_eq!(p.child, None);
    p.update(5., 3., &a);
    assert_eq!(p, Pick::default());
}
