use std::cell::{Cell, RefCell};
const WIDTH: i32 = 1060;
const HEIGHT: i32 = 678;
const PREVIEW: i32 = 500;
const DENSE: u32 = 501;
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
#[derive(Clone, Copy)]
struct Control {
    h: HWND,
    x: i32,
    y: i32,
    w: i32,
    height: i32,
    font: usize,
    section: Option<usize>,
}
thread_local! {
 static SECTION: Cell<usize> = const { Cell::new(0) };
 static NAME_OPEN: Cell<bool> = const { Cell::new(false) };
 static SCALE:Cell<f32>=const{Cell::new(1.)};
 static CONTROLS:RefCell<Vec<Control>>=const{RefCell::new(Vec::new())};
 static FONTS:Cell<[HFONT;4]>=const{Cell::new([null_mut();4])};
 static DEMO:RefCell<Option<crate::demo::Demo>>=const{RefCell::new(None)};
 static PLAYER:Cell<bool>=const{Cell::new(false)};static MANY:Cell<bool>=const{Cell::new(false)};
 static GUIDE:Cell<usize>=const{Cell::new(0)};
 static RESIZING:Cell<bool>=const{Cell::new(false)};
}
thread_local! {
    static PICKER: Cell<Option<picker::Picker>> = const { Cell::new(None) };
    static SYNC_HEX: Cell<bool> = const { Cell::new(false) };
}

unsafe fn set_theme_name(h: HWND, name: &str) {
    SetWindowTextW(GetDlgItem(h, 509), wide(name).as_ptr());
    if !name.is_empty() {
        SetWindowTextW(field(h, 12), wide(name).as_ptr());
    }
}

unsafe fn sync_hex(h: HWND, color: usize) {
    SYNC_HEX.set(true);
    SetWindowTextW(GetDlgItem(h, 511), wide(&format!("#{color:06X}")).as_ptr());
    SYNC_HEX.set(false);
}

unsafe fn open_picker(h: HWND, field_index: usize) {
    let color = val(h, field_index);
    PICKER.set(Some(picker::Picker::new(field_index, color as u32)));
    SetWindowTextW(GetDlgItem(h, 514), wide(match field_index {
        24 => tr("COLOR DE FONDO", "BACKGROUND COLOR"),
                28 => tr("FINAL DEL GRADIENTE DE CONEXIÓN", "CONNECTOR GRADIENT END"),
        8 => tr("COLOR DE SELECCIÓN", "SELECTION COLOR"),
        14 => tr("COLOR DE BORDES", "BORDER COLOR"),
        _ => tr("COLOR DE CONEXIONES", "CONNECTOR COLOR"),
    }).as_ptr());
    sync_hex(h, color);
    place_page(h);
    refresh(h, field_index);
}

unsafe fn close_picker(h: HWND) {
    if PICKER.replace(None).is_some() { place_page(h); }
    refresh(h, 0);
}

unsafe fn update_hex(h: HWND) {
    if SYNC_HEX.get() { return; }
    if let Some(previous) = PICKER.get() {
        let input = read_edit(GetDlgItem(h, 511));
        let input = input.trim().trim_start_matches('#');
        if input.len() == 6 && input.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            if let Ok(color) = u32::from_str_radix(input, 16) {
                PICKER.set(Some(picker::Picker::new(previous.field, color)));
                set(h, previous.field, color as usize);
                refresh(h, previous.field);
            }
        }
    }
}

