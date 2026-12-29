use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Accessibility::*;
pub const FOCUS: u32 = WM_APP + 55;
pub const IDS: [i32; 5] = [1, 4, 2, 5, 6];
pub const INDEX: [usize; 5] = [0, 2, 4, 16, 18];
pub type Rules = [String; 5];
pub fn read_rules() -> Rules {
    let text = std::fs::read_to_string(config::path()).unwrap_or_default();
    std::array::from_fn(|i| text.lines().nth(i + 1).unwrap_or_default().into())
}
pub fn chord(c: Settings, i: usize) -> Option<(u32, u32)> {
    let j = INDEX[i];
    if c.0[j] == 7 {
        return None;
    }
    Some((
        config::MODS.get(c.0[j]).map_or(0, |entry| entry.1),
        config::keys()[c.0[j + 1]].1,
    ))
}
pub fn mouse_button(key: u32) -> bool {
    key == u32::from(VK_XBUTTON1) || key == u32::from(VK_XBUTTON2)
}

#[derive(Clone, Copy)]
struct MouseBinding {
    target: HWND,
    id: i32,
    modifiers: u32,
    key: u32,
}

thread_local! {
    static MOUSE_BINDINGS: Cell<[Option<MouseBinding>; 5]> = const { Cell::new([None; 5]) };
    static MOUSE_HELD: Cell<[bool; 2]> = const { Cell::new([false; 2]) };
}

pub const RECORDED: u32 = WM_APP + 118;

thread_local! {
    static RECORD_TARGET: Cell<HWND> = const { Cell::new(null_mut()) };
    static RECORD_HOOK: Cell<HHOOK> = const { Cell::new(null_mut()) };
}

pub unsafe fn start_recording(panel: HWND) -> bool {
    stop_recording();
    let hook = SetWindowsHookExW(
        WH_KEYBOARD_LL,
        Some(record_keyboard),
        GetModuleHandleW(null_mut()),
        0,
    );
    if hook.is_null() {
        return false;
    }
    RECORD_HOOK.set(hook);
    RECORD_TARGET.set(panel);
    true
}

pub unsafe fn stop_recording() {
    RECORD_TARGET.set(null_mut());
    let hook = RECORD_HOOK.replace(null_mut());
    if !hook.is_null() {
        UnhookWindowsHookEx(hook);
    }
}

unsafe fn modifiers() -> u32 {
    [
        (VK_CONTROL, MOD_CONTROL),
        (VK_MENU, MOD_ALT),
        (VK_SHIFT, MOD_SHIFT),
    ]
    .into_iter()
    .filter(|(vk, _)| GetAsyncKeyState(*vk as i32) < 0)
    .fold(0, |mask, (_, modifier)| mask | modifier)
}

unsafe fn record(key: u32, modifiers: u32) -> bool {
    let target = RECORD_TARGET.get();
    if target.is_null() || GetForegroundWindow() != target {
        return false;
    }
    let win_pressed = GetAsyncKeyState(VK_LWIN as i32) < 0 || GetAsyncKeyState(VK_RWIN as i32) < 0;
    let flags = modifiers | if win_pressed { MOD_WIN } else { 0 };
    if PostMessageW(target, RECORDED, key as usize, flags as isize) == 0 {
        return false;
    }
    RECORD_TARGET.set(null_mut());
    true
}

unsafe extern "system" fn record_keyboard(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(message as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let event = &*(data as *const KBDLLHOOKSTRUCT);
        let key = event.vkCode as u16;
        if event.flags & LLKHF_INJECTED == 0
            && !matches!(
                key,
                VK_CONTROL
                    | VK_LCONTROL
                    | VK_RCONTROL
                    | VK_MENU
                    | VK_LMENU
                    | VK_RMENU
                    | VK_SHIFT
                    | VK_LSHIFT
                    | VK_RSHIFT
                    | VK_LWIN
                    | VK_RWIN
            )
            && record(event.vkCode, modifiers())
        {
            return 1;
        }
    }
    CallNextHookEx(null_mut(), code, message, data)
}

