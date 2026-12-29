use super::*;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::{
    System::{Com::*, Variant::VARIANT},
    UI::Accessibility::*,
};

#[derive(Clone, Debug)]
pub struct Tab {
    pub id: usize,
    pub icon: Option<std::sync::Arc<Pixmap>>,
    pub title: String,
    pub selected: bool,
}
type Handles = Vec<(
    usize,
    IUIAutomationSelectionItemPattern,
    IUIAutomationElement,
    IUIAutomationElement,
)>;
pub const CLOSED: u32 = WM_APP + 116;
pub const CLOSE_FAILED: u32 = WM_APP + 114;
unsafe fn close_button(
    ui: &IUIAutomation,
    item: &IUIAutomationElement,
) -> windows::core::Result<Option<IUIAutomationInvokePattern>> {
    let buttons = item.FindAll(
        TreeScope_Descendants,
        &ui.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ButtonControlTypeId.0),
        )?,
    )?;
    for j in 0..buttons.Length()? {
        let b = buttons.GetElement(j)?;
        let id = b.CurrentAutomationId()?.to_string().to_lowercase();
        let class = b.CurrentClassName()?.to_string().to_lowercase();
        let name = b.CurrentName()?.to_string().to_lowercase();
        if (id == "closebutton"
            || class.contains("tabclose")
            || name.starts_with("cerrar pestaña")
            || name.starts_with("close tab"))
            && b.CurrentIsEnabled()?.as_bool()
        {
            return Ok(b
                .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                .ok());
        }
    }
    Ok(None)
}
unsafe fn close_one(
    ui: &IUIAutomation,
    strip: &IUIAutomationElement,
    item: &IUIAutomationElement,
) -> windows::core::Result<bool> {
    let items = strip.FindAll(
        TreeScope_Descendants,
        &ui.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_TabItemControlTypeId.0),
        )?,
    )?;
    if items.Length()? < 2 {
        return Ok(false);
    }
    for j in 0..items.Length()? {
        let current = items.GetElement(j)?;
        if ui.CompareElements(item, &current)?.as_bool() {
            if let Some(button) = close_button(ui, &current)? {
                button.Invoke()?;
                return Ok(true);
            }
        }
    }
    Ok(false)
}
unsafe fn enumerate(
    ui: &IUIAutomation,
    h: usize,
    handles: &mut Handles,
) -> windows::core::Result<Vec<Tab>> {
    let root = ui.ElementFromHandle(windows::Win32::Foundation::HWND(h as _))?;
    let kind = |t: UIA_CONTROLTYPE_ID| {
        ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(t.0))
    };
    let strip = root.FindFirst(TreeScope_Descendants, &kind(UIA_TabControlTypeId)?)?;
    // Do not mistake a tab widget inside a web page for the browser's own tab strip.
    let walker = ui.RawViewWalker()?;
    let mut ancestor = strip.clone();
    let mut found = false;
    for _ in 0..32 {
        if ui.CompareElements(&root, &ancestor)?.as_bool() {
            found = true;
            break;
        }
        if ancestor.CurrentControlType()? == UIA_DocumentControlTypeId {
            return Ok(vec![]);
        }
        ancestor = walker.GetParentElement(&ancestor)?;
    }
    if !found {
        return Ok(vec![]);
    }
    let items = strip.FindAll(TreeScope_Descendants, &kind(UIA_TabItemControlTypeId)?)?;
    let mut tabs = Vec::new();
    let band = if root.CurrentClassName().is_ok_and(|c| {
        matches!(
            c.to_string().as_str(),
            "Chrome_WidgetWin_1" | "MozillaWindowClass"
        )
    }) {
        strip
            .CurrentBoundingRectangle()
            .ok()
            .and_then(|r| favicon::Strip::read(h as HWND, r))
    } else {
        None
    };
    for i in 0..items.Length()? {
        let Ok(item) = items.GetElement(i) else {
            continue;
        };
        let Ok(select) = item
            .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
        else {
            continue;
        };
        let title = item
            .CurrentName()
            .map(|t| t.to_string())
            .unwrap_or_default();
        let selected = select.CurrentIsSelected().is_ok_and(|s| s.as_bool());
        tabs.push(Tab {
            id: handles.len(),
            icon: band
                .as_ref()
                .and_then(|s| s.image(item.CurrentBoundingRectangle().ok()?)),
            title: if title.trim().is_empty() {
                format!("{} {}", tr("Pestaña", "Tab"), i + 1)
            } else {
                title
            },
            selected,
        });
        handles.push((h, select, item, strip.clone()));
    }
    Ok(tabs)
}
fn supported(a: &App) -> bool {
    matches!(
        a.name.to_lowercase().as_str(),
        "explorer"
            | "msedge"
            | "chrome"
            | "brave"
            | "firefox"
            | "opera"
            | "vivaldi"
            | "librewolf"
            | "waterfox"
            | "chromium"
            | "zen"
            | "arc"
    )
}
unsafe fn add_button(
    ui: &IUIAutomation,
    h: usize,
) -> windows::core::Result<IUIAutomationInvokePattern> {
    let root = ui.ElementFromHandle(windows::Win32::Foundation::HWND(h as _))?;
    let strip = root.FindFirst(
        TreeScope_Descendants,
        &ui.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_TabControlTypeId.0),
        )?,
    )?;
    let button = strip.FindFirst(
        TreeScope_Descendants,
        &ui.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from("AddButton"))?,
    )?;
    button.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
}
enum Task {
    NewTab(usize),
    Scan(u64, Vec<(usize, Vec<usize>)>),
    Select(u64, usize, usize),
    Close(u64, usize, usize),
    Clear(u64),
}
pub const FAILED: u32 = WM_APP + 112;
pub struct Service {
    tx: Sender<Task>,
    rx: Receiver<(u64, usize, Vec<Vec<Tab>>)>,
    seq: u64,
}
impl Service {
    pub fn new_tab(&self, h: HWND) {
        if h.is_null() || self.tx.send(Task::NewTab(h as usize)).is_err() {
            explorer::fallback();
        }
    }
    pub fn start() -> Self {
        let (tx, jobs) = channel();
        let (send, rx) = channel();
        let thread = unsafe { GetCurrentThreadId() };
        std::thread::spawn(move || unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
            if let Ok(ui) =
                CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            {
                let mut seq = 0;
                let mut handles = vec![];
                for job in jobs {
                    match job {
                        Task::NewTab(h) => {
                            if keys::foreground(h as HWND) != "explorer.exe"
                                || add_button(&ui, h).and_then(|b| b.Invoke()).is_err()
                            {
                                explorer::fallback();
                            }
                        }
                        Task::Scan(g, apps) => {
                            seq = g;
                            handles.clear();
                            let mut apps = apps;
                            apps.sort_by_key(|(_, windows)| windows.len());
                            for (i, windows) in apps {
                                let groups = windows
                                    .into_iter()
                                    .map(|h| enumerate(&ui, h, &mut handles).unwrap_or_default())
                                    .collect();
                                let _ = send.send((g, i, groups));
                            }
                        }
                        Task::Close(g, h, id) => {
                            let ok = g == seq
                                && handles.get(id).is_some_and(|(owner, _, item, strip)| {
                                    *owner == h
                                        && IsWindow(h as HWND) != 0
                                        && close_one(&ui, strip, item).unwrap_or(false)
                                });
                            PostThreadMessageW(
                                thread,
                                if ok { CLOSED } else { CLOSE_FAILED },
                                g as usize,
                                id as isize,
                            );
                        }
                        Task::Select(g, h, id) => {
                            let ok = g == seq
                                && handles.get(id).is_some_and(|(parent, sel, _, _)| {
                                    *parent == h && IsWindow(h as HWND) != 0 && sel.Select().is_ok()
                                });
                            if !ok {
                                PostThreadMessageW(thread, FAILED, 0, 0);
                            }
                        }
                        Task::Clear(g) if g == seq => handles.clear(),
                        _ => {}
                    }
                }
            }
            CoUninitialize();
        });
        Self { tx, rx, seq: 0 }
    }
    pub fn scan(&mut self, apps: &[App], mode: usize) {
        self.seq += 1;
        if mode != 2 {
            let _ = self.tx.send(Task::Scan(
                self.seq,
                apps.iter()
                    .enumerate()
                    .filter(|(_, a)| supported(a))
                    .map(|(i, a)| (i, a.wins.iter().map(|w| w.0 as usize).collect()))
                    .collect(),
            ));
        }
    }
    pub fn poll(&self, apps: &mut [App], mode: usize, pick: Pick) -> bool {
        let mut changed = false;
        while let Ok((seq, i, groups)) = self.rx.try_recv() {
            if self.seq != seq || i >= apps.len() || groups.len() != apps[i].original().len() {
                continue;
            }
            if !groups.iter().any(|g| g.len() > 1) {
                continue;
            }
            let app = &mut apps[i];
            if app.deck.windows.is_empty() {
                app.deck.windows = app.wins.clone();
            }
            app.deck.tabs = groups;
            app.deck.flat = mode == 1;
            let offset = if pick.child.is_some() && pick.app == Some(i) {
                app.deck.offset
            } else {
                0
            };
            app.page(None, offset);
            changed = true;
        }
        changed
    }
    pub fn current(&self, sequence: usize) -> bool {
        self.seq as usize == sequence
    }
    pub fn close(&self, h: HWND, tab: &Tab) {
        let _ = self.tx.send(Task::Close(self.seq, h as usize, tab.id));
    }
    pub fn activate(&self, h: HWND, tab: &Tab) {
        let _ = self.tx.send(Task::Select(self.seq, h as usize, tab.id));
    }
    pub fn clear(&self) {
        let _ = self.tx.send(Task::Clear(self.seq));
    }
}
#[derive(Default)]
pub struct Deck {
    windows: Vec<(HWND, String)>,
    tabs: Vec<Vec<Tab>>,
    flat: bool,
    pub rotation: f32,
    pub parent_slot: usize,
    pub parent_offset: usize,
    pub parent_n: usize,
    pub armed: bool,
    pub boundary: f32,
    pub parent: Option<usize>,
    pub entries: Vec<(usize, Option<Tab>)>,
    pub offset: usize,
    pub count: usize,
}
pub const PAGE: usize = 8;
impl App {
    pub fn original(&self) -> &[(HWND, String)] {
        if self.deck.windows.is_empty() {
            &self.wins
        } else {
            &self.deck.windows
        }
    }
    pub fn paginate(&mut self) {
        if self.wins.len() > PAGE {
            self.deck.windows = self.wins.clone();
            self.deck.tabs = vec![vec![]; self.wins.len()];
            self.page(None, 0);
        }
    }
    pub fn tier(&self, c: Settings) -> Settings {
        if self.deck.flat || !self.deck.tabs.iter().any(|g| g.len() > 1) {
            return c;
        }
        let mut small = c;
        small.0[11] = small.0[11].min(90);
        small.0[9] = small.0[9].min(166);
        small.0[7] = small.0[7].min(215);
        small
    }
    pub fn step(&self, n: usize) -> f32 {
        if self.deck.parent.is_some() {
            0.32
        } else {
            spread(n)
        }
    }
    pub fn card(&self, c: Settings, t: f32, n: usize, k: usize) -> (i32, i32, i32, i32) {
        if self.deck.parent.is_none() {
            return thumb::card(self.tier(c), t, n, k);
        }
        let theta = t + (k as f32 - (n - 1) as f32 / 2.) * self.step(n);
        let w = c.0[11].min(96) as i32;
        let h = w * 4 / 5;
        let (base, stagger, width) = thumb::layout(self.tier(c), self.deck.parent_n);
        let r = (base + stagger + width * 0.65 + 66.).max(420.)
            + if n >= 7 && k % 2 == 1 { 14. } else { 0. };
        (
            (576. + theta.cos() * r).round() as i32 - w / 2,
            (576. + theta.sin() * r).round() as i32 - h / 2,
            w,
            h,
        )
    }
    pub fn enter(&mut self, parent: usize, slot: usize, boundary: f32) {
        let n = self.wins.len();
        self.deck.rotation = (slot as f32 - (n - 1) as f32 / 2.) * spread(n);
        self.deck.parent_offset = self.deck.offset;
        self.deck.parent_slot = slot;
        self.deck.parent_n = n;
        self.deck.boundary = boundary;
        self.deck.armed = false;
        self.page(Some(parent), 0)
    }
    pub fn remove_tab(&mut self, id: usize) -> bool {
        for group in &mut self.deck.tabs {
            if let Some(index) = group.iter().position(|tab| tab.id == id) {
                group.remove(index);
                self.page(self.deck.parent, self.deck.offset);
                return true;
            }
        }
        false
    }
    pub fn tab(&self, k: usize) -> Option<&Tab> {
        self.deck.entries.get(k)?.1.as_ref()
    }
    pub fn group(&self, k: usize) -> Option<(usize, usize)> {
        let d = &self.deck;
        if d.flat || d.parent.is_some() {
            return None;
        }
        let idx = d.entries.get(k).map_or(k, |e| e.0);
        let n = d.tabs.get(idx)?.len();
        (n > 1).then_some((idx, n))
    }
    pub fn page(&mut self, parent: Option<usize>, offset: usize) {
        let d = &mut self.deck;
        if d.windows.is_empty() {
            return;
        }
        if parent.is_none() {
            d.rotation = 0.;
        }
        d.parent = parent;
        let mut entries = vec![];
        for (i, tabs) in d.tabs.iter().enumerate() {
            if parent.is_some_and(|p| p != i) {
                continue;
            }
            if parent.is_none() {
                entries.push((i, None));
            }
            if parent.is_some() || d.flat {
                if parent.is_some() || !tabs.is_empty() {
                    entries.extend(tabs.iter().cloned().map(|t| (i, Some(t))))
                }
            }
        }
        d.count = entries.len();
        d.offset = offset.min((d.count.saturating_sub(1) / PAGE) * PAGE);
        d.entries = entries.into_iter().skip(d.offset).take(PAGE).collect();
        self.wins = d
            .entries
            .iter()
            .map(|(i, t)| {
                let (h, title) = &d.windows[*i];
                (
                    *h,
                    t.as_ref()
                        .map_or_else(|| title.clone(), |t| t.title.clone()),
                )
            })
            .collect();
    }
    pub fn pages(&self) -> usize {
        self.deck.count.div_ceil(PAGE)
    }
    pub fn flip(&mut self, back: bool) {
        let pages = self.pages();
        if pages < 2 {
            return;
        }
        let current = self.deck.offset / PAGE;
        self.page(
            self.deck.parent,
            (current + if back { pages - 1 } else { 1 }) % pages * PAGE,
        );
    }
    pub fn fan_angle(&self, i: usize, n: usize) -> f32 {
        angle(i, n) + self.deck.rotation
    }
    pub fn total(&self) -> usize {
        self.deck.count.max(self.wins.len())
    }
    pub fn caption(&self, k: usize) -> String {
        if let Some((_, n)) = self.group(k) {
            format!("{n} {}", tr("pestañas ›", "tabs ›"))
        } else {
            self.wins[k].1.clone()
        }
    }
    pub fn expandable(&self) -> bool {
        self.wins.len() > 1 || self.pages() > 1 || self.group(0).is_some()
    }
    pub fn base_window(&self) -> HWND {
        self.deck.windows.first().unwrap_or(&self.wins[0]).0
    }
}
impl Wheel {
    pub fn tab_card(&mut self, x: f32, y: f32, w: f32, h: f32, t: &Tab, active: bool, fg: u32) {
        let c = if t.selected || active {
            self.cfg.0[8] as u32
        } else {
            self.cfg.0[13] as u32
        };
        self.rounded(x + 7., y + 7., w - 14., 3., 1.5, c, 255);
        let side = (h * 0.34).clamp(14., 26.);
        let cx = x + w / 2.;
        let cy = y + 13. + side / 2.;
        if let Some(img) = &t.icon {
            let scale = side / img.width() as f32;
            self.p.draw_pixmap(
                0,
                0,
                img.as_ref().as_ref(),
                &PixmapPaint {
                    quality: tiny_skia::FilterQuality::Bilinear,
                    ..Default::default()
                },
                Transform::from_row(scale, 0., 0., scale, cx - side / 2., cy - side / 2.),
                None,
            );
        } else {
            self.dot(cx, cy, side / 2., c);
            self.label(
                cx,
                cy,
                &t.title
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .to_string(),
                side * 0.62,
                side,
                ink(c),
            );
        }
        let size = if w < 85. { 10. } else { 12. };
        let chars = ((w - 12.) / (size * 0.56)).floor() as usize;
        let rows = ((h - 16. - side) / (size + 2.)).floor().clamp(1., 4.) as usize;
        let mut rest = t.title.as_str();
        for j in 0..rows {
            let mut split = rest.char_indices().nth(chars).map_or(rest.len(), |a| a.0);
            if split < rest.len() {
                if let Some(idx) = rest[..split].rfind(' ').filter(|i| *i > split / 2) {
                    split = idx
                }
            }
            if j + 1 == rows {
                split = rest.len()
            }
            self.label(
                x + w / 2.,
                y + 21. + side + j as f32 * (size + 2.),
                &rest[..split],
                size,
                w - 10.,
                fg,
            );
            rest = rest[split..].trim_start();
            if rest.is_empty() {
                break;
            }
        }
    }
}
pub unsafe fn probe(apps: &[App]) {
    let jobs: Vec<_> = apps
        .iter()
        .filter(|a| supported(a))
        .map(|a| {
            (
                a.name.clone(),
                a.wins.iter().map(|w| w.0 as usize).collect::<Vec<_>>(),
            )
        })
        .collect();
    std::thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let ui: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let mut handles = vec![];
        let mut results = String::new();
        for (name, windows) in jobs {
            for h in windows {
                let start = std::time::Instant::now();
                let tabs = enumerate(&ui, h, &mut handles).unwrap_or_default();
                let count = tabs.iter().filter(|t| t.icon.is_some()).count();
                let closers = tabs.iter().filter(|t| close_button(&ui, &handles[t.id].2).ok().flatten().is_some()).count();
                let selected = tabs.iter().filter(|t| t.selected).count();
                let add = name=="explorer" && add_button(&ui,h).is_ok();
                results += &format!(
                    "{name}: {} tabs, {count} icons, {closers} close buttons, add={add}, {selected} selected in {:?}\n",
                    tabs.len(),
                    start.elapsed()
                );
            }
        }
        std::fs::write("target/tabs-check.txt", results).unwrap();
        drop((handles, ui));
        CoUninitialize();
    })
    .join()
    .unwrap()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> App {
        let wins = vec![(null_mut(), "A".into()), (null_mut(), "B".into())];
        let tabs = [3, 11]
            .into_iter()
            .map(|n| {
                (0..n)
                    .map(|id| Tab {
                        icon: None,
                        id,
                        title: format!("Tab {id}"),
                        selected: id == 0,
                    })
                    .collect()
            })
            .collect();
        App {
            deck: Deck {
                windows: wins.clone(),
                tabs,
                ..Default::default()
            },
            name: "explorer".into(),
            path: String::new(),
            wins,
            icon: None,
        }
    }
    #[test]
    fn many_windows_and_nested_tabs() {
        let mut a = sample();
        a.deck = Deck::default();
        a.wins = (0..25).map(|i| (null_mut(), i.to_string())).collect();
        a.paginate();
        assert_eq!(a.pages(), 4);
        a.flip(true);
        assert_eq!(a.wins[0].1, "24");
        a.flip(false);
        assert_eq!(a.wins.len(), 8);
        let mut cfg = Settings::default();
        cfg.0[9] = 200;
        cfg.0[11] = 168;
        cfg.0[7] = 235;
        a.deck.tabs[5] = sample().deck.tabs.remove(1);
        a.enter(5, 5, 392.);
        assert_eq!(a.wins.len(), 8);
        for deg in 0..360 {
            let t = (deg as f32).to_radians();
            let mut cards: Vec<_> = (0..8).map(|k| thumb::card(a.tier(cfg), t, 8, k)).collect();
            for k in 0..8 {
                let (x, y, w, h) = a.card(cfg, t + a.deck.rotation, 8, k);
                assert!(x >= 0 && y >= 0 && x + w <= 1152 && y + h <= 1152);
                for &(u, v, b, d) in &cards {
                    assert!(x + w <= u || u + b <= x || y + h <= v || v + d <= y);
                }
                cards.push((x, y, w, h));
            }
        }
        a.page(None, a.deck.parent_offset);
        assert_eq!(a.wins[5].1, "5");
    }
    #[test]
    fn closing_tabs_keeps_parent_and_clamps_page() {
        let mut app = sample();
        for tab in &mut app.deck.tabs[0] {
            tab.id += 100;
        }
        app.page(None, 0);
        app.enter(1, 1, 330.);
        app.flip(false);
        for id in (8..11).rev() {
            assert!(app.remove_tab(id));
        }
        assert_eq!(app.deck.offset, 0);
        for id in (1..8).rev() {
            assert!(app.remove_tab(id));
        }
        assert_eq!(app.deck.parent, Some(1));
        assert_eq!(app.wins.len(), 1);
        assert!(app.tab(0).is_some());
    }
    #[test]
    fn levels() {
        let mut a = sample();
        a.page(None, 0);
        assert_eq!(a.group(1), Some((1, 11)));
        a.page(Some(1), 0);
        assert_eq!(a.tab(0).unwrap().id, 0);
        assert_eq!(a.pages(), 2);
        a.flip(false);
        assert_eq!(a.tab(0).unwrap().id, 8);
        assert_eq!(a.wins.len(), 3);
        assert!(a.expandable());
        a.page(None, 0);
        assert_eq!(a.wins.len(), 2);
        a.deck.flat = true;
        a.page(None, 0);
        assert_eq!(a.total(), 16);
        assert!(a.tab(0).is_none());
        assert_eq!(a.tab(2).unwrap().id, 1);
        assert!(a.tab(4).is_none());
        a.flip(true);
        assert_eq!(a.tab(7).unwrap().id, 10);
    }
    #[test]
    fn native_selection() {
        use windows_sys::Win32::UI::Controls::*;
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_TAB_CLASSES,
            });
            let inst = GetModuleHandleW(null_mut());
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                wide("STATIC").as_ptr(),
                wide("Windows Pie test").as_ptr(),
                WS_POPUP,
                -5000,
                -5000,
                350,
                120,
                null_mut(),
                null_mut(),
                inst,
                null_mut(),
            );
            let tab = CreateWindowExW(
                0,
                WC_TABCONTROLW,
                null_mut(),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                340,
                110,
                h,
                null_mut(),
                inst,
                null_mut(),
            );
            assert!(!tab.is_null());
            for k in 0..3 {
                let mut name = wide(&format!("Example {k}"));
                let item = TCITEMW {
                    mask: TCIF_TEXT,
                    pszText: name.as_mut_ptr(),
                    ..zeroed()
                };
                assert_eq!(
                    SendMessageW(tab, TCM_INSERTITEMW, k, (&item as *const TCITEMW) as isize),
                    k as isize
                );
            }
            ShowWindow(h, SW_SHOWNOACTIVATE);
            let mut app = sample();
            app.deck = Default::default();
            app.wins = vec![(h, "Test".into())];
            let mut apps = [app];
            let mut service = Service::start();
            service.scan(&apps, 1);
            let start = std::time::Instant::now();
            let mut requested = false;
            let mut selected = false;
            while start.elapsed().as_secs() < 5 {
                let mut msg = zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                if service.poll(&mut apps, 1, Pick::default()) {
                    if let Some(t) = apps[0].tab(3) {
                        service.activate(h, t);
                        requested = true;
                    }
                }
                if SendMessageW(tab, TCM_GETCURSEL, 0, 0) == 2 {
                    selected = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            DestroyWindow(h);
            assert!(
                requested && selected,
                "requested={requested} selected={selected}"
            );
        }
    }
}

