use super::*;
use std::cell::Cell;
pub const OPEN_TAB: u32 = WM_APP + 115;
thread_local! { static HELD:Cell<bool>=const{Cell::new(false)}; }
unsafe extern "system" fn filter(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let event = &*(l as *const KBDLLHOOKSTRUCT);
        if event.vkCode == 69 && event.flags & LLKHF_INJECTED == 0 {
            if HELD.get() {
                if event.flags & LLKHF_UP != 0 {
                    HELD.set(false);
                }
                return 1;
            }
            let down = |k: u16| GetAsyncKeyState(k as i32) < 0;
            if event.flags & LLKHF_UP == 0
                && (down(VK_LWIN) || down(VK_RWIN))
                && ![VK_CONTROL, VK_MENU, VK_SHIFT].into_iter().any(down)
                && !FindWindowW(wide("CabinetWClass").as_ptr(), null_mut()).is_null()
                && PostThreadMessageW(GetCurrentThreadId(), OPEN_TAB, 0, 0) != 0
            {
                HELD.set(true);
                // Suppress Start on Win release without sending an application shortcut.
                keybd_event(0xe8, 0, 0, 0);
                keybd_event(0xe8, 0, KEYEVENTF_KEYUP, 0);
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}
#[derive(Default)]
pub struct Shortcut(HHOOK);
impl Shortcut {
    pub unsafe fn set(&mut self, c: Settings) -> bool {
        if c.0[21] == 0 {
            if !self.0.is_null() {
                UnhookWindowsHookEx(self.0);
                self.0 = null_mut();
                HELD.set(false);
            }
            return true;
        }
        if self.0.is_null() {
            self.0 = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(filter),
                GetModuleHandleW(null_mut()),
                0,
            );
        }
        !self.0.is_null()
    }
}
impl Drop for Shortcut {
    fn drop(&mut self) {
        unsafe {
            self.set(Settings::default());
        }
    }
}
unsafe extern "system" fn find(h: HWND, l: LPARAM) -> i32 {
    let mut class = [0; 64];
    let n = GetClassNameW(h, class.as_mut_ptr(), 64);
    let mut cloak = 0u32;
    if IsWindowVisible(h) != 0
        && class[..n as usize]
            .iter()
            .copied()
            .eq("CabinetWClass".encode_utf16())
        && DwmGetWindowAttribute(h, DWMWA_CLOAKED as _, (&mut cloak as *mut u32).cast(), 4) >= 0
        && cloak == 0
        && keys::foreground(h) == "explorer.exe"
    {
        *(l as *mut HWND) = h;
        return 0;
    }
    1
}
pub unsafe fn target() -> HWND {
    let mut h: HWND = null_mut();
    EnumWindows(Some(find), (&mut h as *mut HWND) as _);
    if !h.is_null() {
        if IsIconic(h) != 0 {
            ShowWindowAsync(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
    }
    h
}
pub fn fallback() {
    if let Some(dir) = std::env::var_os("WINDIR") {
        let _ =
            std::process::Command::new(std::path::PathBuf::from(dir).join("explorer.exe")).spawn();
    }
}
