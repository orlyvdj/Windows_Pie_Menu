use super::*;
pub fn layout(c: Settings, n: usize) -> (f32, f32, f32) {
    let gap = spread(n);
    let stagger = if n >= 7 { c.0[11] as f32 * 0.61 } else { 0. };
    let base = (c.0[9] as f32 + 77.).max(c.0[7] as f32) + c.0[11] as f32 * 0.65;
    let chord = 2. * base * (gap / 2.).sin();
    let w = (chord.hypot(stagger) * 0.75).min(c.0[11] as f32);
    (base, stagger, w)
}
pub fn card(c: Settings, t: f32, n: usize, k: usize) -> (i32, i32, i32, i32) {
    let theta = t + (k as f32 - (n - 1) as f32 / 2.) * spread(n);
    let (base, stagger, width) = layout(c, n);
    let radius = base + stagger * (k % 2) as f32;
    let w = width as i32;
    let h = w * 4 / 5;
    (
        (576. + radius * theta.cos()).round() as i32 - w / 2,
        (576. + radius * theta.sin()).round() as i32 - h / 2,
        w,
        h,
    )
}
pub struct Preview(HWND, isize);
impl Drop for Preview {
    fn drop(&mut self) {
        unsafe {
            if self.1 != 0 {
                DwmUnregisterThumbnail(self.1);
            }
            DestroyWindow(self.0);
        }
    }
}
impl Preview {
    unsafe fn new(owner: HWND, source: HWND, x: i32, y: i32, w: i32, h: i32) -> Option<Self> {
        // DWM composites onto a regular top-level surface, separate from the layered wheel.
        let host = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            wide("WindowsPieRust").as_ptr(),
            null_mut(),
            WS_POPUP,
            x,
            y,
            w,
            h,
            owner,
            null_mut(),
            GetModuleHandleW(null_mut()),
            null_mut(),
        );
        if host.is_null() {
            return None;
        }
        let mut view = Preview(host, 0);
        if DwmRegisterThumbnail(host, source, &mut view.1) < 0 {
            return None;
        }
        let mut s: SIZE = zeroed();
        if DwmQueryThumbnailSourceSize(view.1, &mut s) < 0 || s.cx <= 0 || s.cy <= 0 {
            return None;
        }
        let scale = (w as f32 / s.cx as f32).min(h as f32 / s.cy as f32);
        let (a, b) = (
            (scale * s.cx as f32).round() as i32,
            (scale * s.cy as f32).round() as i32,
        );
        let dst = RECT {
            left: 0,
            top: 0,
            right: a,
            bottom: b,
        };
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
            rcDestination: dst,
            fVisible: 1,
            opacity: 255,
            ..zeroed()
        };
        if DwmUpdateThumbnailProperties(view.1, &props) < 0 {
            return None;
        }
        SetWindowPos(
            host,
            HWND_TOPMOST,
            x + (w - a) / 2,
            y + (h - b) / 2,
            a,
            b,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        Some(view)
    }
}
pub unsafe fn open(c: Settings, owner: HWND, apps: &[App], i: usize, o: POINT) -> Vec<Preview> {
    let wins = &apps[i].wins;
    let n = wins.len().min(tabs::PAGE);
    wins.iter()
        .take(n)
        .enumerate()
        .filter_map(|(k, win)| {
            if apps[i].tab(k).is_some() {
                return None;
            }
            let (x, y, w, h) = apps[i].card(c, apps[i].fan_angle(i, apps.len()), n, k);
            Preview::new(
                owner,
                win.0,
                o.x - 576 + x + 4,
                o.y - 576 + y + 4,
                w - 8,
                h - 22,
            )
        })
        .collect()
}
pub unsafe fn verify(owner: HWND) {
    let source = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        wide("WindowsPieRust").as_ptr(),
        null_mut(),
        WS_POPUP,
        40,
        40,
        160,
        100,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null_mut()),
        null_mut(),
    );
    ShowWindow(source, SW_SHOWNOACTIVATE);
    let dc = GetDC(source);
    let color = 0x44aa77;
    let brush = CreateSolidBrush(color);
    FillRect(
        dc,
        &RECT {
            left: 0,
            top: 0,
            right: 160,
            bottom: 100,
        },
        brush,
    );
    DeleteObject(brush);
    ReleaseDC(source, dc);
    let v = Preview::new(owner, source, 700, 400, 80, 50).unwrap();
    for _ in 0..5 {
        DwmFlush();
    }
    let dc = GetDC(null_mut());
    let pixel = GetPixel(dc, 740, 425);
    ReleaseDC(null_mut(), dc);
    drop(v);
    ShowWindow(source, SW_SHOWMINNOACTIVE);
    DwmFlush();
    let mini = Preview::new(owner, source, 700, 400, 80, 50);
    for _ in 0..6 {
        DwmFlush();
    }
    let dc = GetDC(null_mut());
    let minimized = GetPixel(dc, 740, 425);
    ReleaseDC(null_mut(), dc);
    assert!(mini.is_some());
    assert_eq!(minimized, color);
    drop(mini);
    DestroyWindow(source);
    assert_eq!(pixel, color);
}
#[test]
fn spacing() {
    for (radius, width, threshold) in [
        (110, 72, 120),
        (128, 120, 200),
        (200, 168, 235),
        (110, 168, 120),
    ] {
        let mut cfg = Settings::default();
        cfg.0[9] = radius;
        cfg.0[11] = width;
        cfg.0[7] = threshold;
        for n in 2..=12 {
            for i in 0..360 {
                let mut rects = vec![];
                for k in 0..n {
                    let (x, y, w, h) = card(cfg, (i as f32).to_radians(), n, k);
                    assert!(x >= 0 && y >= 0 && x + w <= 1152 && y + h <= 1152);
                    for &(a, b) in &rects {
                        assert!(x + w <= a || a + w <= x || y + h <= b || b + h <= y)
                    }
                    rects.push((x, y));
                }
            }
        }
    }
}