impl Wheel {
    pub(super) fn parents(
        &mut self,
        a: &App,
        i: usize,
        count: usize,
        x: f32,
        y: f32,
        fg: u32,
        draw_cards: bool,
    ) -> (f32, f32) {
        let mut anchor = (x, y);
        for k in 0..a.deck.parent_n {
            let (u, v, w, h) = thumb::card(a.tier(self.cfg), angle(i, count), a.deck.parent_n, k);
            let (u, v, w, h) = (u as f32, v as f32, w as f32, h as f32);
            let center = (u + w / 2., v + h / 2.);
            let selected = a.deck.parent_slot == k;
            if selected {
                anchor = center;
            }
            if !draw_cards {
                self.link(x, y, center.0, center.1, selected);
                continue;
            }
            self.rounded(
                u,
                v,
                w,
                h,
                self.cfg.thumbnail_corner(),
                if self.cfg.outline() {
                    self.cfg.0[if selected { 8 } else { 14 }] as u32
                } else {
                    self.cfg.surface()
                },
                255,
            );
            self.rounded(
                u + 2.,
                v + 2.,
                w - 4.,
                h - 4.,
                (self.cfg.thumbnail_corner() - 2.).max(0.),
                self.cfg.surface(),
                255,
            );
            let idx = a.deck.parent_offset + k;
            self.label(
                center.0,
                v + h - 11.,
                &a.deck.windows[idx].1,
                11.,
                w - 10.,
                fg,
            );
        }
        anchor
    }
}