fn px(v: i32) -> i32 {
    (SCALE.get() * v as f32).round() as i32
}
fn range(i: usize) -> (i32, i32) {
    match i {
        6 => (8, 70),
        7 => (120, 235),
        9 => (110, 200),
        10 => (24, 72),
        22 => (0, 65),
        23 => (0, 100),
        30 => (0, 360),
        31 | 32 => (5, 60),
        33 | 34 => (0, 100),
        _ => (72, 168),
    }
}
unsafe fn refresh(h: HWND, i: usize) {
    let preview = GetDlgItem(h, PREVIEW);
    if !preview.is_null() {
        InvalidateRect(preview, null_mut(), 0);
    }
    if PICKER.get().is_some() { InvalidateRect(GetDlgItem(h, 513), null_mut(), 0); }
    let bar = GetDlgItem(h, 200 + i as i32);
    if !bar.is_null() {
        InvalidateRect(bar, null_mut(), 0);
    }
}
fn fit(width: i32, height: i32, dpi: u32) -> f32 {
    (dpi as f32 / 96.)
        .min(width as f32 / WIDTH as f32)
        .min(height as f32 / HEIGHT as f32)
        .max(0.1)
}
unsafe fn relayout(h: HWND, dpi: u32, suggested: RECT, center: bool) {
    if RESIZING.replace(true) {
        return;
    }
    let mut m: MONITORINFO = zeroed();
    m.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(
        MonitorFromRect(&suggested, MONITOR_DEFAULTTONEAREST),
        &mut m,
    );
    let a = m.rcWork;
    let inst = GetModuleHandleW(null_mut());
    for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
        let n = GetSystemMetricsForDpi(metric, dpi);
        let icon = LoadImageW(inst, 101 as _, IMAGE_ICON, n, n, LR_SHARED);
        if !icon.is_null() {
            SendMessageW(h, WM_SETICON, kind as usize, icon as isize);
        }
    }
    let mut border = RECT::default();
    AdjustWindowRectExForDpi(&mut border, STYLE, 0, WS_EX_CONTROLPARENT, dpi);
    let (bw, bh) = (border.right - border.left, border.bottom - border.top);
    SCALE.set(fit(
        a.right - a.left - bw - 16,
        a.bottom - a.top - bh - 16,
        dpi,
    ));
    let (width, height) = (px(WIDTH) + bw, px(HEIGHT) + bh);
    let (x, y) = if center {
        (
            (a.left + a.right - width) / 2,
            (a.top + a.bottom - height) / 2,
        )
    } else {
        (suggested.left, suggested.top)
    };
    let x = x.clamp(a.left, (a.right - width).max(a.left));
    let y = y.clamp(a.top, (a.bottom - height).max(a.top));
    SetWindowPos(
        h,
        null_mut(),
        x,
        y,
        width,
        height,
        SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW,
    );
    let fonts = [(-16, 400), (-15, 600), (-24, 600), (-19, 600)].map(|(sz, wt)| {
        CreateFontW(
            px(sz),
            0,
            0,
            0,
            wt,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Segoe UI").as_ptr(),
        )
    });
    let old = FONTS.replace(fonts);
    for c in CONTROLS.with(|v| v.borrow().clone()) {
        let c = placed(c);
        SetWindowPos(
            c.h,
            null_mut(),
            px(c.x),
            px(c.y),
            px(c.w),
            px(c.height),
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW,
        );
        SendMessageW(c.h, WM_SETFONT, fonts[c.font] as usize, 0);
    }
    for f in old {
        if !f.is_null() {
            DeleteObject(f);
        }
    }
    RedrawWindow(
        h,
        null_mut(),
        null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME,
    );
    RESIZING.set(false);
}
unsafe fn fit_current(h: HWND) {
    let mut r = zeroed();
    GetWindowRect(h, &mut r);
    relayout(h, GetDpiForWindow(h), r, false);
}
unsafe fn draft(h: HWND) -> Settings {
    let mut c = Settings::default();
    for (i, v) in c.0.iter_mut().enumerate() {
        *v = val(h, i);
    }
    if c.valid() { c } else { Settings::default() }
}
unsafe extern "system" fn canvas(hwnd: HWND, m: u32, w: usize, l: isize) -> isize {
    let h = GetParent(hwnd);
    let id = GetDlgCtrlID(hwnd);
    if id < 200 {
        return DefWindowProcW(hwnd, m, w, l);
    }
    let mut r = zeroed();
    GetClientRect(hwnd, &mut r);
    let i = (id - 200) as usize;
    let (min, max) = range(i);
    let pad = px(10);
    let span = (r.right - 2 * pad).max(1);
    if m == WM_ERASEBKGND {
        return 1;
    }
    if id == 513 && let Some(mut picker) = PICKER.get() {
        match m {
            WM_LBUTTONDOWN | WM_MOUSEMOVE if m == WM_LBUTTONDOWN || GetCapture() == hwnd => {
                if m == WM_LBUTTONDOWN { SetCapture(hwnd); }
                picker.drag(l as i16 as f32 / r.right.max(1) as f32,
                    (l >> 16) as i16 as f32 / r.bottom.max(1) as f32, m == WM_LBUTTONDOWN);
                PICKER.set(Some(picker));
                let color = picker.color();
                set(h, picker.field, color);
                sync_hex(h, color);
                refresh(h, picker.field);
                return 0;
            }
            WM_LBUTTONUP => {
                if GetCapture() == hwnd { ReleaseCapture(); }
                return 0;
            }
            WM_PAINT => {
                let mut paint = zeroed();
                let dc = BeginPaint(hwnd, &mut paint);
                if r.right > 0 && r.bottom > 0 {
                    picker.paint(dc,r.right,r.bottom,theme::get(val(h,12)).panel);
                }
                EndPaint(hwnd, &paint);
                return 0;
            }
            _ => {}
        }
    }
    if id == PREVIEW
        && PLAYER.get()
        && (m == WM_LBUTTONDOWN
            || ((m == WM_MOUSEMOVE || m == WM_LBUTTONUP) && GetCapture() == hwnd))
    {
        let moved = DEMO.with(|d| {
            d.borrow_mut().as_mut().is_some_and(|demo| {
                demo.drag(
                    l as i16 as f32,
                    (l >> 16) as i16 as f32,
                    m == WM_LBUTTONDOWN,
                )
            })
        });
        if moved {
            if m == WM_LBUTTONDOWN {
                SetCapture(hwnd);
            }
            InvalidateRect(hwnd, null_mut(), 0);
        }
        if m == WM_LBUTTONUP {
            ReleaseCapture();
        }
        return 0;
    }
    if id == 513 { return DefWindowProcW(hwnd, m, w, l); }
    if id != PREVIEW {
        match m {
            WM_GETDLGCODE => return DLGC_WANTARROWS as isize,
            WM_SETFOCUS | WM_KILLFOCUS | WM_CAPTURECHANGED => {
                GUIDE.set(if m == WM_SETFOCUS { i } else { 0 });
                refresh(h, i);
            }
            WM_LBUTTONDOWN | WM_MOUSEMOVE if m == WM_LBUTTONDOWN || GetCapture() == hwnd => {
                if m == WM_LBUTTONDOWN {
                    SetFocus(hwnd);
                    SetCapture(hwnd);
                }
                let x = (l as i16 as i32 - pad).clamp(0, span);
                GUIDE.set(i);
                let v = min + (x * (max - min) + span / 2) / span;
                if v != val(h, i) as i32 {
                    set(h, i, v as usize);
                    refresh(h, i);
                }
                return 0;
            }
            WM_LBUTTONUP => {
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
                return 0;
            }
            WM_KEYDOWN => {
                let n = val(h, i) as i32;
                let v = match w as u16 {
                    VK_HOME => min,
                    VK_END => max,
                    VK_LEFT | VK_DOWN => n - 1,
                    VK_RIGHT | VK_UP => n + 1,
                    VK_PRIOR => n + 5,
                    VK_NEXT => n - 5,
                    _ => return DefWindowProcW(hwnd, m, w, l),
                };
                GUIDE.set(i);
                set(h, i, v.clamp(min, max) as usize);
                refresh(h, i);
                return 0;
            }
            _ => {}
        }
    }
    if m == WM_PAINT {
        let mut ps = zeroed();
        let dc = BeginPaint(hwnd, &mut ps);
        if r.right > 0 && r.bottom > 0 {
            if id == PREVIEW {
                let c = draft(h);
                DEMO.with(|d| {
                    let mut d = d.borrow_mut();
                    d.get_or_insert_with(|| crate::demo::Demo::new()).render(
                        dc,
                        r.right,
                        r.bottom,
                        c,
                        MANY.get() && !PLAYER.get(),
                        GUIDE.get(),
                        PLAYER.get(),
                    );
                });
            } else {
                let theme = theme::get(val(h, 12));
                let light = ink(theme.panel) == 0x19171d;
                let accent = val(h, 8) as u32;
                let pos = pad + span * (val(h, i) as i32 - min).clamp(0, max - min) / (max - min);
                let mid = r.bottom / 2;
                let d = px(7);
                fill_rect(dc, r, theme.panel);
                let mut track = RECT {
                    left: pad,
                    top: mid - px(2),
                    right: r.right - pad,
                    bottom: mid + px(2),
                };
                fill_rect(dc, track, if light { 0xcbc8c8 } else { 0x534f58 });
                track.right = pos;
                fill_rect(dc, track, accent);
                let old = SelectObject(dc, GetStockObject(DC_PEN));
                let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
                SetDCPenColor(
                    dc,
                    bgr(if GetFocus() == hwnd {
                        if light { 0x15141a } else { 0xffffff }
                    } else {
                        accent
                    }),
                );
                SetDCBrushColor(dc, bgr(accent));
                Ellipse(dc, pos - d, mid - d, pos + d + 1, mid + d + 1);
                SelectObject(dc, old);
                SelectObject(dc, brush);
            }
        }
        EndPaint(hwnd, &ps);
        return 0;
    }
    DefWindowProcW(hwnd, m, w, l)
}
impl Panel {
    pub unsafe fn check_monitors(&self, cfg: Settings) {
        unsafe extern "system" fn collect_monitor(
            m: HMONITOR,
            _: HDC,
            _: *mut RECT,
            l: LPARAM,
        ) -> i32 {
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(m, &mut info);
            (*(l as *mut Vec<RECT>)).push(info.rcWork);
            1
        }
        let mut areas: Vec<RECT> = vec![];
        EnumDisplayMonitors(
            null_mut(),
            null_mut(),
            Some(collect_monitor),
            (&mut areas as *mut Vec<RECT>) as isize,
        );
        let mut results = String::new();
        for a in areas {
            let h = self.h;
            SetWindowPos(
                h,
                null_mut(),
                a.left + 20,
                a.top + 20,
                0,
                0,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE,
            );
            SendMessageW(h, WM_EXITSIZEMOVE, 0, 0);
            let mut rect = zeroed();
            GetWindowRect(h, &mut rect);
            assert!(
                rect.left >= a.left
                    && rect.top >= a.top
                    && rect.right <= a.right
                    && rect.bottom <= a.bottom
            );
            let mut client = zeroed();
            GetClientRect(h, &mut client);
            let mut point = POINT { x: 0, y: 0 };
            ClientToScreen(h, &mut point);
            for c in CONTROLS.with(|v| v.borrow().clone()) {
                let c = placed(c);
                let mut r = zeroed();
                GetWindowRect(c.h, &mut r);
                assert!(
                    r.left >= point.x
                        && r.top >= point.y
                        && r.right <= point.x + client.right
                        && r.bottom <= point.y + client.bottom
                );
            }
            for i in [6, 7, 9, 10, 11] {
                let slider = GetDlgItem(h, 200 + i as i32);
                let (lo, hi) = range(i);
                SendMessageW(slider, WM_KEYDOWN, VK_HOME as usize, 0);
                assert_eq!(self.read().unwrap().0[i], lo as usize);
                SendMessageW(slider, WM_KEYDOWN, VK_END as usize, 0);
                assert_eq!(self.read().unwrap().0[i], hi as usize);
                SendMessageW(slider, WM_LBUTTONDOWN, 0, px(102) as isize);
                SendMessageW(slider, WM_LBUTTONUP, 0, 0);
                let v = self.read().unwrap().0[i] as i32;
                assert!((v - (lo + hi) / 2).abs() < 3);
                set(h, i, cfg.0[i]);
            }
            assert_eq!(self.read(), Some(cfg));
            for kind in [ICON_SMALL, ICON_BIG] {
                assert_ne!(SendMessageW(h, WM_GETICON, kind as usize, 0), 0);
            }
            results.push_str(&format!(
                "dpi {} client {}x{} work {}x{}\n",
                GetDpiForWindow(h),
                client.right,
                client.bottom,
                a.right - a.left,
                a.bottom - a.top
            ));
        }
        std::fs::write("target/monitor-check.txt", results).unwrap();
    }
}
#[test]
fn scaled_layout_fits() {
    for dpi in [96, 120, 144, 168, 192, 240, 288] {
        for (w, h) in [
            (800, 550),
            (1024, 680),
            (1280, 720),
            (1920, 1080),
            (3440, 1390),
        ] {
            let scale = fit(w, h, dpi);
            assert!(
                (WIDTH as f32 * scale).round() <= w as f32
                    && (HEIGHT as f32 * scale).round() <= h as f32
            );
        }
    }
}
thread_local! {
 static ADVANCED:Cell<bool>=const{Cell::new(false)};
 static SECOND:Cell<usize>=const{Cell::new(0)};
}
unsafe fn read_edit(h: HWND) -> String {
    let mut b = vec![0; GetWindowTextLengthW(h) as usize + 1];
    let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32);
    String::from_utf16_lossy(&b[..n as usize])
}
fn placed(c: Control) -> Control {
    if ADVANCED.get() {
        let id = unsafe { GetDlgCtrlID(c.h) };
        if (100..106).contains(&id) {
            let i = id - 100;
            return Control {
                x: if i % 2 == 0 { 214 } else { 396 },
                y: 212 + [0, 3, 4][(i / 2) as usize] * 44,
                w: if i % 2 == 0 { 172 } else { 122 },
                ..c
            };
        }
    }
    c
}
unsafe fn place_page(h: HWND) {
    let more = ADVANCED.get();
    for (j, c) in CONTROLS
        .with(|a| a.borrow().clone())
        .into_iter()
        .enumerate()
    {
        if c.y < 80 || c.y >= 620 {
            continue;
        }
        let id = GetDlgCtrlID(c.h);
        let picker_open = PICKER.get().is_some() && !more;
        let show = match id {
            511..=514 => picker_open,
            509 | 510 | 515 | 519 => !more && !picker_open && NAME_OPEN.get(),
            530..=532 => !more && !picker_open,
            100..=105 => more,
            _ => ((j >= SECOND.get()) == more)
                && (!picker_open || c.x < 606)
                && c.section.is_none_or(|section| section == SECTION.get()),
        };
        let c = placed(c);
        SetWindowPos(
            c.h,
            null_mut(),
            px(c.x),
            px(c.y),
            px(c.w),
            px(c.height),
            SWP_NOACTIVATE | SWP_NOZORDER | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW },
        );
    }
    ShowWindow(GetDlgItem(h, 516), if more { SW_HIDE } else { SW_SHOWNA });
    SetWindowTextW(
        GetDlgItem(h, 502),
        wide(if more {
            tr("Volver a la rueda", "Back to wheel")
        } else {
            tr("Atajos, multimedia y pestañas", "Shortcuts, media and tabs")
        })
        .as_ptr(),
    );
    InvalidateRect(h, null_mut(), 1);
}
unsafe fn switch_page(h: HWND) {
    close_picker(h);
    reset_theme_edit(h);
    ADVANCED.set(!ADVANCED.get());
    place_page(h);
}
impl Panel {
    pub unsafe fn verify_drag(&self) {
        let hwnd = GetDlgItem(self.h, PREVIEW);
        let (x, y, w) = DEMO.with(|d| d.borrow().as_ref().unwrap().track().unwrap());
        for (m, t) in [
            (WM_LBUTTONDOWN, 0.2),
            (WM_MOUSEMOVE, 0.93),
            (WM_LBUTTONUP, 0.3),
        ] {
            let pos = ((y.round() as isize) << 16) | (x + t * w).round() as isize;
            SendMessageW(hwnd, m, 0, pos);
            let ratio = DEMO.with(|d| d.borrow().as_ref().unwrap().progress().unwrap());
            assert!((ratio - t).abs() < 0.015);
        }
    }
}
