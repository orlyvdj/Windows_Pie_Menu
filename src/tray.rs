use super::*;
use windows_sys::Win32::System::Registry::*;
pub const MENU: u32 = WM_APP + 40;
const CALLBACK: u32 = WM_APP + 41;
pub const RESTORE: u32 = WM_APP + 42;
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub(super) unsafe fn startup() -> bool {
    RegGetValueW(
        HKEY_CURRENT_USER,
        wide(RUN).as_ptr(),
        wide("WindowsPie").as_ptr(),
        RRF_RT_REG_SZ,
        null_mut(),
        null_mut(),
        null_mut(),
    ) == 0
}
fn disabled_path() -> std::path::PathBuf {
    config::path().with_file_name("startup-disabled")
}

pub unsafe fn initialize_startup() -> bool {
    match disabled_path().try_exists() {
        Ok(true) => true,
        Ok(false) => startup() || register_startup(),
        Err(_) => false,
    }
}

unsafe fn toggle() -> bool {
    let disabled = disabled_path();
    if startup() {
        if std::fs::create_dir_all(disabled.parent().unwrap()).is_err()
            || std::fs::write(&disabled, []).is_err()
        {
            return false;
        }
        let removed = RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            wide(RUN).as_ptr(),
            wide("WindowsPie").as_ptr(),
        ) == 0;
        if !removed {
            let _ = std::fs::remove_file(disabled);
        }
        return removed;
    }

    if !register_startup() {
        return false;
    }
    match std::fs::remove_file(disabled) {
        Ok(()) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(_) => {
            RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                wide(RUN).as_ptr(),
                wide("WindowsPie").as_ptr(),
            );
            false
        }
    }
}

unsafe fn register_startup() -> bool {
    let name = wide("WindowsPie");
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let value = wide(&format!("\"{}\"", exe.display()));
    RegSetKeyValueW(
        HKEY_CURRENT_USER,
        wide(RUN).as_ptr(),
        name.as_ptr(),
        REG_SZ,
        value.as_ptr().cast(),
        (value.len() * 2) as u32,
    ) == 0
}
thread_local! {static RESTART:u32=unsafe{RegisterWindowMessageW(wide("TaskbarCreated").as_ptr())};}
pub unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    if m == CALLBACK {
        match l as u32 {
            WM_RBUTTONUP | WM_CONTEXTMENU => {
                PostMessageW(h, MENU, 0, 0);
            }
            WM_LBUTTONDBLCLK => {
                PostMessageW(h, OPEN, 0, 0);
            }
            _ => {}
        }
        return 0;
    }
    if m >= 0xc000 && RESTART.with(|id| *id == m) {
        PostMessageW(h, RESTORE, 0, 0);
    }
    DefWindowProcW(h, m, w, l)
}
pub struct Tray(NOTIFYICONDATAW);
impl Tray {
    pub unsafe fn new(h: HWND) -> Self {
        let mut data: NOTIFYICONDATAW = zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = h;
        data.uID = 1;
        data.uCallbackMessage = CALLBACK;
        data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        data.hIcon = LoadIconW(GetModuleHandleW(null_mut()), 101 as _);
        let tip = wide("Windows Pie");
        data.szTip[..tip.len()].copy_from_slice(&tip);
        RESTART.with(|_| {});
        let t = Self(data);
        t.add();
        t
    }
    pub unsafe fn add(&self) -> bool {
        Shell_NotifyIconW(NIM_ADD, &self.0) != 0
    }
    pub unsafe fn menu(&self, panel: HWND) -> bool {
        let mut pt = zeroed();
        GetCursorPos(&mut pt);
        let menu = CreatePopupMenu();
        AppendMenuW(menu, 0, 1, wide(tr("Configuración…", "Settings…")).as_ptr());
        AppendMenuW(
            menu,
            if startup() { MF_CHECKED } else { 0 },
            2,
            wide(tr("Iniciar con Windows", "Start with Windows")).as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
        AppendMenuW(
            menu,
            0,
            3,
            wide(tr("Salir de Windows Pie", "Exit Windows Pie")).as_ptr(),
        );
        let h = self.0.hWnd;
        SetForegroundWindow(h);
        let action = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            h,
            null_mut(),
        );
        DestroyMenu(menu);
        PostMessageW(h, WM_NULL, 0, 0);
        match action {
            1 => {
                if IsWindowVisible(panel) != 0 {
                    ShowWindow(panel, SW_RESTORE);
                    SetForegroundWindow(panel);
                } else {
                    PostMessageW(h, OPEN, 0, 0);
                }
            }
            2 => {
                if !toggle() {
                    alert(
                        panel,
                        tr(
                            "No se pudo cambiar el inicio automático.",
                            "Could not change startup.",
                        ),
                    )
                }
            }
            3 => return true,
            _ => {}
        }
        false
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.0);
        }
    }
}
impl Tray {
    pub unsafe fn present(&self) -> bool {
        let id = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: self.0.hWnd,
            uID: 1,
            ..zeroed()
        };
        let mut r = zeroed();
        Shell_NotifyIconGetRect(&id, &mut r) >= 0
    }
}