pub unsafe fn held(key: u16) -> bool {
    match key {
        VK_XBUTTON1 => MOUSE_HELD.get()[0],
        VK_XBUTTON2 => MOUSE_HELD.get()[1],
        _ => GetAsyncKeyState(key as i32) < 0,
    }
}

unsafe extern "system" fn mouse_hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(message as u32, WM_XBUTTONDOWN | WM_XBUTTONUP) {
        let event = &*(data as *const MSLLHOOKSTRUCT);
        let button = event.mouseData >> 16;
        if matches!(button, 1 | 2) && event.flags & LLMHF_INJECTED == 0 {
            let index = (button - 1) as usize;
            let mut held = MOUSE_HELD.get();
            if message == WM_XBUTTONUP as usize {
                if held[index] {
                    held[index] = false;
                    MOUSE_HELD.set(held);
                    return 1;
                }
            } else {
                let key = [VK_XBUTTON1, VK_XBUTTON2][index] as u32;
                let modifiers = modifiers();
                if record(key, modifiers) {
                    held[index] = true;
                    MOUSE_HELD.set(held);
                    return 1;
                }
                if let Some(binding) = MOUSE_BINDINGS
                    .get()
                    .into_iter()
                    .flatten()
                    .find(|binding| binding.key == key && binding.modifiers == modifiers)
                    && PostMessageW(
                        binding.target,
                        WM_HOTKEY,
                        binding.id as usize,
                        (key << 16 | modifiers) as isize,
                    ) != 0
                {
                    held[index] = true;
                    MOUSE_HELD.set(held);
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(null_mut(), code, message, data)
}

pub fn reserved(m: u32, k: u32) -> bool {
    matches!(
        (m, k),
        (1, 115 | 32) | (2, 115) | (3, 32 | 70 | 73 | 76 | 77 | 82) | (5, 44) | (4, 121)
    )
}
fn normalized(s: &str) -> String {
    s.to_lowercase()
        .replace([' ', '&'], "")
        .replace("control", "ctrl")
        .replace("mayús", "shift")
        .replace("espacio", "space")
        .replace("barra", "")
}
fn parse(s: &str) -> Option<(u32, u32)> {
    let s = normalized(s);
    let mut m = 0;
    let mut key = 0;
    for part in s.split('+') {
        match part {
            "ctrl" | "strg" => m |= MOD_CONTROL,
            "shift" => m |= MOD_SHIFT,
            "alt" => m |= MOD_ALT,
            "space" => key = 32,
            p if p.len() == 1 => key = p.as_bytes()[0].to_ascii_uppercase() as u32,
            p if p.starts_with('f') => key = 111u32.checked_add(p[1..].parse::<u32>().ok()?)?,
            _ => return None,
        }
    }
    Some((m, key))
}
unsafe fn menu_keys(menu: HMENU, depth: usize, out: &mut Vec<(u32, u32)>) {
    if menu.is_null() || depth > 5 {
        return;
    }
    for i in 0..GetMenuItemCount(menu).min(160) {
        let mut text = [0; 240];
        let n = GetMenuStringW(menu, i as u32, text.as_mut_ptr(), 240, MF_BYPOSITION);
        if n > 0 {
            let s = String::from_utf16_lossy(&text[..n as usize]);
            if let Some((_, key)) = s.rsplit_once('\t') {
                if let Some(c) = parse(key) {
                    out.push(c)
                }
            }
        }
        menu_keys(GetSubMenu(menu, i), depth + 1, out);
    }
}
fn excludes(rule: &str, exe: &str) -> bool {
    rule.split([',', ';']).any(|s| {
        !s.trim().is_empty()
            && s.trim().to_lowercase().trim_end_matches(".exe") == exe.trim_end_matches(".exe")
    })
}
pub(super) unsafe fn foreground(h: HWND) -> String {
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if proc.is_null() {
        return String::new();
    }
    let mut buf = [0; 2048];
    let mut len = 2048;
    let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
    CloseHandle(proc);
    if ok == 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
        .rsplit('\\')
        .next()
        .unwrap_or("")
        .to_lowercase()
}
unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    PostThreadMessageW(GetCurrentThreadId(), FOCUS, 0, 0);
}
pub struct Focus {
    hook: HWINEVENTHOOK,
    mouse: HHOOK,
    pub rules: Rules,
    paused: [bool; 5],
}
impl Focus {
    pub unsafe fn new() -> Self {
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        Self {
            hook,
            mouse: SetWindowsHookExW(
                WH_MOUSE_LL,
                Some(mouse_hook),
                GetModuleHandleW(null_mut()),
                0,
            ),
            rules: read_rules(),
            paused: [false; 5],
        }
    }
    pub fn mouse_available(&self) -> bool {
        !self.mouse.is_null()
    }

    pub unsafe fn update(&mut self, h: HWND, c: Settings, reset: bool) {
        let front = GetForegroundWindow();
        let exe = foreground(front);
        let mut menus = vec![];
        menu_keys(GetMenu(front), 0, &mut menus);
        let mut mouse = [None; 5];
        for (i, id) in IDS.into_iter().enumerate() {
            if reset {
                self.paused[i] = false;
            }
            if let Some((m, k)) = chord(c, i) {
                let editor = matches!(
                    exe.as_str(),
                    "code.exe"
                        | "devenv.exe"
                        | "cursor.exe"
                        | "idea64.exe"
                        | "pycharm64.exe"
                        | "photoshop.exe"
                        | "blender.exe"
                        | "notepad++.exe"
                        | "krita.exe"
                        | "excel.exe"
                        | "winword.exe"
                );
                let pause = menus.contains(&(m, k))
                    || excludes(&self.rules[i], &exe)
                    || (editor && (m, k) == (2, 32))
                    || reserved(m, k);
                if mouse_button(k) {
                    if !pause {
                        mouse[i] = Some(MouseBinding {
                            target: h,
                            id,
                            modifiers: m,
                            key: k,
                        });
                    }
                    continue;
                }
                if pause && !self.paused[i] {
                    UnregisterHotKey(h, id);
                    self.paused[i] = true;
                } else if !pause && self.paused[i] {
                    self.paused[i] = RegisterHotKey(h, id, m | MOD_NOREPEAT, k) == 0;
                }
            }
        }
        MOUSE_BINDINGS.set(mouse);
    }
}
impl Drop for Focus {
    fn drop(&mut self) {
        unsafe {
            UnhookWinEvent(self.hook);
            if !self.mouse.is_null() {
                UnhookWindowsHookEx(self.mouse);
            }
            MOUSE_BINDINGS.set([None; 5]);
            MOUSE_HELD.set([false; 2]);
        }
    }
}
#[test]
fn check_rules() {
    assert_eq!(parse("Ctrl + Mayús + F10"), Some((6, 121)));
    assert_eq!(parse("Ctrl+Espacio"), Some((2, 32)));
    assert!(excludes("Photoshop.exe, Blender", "blender.exe"));
    assert!(!excludes("Code", "codeblocks.exe"));
    assert!(reserved(1, 115));
    assert!(!reserved(6, 122));
}
pub unsafe fn verify(h: HWND, panel: HWND, c: Settings) {
    let mut test = c;
    test.0[16] = 6;
    test.0[17] = 8;
    test.0[18] = 6;
    test.0[19] = 9;
    assert!(test.bind(h));
    let mut watch = Focus::new();
    assert!(!watch.hook.is_null());
    let front = foreground(GetForegroundWindow());
    if !front.is_empty() {
        watch.rules[3] = front;
        watch.update(h, test, true);
        assert_ne!(
            RegisterHotKey(panel, 99, MOD_CONTROL | MOD_SHIFT | MOD_ALT, VK_F8 as u32),
            0
        );
        assert_eq!(
            RegisterHotKey(panel, 100, MOD_CONTROL | MOD_SHIFT | MOD_ALT, VK_F9 as u32),
            0
        );
        UnregisterHotKey(panel, 99);
        watch.rules[3].clear();
        watch.update(h, test, false);
        assert_eq!(
            RegisterHotKey(panel, 99, MOD_CONTROL | MOD_SHIFT | MOD_ALT, VK_F8 as u32),
            0
        );
    }
    assert!(c.bind(h));
}
