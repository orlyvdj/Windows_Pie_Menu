include!("layout.rs");
use super::*;
const EM_SETLIMITTEXT: u32 = 0x00c5;
pub const OPEN: u32 = WM_APP + 10;
pub const SAVE: u32 = WM_APP + 11;
pub const RESET: u32 = WM_APP + 12;
pub const MODS: [(&str, u32); 7] = [
    ("Ctrl", 2),
    ("Alt", 1),
    ("Mayús", 4),
    ("Ctrl + Alt", 3),
    ("Ctrl + Mayús", 6),
    ("Alt + Mayús", 5),
    ("Ctrl + Alt + Mayús", 7),
];
pub fn keys() -> Vec<(String, u32)> {
    let mut v = vec![(tr("Espacio", "Space").into(), 32)];
    for k in 0..11 {
        v.push((format!("F{}", k + 1), 112 + k))
    }
    for c in ('A'..='Z').chain('0'..='9') {
        v.push((c.to_string(), c as u32))
    }
    v.push((
        tr("Ratón lateral 1", "Mouse side 1").into(),
        VK_XBUTTON1 as u32,
    ));
    v.push((
        tr("Ratón lateral 2", "Mouse side 2").into(),
        VK_XBUTTON2 as u32,
    ));
    v
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings(pub [usize; 35]);
impl Default for Settings {
    fn default() -> Self {
        Self([
            0, 0, 4, 10, 4, 11, 26, 177, 0x5ae0be, 128, 48, 120, 0, 0x897466, 0x635246, 0, 7, 9, 7,
            8, 0, 0, 0, 0, 0x19171d, 0, 0, 0, 0x67cdbc, 0, 0, 23, 16, 8, 8,
        ])
    }
}
pub const COLORS: [u32; 5] = [0x5ae0be, 0x71bcff, 0xffac54, 0xc3a0ff, 0xff7992];
pub fn path() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
        .join("WindowsPie")
        .join("settings.txt")
}
impl Settings {
    fn valid(&self) -> bool {
        let v = self.0;
        (8..=70).contains(&v[6])
            && (120..=235).contains(&v[7])
            && (110..=200).contains(&v[9])
            && (24..=72).contains(&v[10])
            && (72..=168).contains(&v[11])
            && v[12] < theme::THEMES.len()
            && [8, 13, 14, 24, 28].iter().all(|i| v[*i] <= 0xffffff)
            && v[15] < 2
            && v[20] < 3
            && v[21] < 2
            && v[22] <= 65
            && v[23] <= 100
            && v[27] <= 1
            && v[29] <= 4
            && v[30] <= 360
            && (5..=60).contains(&v[31])
            && (5..=60).contains(&v[32])
            && v[33] <= 100
            && v[34] <= 100
            && keys::INDEX.into_iter().enumerate().all(|(i, j)| {
                if i >= 3 && v[j] == 7 {
                    return v[j + 1] < 50;
                }
                let side_button = (48..50).contains(&v[j + 1]);
                (v[j] < 7 || (v[j] == 8 && side_button))
                    && v[j + 1] < 50
                    && !(v[j] == 2 && !side_button && (v[j + 1] == 0 || v[j + 1] >= 12))
                    && keys::INDEX[..i].iter().all(|&k| v[j..j + 2] != v[k..k + 2])
            })
    }
    pub fn load() -> Self {
        if let Ok(s) = std::fs::read_to_string(path()) {
            if let Ok(v) = s
                .lines()
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<Vec<usize>, _>>()
            {
                if matches!(v.len(), 15 | 20 | 21 | 22 | 24 | 25 | 30 | 31) {
                    let mut c = Self::default();
                    c.0[..v.len()].copy_from_slice(&v);
                    // Former background gradient fields are reserved for older settings files.
                    c.0[25..27].fill(0);
                    c.0[29] = c.0[29].min(4);
                    if v.len() < 24 {
                        c.material_defaults();
                    } else if v.len() < 25 {
                        c.0[24] = c.theme().surface as usize;
                    }
                    if c.valid() {
                        return c;
                    }
                }
                if v.len() == 9 && v[8] < 5 {
                    let mut c = Self::default();
                    c.0[..8].copy_from_slice(&v[..8]);
                    c.0[8] = COLORS[v[8]] as usize;
                    if c.valid() {
                        return c;
                    }
                }
                if let Ok(a) = v.try_into() {
                    let mut c = Self(a);
                    c.0[25..27].fill(0);
                    c.0[29] = c.0[29].min(4);
                    if c.valid() {
                        return c;
                    }
                }
            }
        }
        Self::default()
    }
    pub fn save(&self, rules: &keys::Rules) -> std::io::Result<()> {
        let p = path();
        std::fs::create_dir_all(p.parent().unwrap())?;
        std::fs::write(
            p,
            format!(
                "{}\n{}",
                self.0.map(|x| x.to_string()).join(" "),
                rules.join("\n")
            ),
        )
    }
    pub unsafe fn bind(&self, h: HWND) -> bool {
        self.register(h).is_empty()
    }
    pub unsafe fn register(&self, h: HWND) -> String {
        for id in keys::IDS {
            UnregisterHotKey(h, id);
        }
        let mut conflicts = vec![];
        for (i, id) in keys::IDS.into_iter().enumerate() {
            if let Some((m, k)) = keys::chord(*self, i) {
                if keys::mouse_button(k) {
                    continue;
                }
                if keys::reserved(m, k) || RegisterHotKey(h, id, m | MOD_NOREPEAT, k) == 0 {
                    let j = keys::INDEX[i];
                    conflicts.push(format!(
                        "{} + {}",
                        options(j)[self.0[j]],
                        options(j + 1)[self.0[j + 1]]
                    ));
                }
            }
        }
        if conflicts.is_empty() {
            String::new()
        } else {
            format!(
                "{} {}. {}",
                tr(
                    "Atajo ocupado o reservado por Windows:",
                    "Shortcut busy or reserved by Windows:"
                ),
                conflicts.join(", "),
                tr("Elige otra combinación.", "Choose another combination.")
            )
        }
    }
}
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;
pub fn tr<'a>(es: &'a str, en: &'a str) -> &'a str {
    if unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 1023 == 10 {
        es
    } else {
        en
    }
}
pub fn ink(bg: u32) -> u32 {
    if ((bg >> 16) * 299 + ((bg >> 8) & 255) * 587 + (bg & 255) * 114) > 143000 {
        0x19171d
    } else {
        0xf6f3f0
    }
}
fn bgr(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
fn numeric(i: usize) -> bool {
    matches!(i, 6 | 7 | 9 | 10 | 11 | 22 | 23 | 30..=34)
}
fn parse_number(i: usize, input: &str) -> Option<i32> {
    if matches!(i, 31 | 32) {
        let value = input.replace(',', ".").parse::<f32>().ok()?;
        value.is_finite().then(|| (value * 10.).round() as i32)
    } else {
        input.parse().ok()
    }
}
fn color(i: usize) -> bool {
    matches!(i, 8 | 13 | 14 | 24 | 26 | 28)
}
unsafe fn field(h: HWND, i: usize) -> HWND {
    GetDlgItem(h, 100 + i as i32)
}
unsafe fn val(h: HWND, i: usize) -> usize {
    GetWindowLongPtrW(field(h, i), GWLP_USERDATA) as usize
}
unsafe fn options(i: usize) -> Vec<String> {
    if i == 27 {
        return [tr("Sólido", "Solid"), tr("Gradiente", "Gradient")]
            .map(str::to_owned)
            .to_vec();
    }
    if i == 29 {
        return [
            tr("Del tema", "Theme"),
            tr("Redondo", "Round"),
            tr("Cuadrado", "Square"),
            tr("Esquinas redondeadas", "Rounded square"),
            tr("Sin contorno", "No outline"),
        ]
        .map(str::to_owned)
        .to_vec();
    }
    if i == 21 {
        return vec![
            tr("Normal", "Default").into(),
            tr("Nueva pestaña", "New tab").into(),
        ];
    }
    if i == 20 {
        return vec![
            tr("Por ventana", "By window").into(),
            tr("Al mismo nivel", "Same level").into(),
            tr("Desactivadas", "Off").into(),
        ];
    }
    if i == 15 {
        return vec![
            tr("Porción radial", "Radial fan").into(),
            tr("Mini barra", "Mini bar").into(),
        ];
    }
    if i == 12 {
        return theme::THEMES
            .iter()
            .enumerate()
            .map(|(index, theme)| {
                match index {
                    0 => tr("Oscuro", "Dark"),
                    1 => tr("Claro", "Light"),
                    2 => tr("Aire", "Air"),
                    _ => theme.name,
                }
                .into()
            })
            .collect();
    }
    if i % 2 == 0 {
        let mut names = MODS
            .map(|m| m.0.replace("Mayús", tr("Mayús", "Shift")))
            .to_vec();
        names.push(tr("Desactivado", "Disabled").into());
        names.push(tr("Sin modificador", "No modifier").into());
        names
    } else {
        keys().into_iter().map(|k| k.0).collect()
    }
}
unsafe fn set(h: HWND, i: usize, v: usize) {
    if matches!(i, 25 | 26) {
        return;
    }
    let f = field(h, i);
    SetWindowLongPtrW(f, GWLP_USERDATA, v as isize);
    let s = if matches!(i, 31 | 32) {
        format!("{:.1}", v as f32 / 10.)
    } else if numeric(i) {
        v.to_string()
    } else if color(i) {
        format!("#{v:06X}")
    } else {
        options(i)[v].clone()
    };
    SetWindowTextW(f, wide(&s).as_ptr());
    InvalidateRect(f, null_mut(), 1);
}
unsafe fn paint_theme(h: HWND) {
    let dark = (ink(theme::get(val(h, 12)).panel) != 0x19171d) as i32;
    DwmSetWindowAttribute(
        h,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        (&dark as *const i32).cast(),
        4,
    );
    RedrawWindow(
        h,
        null_mut(),
        null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
    );
}
struct ThemeEdit {
    source: String,
    values: presets::Values,
    rename: bool,
}

thread_local! {
    static THEME_EDIT: std::cell::RefCell<Option<ThemeEdit>> = const { std::cell::RefCell::new(None) };
}

unsafe fn reset_theme_edit(h: HWND) {
    NAME_OPEN.set(false);
    THEME_EDIT.with(|edit| edit.replace(None));
    SetWindowTextW(GetDlgItem(h, 510), wide(tr("Guardar", "Save")).as_ptr());
    place_page(h);
}

unsafe fn manage_theme(h: HWND, name: &str, values: presets::Values, action: usize) {
    close_picker(h);
    reset_theme_edit(h);
    match action {
        0 => {
            for (field, value) in presets::fields(values) {
                set(h, field, value);
            }
            set_theme_name(h, name);
            paint_theme(h);
        }
        1 | 2 => {
            let rename = action == 1;
            THEME_EDIT.with(|edit| {
                edit.replace(Some(ThemeEdit {
                    source: name.to_owned(),
                    values,
                    rename,
                }))
            });
            let suggested = if rename {
                name.to_owned()
            } else {
                format!(
                    "{}{}",
                    name.chars().take(24).collect::<String>(),
                    tr(" copia", " copy")
                )
            };
            NAME_OPEN.set(true);
            let input = GetDlgItem(h, 509);
            SetWindowTextW(input, wide(&suggested).as_ptr());
            SetWindowTextW(
                GetDlgItem(h, 510),
                wide(if rename {
                    tr("Renombrar", "Rename")
                } else {
                    tr("Duplicar", "Duplicate")
                })
                .as_ptr(),
            );
            place_page(h);
            SetFocus(input);
            SendMessageW(input, 0x00b1, 0, -1);
        }
        3 => {
            let message = format!(
                "{}

{name}",
                tr("¿Eliminar este tema guardado?", "Delete this saved theme?")
            );
            if MessageBoxW(
                h,
                wide(&message).as_ptr(),
                wide("Windows Pie").as_ptr(),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            ) == IDYES
            {
                if presets::delete(name).is_err() {
                    alert(
                        h,
                        tr(
                            "No se pudo eliminar el tema.",
                            "Could not delete the theme.",
                        ),
                    );
                } else if read_edit(field(h, 12)) == name {
                    set(h, 12, val(h, 12));
                    set_theme_name(h, "");
                }
            }
        }
        _ => {}
    }
}

unsafe fn append_keyboard_groups(menu: HMENU, selected: usize) {
    let labels = [
        tr("Teclas especiales", "Special keys"),
        tr("Teclas de función", "Function keys"),
        tr("Letras", "Letters"),
        tr("Números", "Numbers"),
        tr("Botones del ratón", "Mouse buttons"),
    ];
    let groups = labels.map(|_| CreatePopupMenu());
    for (index, (name, key)) in keys().into_iter().enumerate() {
        let group = match key {
            112..=135 => 1,
            65..=90 => 2,
            48..=57 => 3,
            _ if keys::mouse_button(key) => 4,
            _ => 0,
        };
        AppendMenuW(
            groups[group],
            if index == selected {
                MF_CHECKED
            } else {
                MF_STRING
            },
            index + 1,
            wide(&name).as_ptr(),
        );
    }
    for (group, label) in groups.into_iter().zip(labels) {
        AppendMenuW(menu, MF_POPUP, group as usize, wide(label).as_ptr());
    }
}

unsafe fn choose(h: HWND, i: usize) {
    if color(i) {
        open_picker(h, i);
        return;
    }
    let previous = val(h, i);
    let custom = if i == 12 { presets::list() } else { Vec::new() };
    let names = options(i);
    let mut rect = zeroed();
    GetWindowRect(field(h, i), &mut rect);
    let menu = CreatePopupMenu();
    if keys::INDEX.iter().any(|&field| i == field + 1) {
        append_keyboard_groups(menu, previous);
    } else {
        for (index, name) in names.iter().enumerate() {
            AppendMenuW(
                menu,
                (if index == previous { MF_CHECKED } else { 0 })
                    | if index == 7 && matches!(i, 0 | 2 | 4) {
                        MF_GRAYED
                    } else if index == 8 && keys::INDEX.contains(&i) && val(h, i + 1) < 48 {
                        MF_GRAYED
                    } else {
                        0
                    },
                index + 1,
                wide(name).as_ptr(),
            );
        }
    }
    if !custom.is_empty() {
        let submenu = CreatePopupMenu();
        for (index, (name, _)) in custom.iter().enumerate() {
            let actions = CreatePopupMenu();
            for (action, label) in [
                tr("Aplicar a la vista previa", "Apply to preview"),
                tr("Renombrar", "Rename"),
                tr("Duplicar", "Duplicate"),
                tr("Eliminar…", "Delete…"),
            ]
            .into_iter()
            .enumerate()
            {
                AppendMenuW(
                    actions,
                    MF_STRING,
                    names.len() + index * 4 + action + 1,
                    wide(label).as_ptr(),
                );
            }
            AppendMenuW(
                submenu,
                MF_POPUP
                    | if index > 0 && index % 20 == 0 {
                        MF_MENUBREAK
                    } else {
                        0
                    },
                actions as usize,
                wide(&name.replace('&', "&&")).as_ptr(),
            );
        }
        AppendMenuW(
            menu,
            MF_POPUP,
            submenu as usize,
            wide(tr("Mis temas", "My themes")).as_ptr(),
        );
    }
    let result = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY,
        rect.left,
        rect.bottom,
        0,
        h,
        null_mut(),
    );
    DestroyMenu(menu);
    if result <= 0 {
        return;
    }
    let v = result as usize - 1;
    if v >= names.len() {
        let item = v - names.len();
        if let Some((name, values)) = custom.get(item / 4) {
            manage_theme(h, name, *values, item % 4);
        }
        return;
    }
    if keys::INDEX.iter().any(|&field| i == field + 1) {
        let modifier = val(h, i - 1);
        if v >= 48 && previous < 48 && modifier != 7 {
            set(h, i - 1, 8);
        } else if v < 48 && modifier == 8 {
            set(h, i - 1, 0);
        }
    }
    set(h, i, v);
    if i == 12 {
        close_picker(h);
        reset_theme_edit(h);
        set_theme_name(h, "");
        let theme = theme::get(v);
        let mut defaults = Settings::default();
        defaults.0[12] = v;
        defaults.material_defaults();
        set(h, 22, defaults.0[22]);
        set(h, 23, defaults.0[23]);
        set(h, 24, defaults.0[24]);
        refresh(h, 22);
        refresh(h, 23);
        for (field, color) in [(8, theme.accent), (13, theme.line), (14, theme.border)] {
            set(h, field, color as usize);
        }
    }
    paint_theme(h);
}
unsafe fn fill_rect(dc: HDC, r: RECT, c: u32) {
    SetDCBrushColor(dc, bgr(c));
    FillRect(dc, &r, GetStockObject(DC_BRUSH) as HBRUSH);
}
unsafe fn text(dc: HDC, r: RECT, s: &str, c: u32, align: u32) {
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, bgr(c));
    DrawTextW(
        dc,
        wide(s).as_mut_ptr(),
        -1,
        &mut r.clone(),
        DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | align,
    );
}
thread_local! {
    static RECORD_ROW: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

unsafe fn finish_recording(h: HWND) -> Option<usize> {
    keys::stop_recording();
    let row = RECORD_ROW.replace(None)?;
    SetWindowTextW(
        GetDlgItem(h, 740 + row as i32),
        wide(tr("Grabar", "Record")).as_ptr(),
    );
    Some(row)
}

unsafe fn record_shortcut(h: HWND, key: u32, modifiers: u32) {
    let Some(row) = finish_recording(h) else {
        return;
    };
    if key == VK_ESCAPE as u32 {
        return;
    }
    let mouse = keys::mouse_button(key);
    let key_index = keys().iter().position(|&(_, vk)| vk == key);
    let modifier_index = if mouse && modifiers == 0 {
        Some(8)
    } else {
        MODS.iter().position(|&(_, mask)| mask == modifiers)
    };
    if let (Some(key_index), Some(modifier_index)) = (key_index, modifier_index)
        && !keys::reserved(modifiers, key)
        && (mouse || modifier_index != 2 || (1..12).contains(&key_index))
    {
        let field = keys::INDEX[row];
        let duplicate = keys::INDEX.iter().any(|&other| {
            other != field && val(h, other) == modifier_index && val(h, other + 1) == key_index
        });
        if !duplicate {
            set(h, field, modifier_index);
            set(h, field + 1, key_index);
            return;
        }
        alert(
            h,
            tr(
                "Esta combinación ya está asignada.",
                "This shortcut is already assigned.",
            ),
        );
    } else {
        alert(
            h,
            tr(
                "Usa Ctrl, Alt o Mayús con una tecla admitida, o pulsa un botón lateral.",
                "Use Ctrl, Alt or Shift with a supported key, or press a mouse side button.",
            ),
        );
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    let theme = theme::get(val(h, 12));
    let (bg, plate, fg) = (theme.panel, theme.plate, ink(theme.panel));
    let light = fg == 0x19171d;
    let muted = if light { 0x525d68 } else { 0xbfc6d1 };
    let accent = val(h, 8) as u32;
    match m {
        WM_DPICHANGED => {
            relayout(h, (w & 65535) as u32, *(l as *const RECT), false);
            return 0;
        }
        WM_DISPLAYCHANGE | WM_EXITSIZEMOVE => {
            if IsIconic(h) == 0 {
                fit_current(h);
            }
        }
        WM_SETTINGCHANGE if w == SPI_SETWORKAREA as usize => {
            fit_current(h);
        }
        keys::RECORDED => {
            record_shortcut(h, w as u32, l as u32);
            return 0;
        }
        WM_ACTIVATE if w & 0xffff == WA_INACTIVE as usize => {
            finish_recording(h);
        }
        WM_CLOSE => {
            finish_recording(h);
            close_picker(h);
            reset_theme_edit(h);
            ShowWindow(h, SW_HIDE);
            return 0;
        }
        WM_COMMAND => {
            let id = w as u32;
            if !matches!(id, 740..=744) && id >> 16 == 0 {
                finish_recording(h);
            }
            match id {
                740..=744 => {
                    let row = (id - 740) as usize;
                    if finish_recording(h) == Some(row) {
                        return 0;
                    }
                    if keys::start_recording(h) {
                        RECORD_ROW.set(Some(row));
                        SetWindowTextW(
                            GetDlgItem(h, id as i32),
                            wide(tr("Pulsa el atajo…", "Press shortcut…")).as_ptr(),
                        );
                    } else {
                        alert(
                            h,
                            tr(
                                "No se pudo iniciar la grabación del atajo.",
                                "Could not start shortcut recording.",
                            ),
                        );
                    }
                    return 0;
                }
                530..=532 => {
                    SECTION.set((id - 530) as usize);
                    place_page(h);
                    for tab in 530..=532 {
                        InvalidateRect(GetDlgItem(h, tab), null_mut(), 0);
                    }
                    return 0;
                }
                516 => {
                    close_picker(h);
                    NAME_OPEN.set(true);
                    place_page(h);
                    let input = GetDlgItem(h, 509);
                    SetFocus(input);
                    SendMessageW(input, 0x00b1, 0, -1);
                    return 0;
                }
                510 => {
                    let name = read_edit(GetDlgItem(h, 509));
                    let result = THEME_EDIT.with(|state| match state.borrow().as_ref() {
                        Some(edit) => presets::copy(&edit.source, &name, edit.values, edit.rename),
                        None => presets::save(&name, presets::values(draft(h))),
                    });
                    match result {
                        Ok(()) => {
                            if let Some((_, values)) = presets::list()
                                .into_iter()
                                .find(|(saved, _)| saved == name.trim())
                            {
                                manage_theme(h, name.trim(), values, 0);
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => alert(
                            h,
                            tr(
                                "Ya existe un tema con ese nombre.",
                                "A theme with that name already exists.",
                            ),
                        ),
                        Err(_) => alert(
                            h,
                            tr(
                                "Escribe un nombre de hasta 32 caracteres o revisa el acceso a la carpeta de temas.",
                                "Use a name up to 32 characters and check theme folder access.",
                            ),
                        ),
                    }
                    return 0;
                }
                515 => {
                    reset_theme_edit(h);
                    SetFocus(GetDlgItem(h, 516));
                    return 0;
                }
                512 => {
                    close_picker(h);
                    return 0;
                }
                _ => {}
            }
            if (id & 0xffff) == 511 && id >> 16 == EN_CHANGE {
                update_hex(h);
                return 0;
            }
            if id == 503 {
                PLAYER.set(!PLAYER.get());
                SetWindowTextW(
                    l as HWND,
                    wide(if PLAYER.get() {
                        tr("Ventanas", "Windows")
                    } else {
                        tr("Reproductor", "Player")
                    })
                    .as_ptr(),
                );
                EnableWindow(GetDlgItem(h, DENSE as i32), (!PLAYER.get()) as i32);
                refresh(h, 0);
                return 0;
            }
            if id == 502 {
                switch_page(h);
                return 0;
            }
            if (700..705).contains(&id) {
                let i = (id - 700) as usize;
                let f = field(h, keys::INDEX[i]);
                let mut rect = zeroed();
                GetWindowRect(l as HWND, &mut rect);
                let menu = CreatePopupMenu();
                let mut names: Vec<_> = scan()
                    .into_iter()
                    .map(|app| app.name.to_lowercase() + ".exe")
                    .collect();
                names.sort();
                names.dedup();
                for (j, name) in names.iter().enumerate() {
                    AppendMenuW(menu, 0, j + 1, wide(name).as_ptr());
                }
                let k = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_NONOTIFY,
                    rect.left,
                    rect.bottom,
                    0,
                    h,
                    null_mut(),
                );
                DestroyMenu(menu);
                if k > 0 && !f.is_null() {
                    let e = GetDlgItem(h, 600 + i as i32);
                    let name = &names[k as usize - 1];
                    let old = read_edit(e);
                    let mut items: Vec<_> = old
                        .split([',', ';'])
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !items.iter().any(|s| s.eq_ignore_ascii_case(name)) {
                        items.push(name)
                    }
                    SetWindowTextW(e, wide(&items.join(", ")).as_ptr());
                }
                return 0;
            }

            if id == DENSE {
                MANY.set(!MANY.get());
                SetWindowTextW(
                    l as HWND,
                    wide(if MANY.get() {
                        tr("Ver 3 ventanas", "Show 3 windows")
                    } else {
                        tr("Ver 8 ventanas", "Show 8 windows")
                    })
                    .as_ptr(),
                );
                refresh(h, 0);
                return 0;
            }
            let control = (id & 65535) as usize;
            if (100..135).contains(&control) && numeric(control - 100) {
                let i = control - 100;
                match id >> 16 {
                    EN_CHANGE => {
                        let mut b = [0; 32];
                        let n = GetWindowTextW(l as HWND, b.as_mut_ptr(), 32);
                        if let Some(v) =
                            parse_number(i, &String::from_utf16_lossy(&b[..n as usize]))
                        {
                            let (lo, hi) = range(i);
                            if (lo..=hi).contains(&v) {
                                SetWindowLongPtrW(l as HWND, GWLP_USERDATA, v as isize);
                                refresh(h, i);
                            }
                        }
                    }
                    EN_SETFOCUS => {
                        GUIDE.set(i);
                        refresh(h, i);
                    }
                    EN_KILLFOCUS => {
                        GUIDE.set(0);
                        refresh(h, i);
                    }
                    _ => {}
                }
                return 0;
            }

            if [SAVE, RESET].contains(&id) {
                PostThreadMessageW(GetCurrentThreadId(), id, 0, 0);
                return 0;
            }
            if (100..135).contains(&id) && !numeric(id as usize - 100) {
                choose(h, id as usize - 100);
                return 0;
            }
        }
        WM_ERASEBKGND => {
            let mut r = zeroed();
            GetClientRect(h, &mut r);
            fill_rect(w as HDC, r, bg);
            return 1;
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let dc = w as HDC;
            let id = GetDlgCtrlID(l as HWND);
            let c = if m == WM_CTLCOLOREDIT { plate } else { bg };
            SetBkColor(dc, bgr(c));
            SetDCBrushColor(dc, bgr(c));
            SetTextColor(dc, bgr(if id == 70 { muted } else { fg }));
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_DRAWITEM => {
            let d = &*(l as *const DRAWITEMSTRUCT);
            let dc = d.hDC;
            let id = d.CtlID;
            let mut r = d.rcItem;
            let mut buf = [0; 128];
            let n = GetWindowTextW(d.hwndItem, buf.as_mut_ptr(), 128);
            let s = String::from_utf16_lossy(&buf[..n as usize]);
            let primary = id == SAVE;
            let selected_tab = (530..=532).contains(&id) && id as usize - 530 == SECTION.get();
            let col = if primary {
                accent
            } else if selected_tab {
                plate
            } else if (530..=532).contains(&id) {
                bg
            } else {
                plate
            };
            let border = if d.itemState & 17 != 0 {
                accent
            } else if (530..=532).contains(&id) && !selected_tab {
                bg
            } else if light {
                0xcbd1da
            } else {
                0x4a4b54
            };
            fill_rect(dc, r, bg);
            let corner = 12;
            let pen = SelectObject(dc, GetStockObject(DC_PEN));
            let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
            SetDCPenColor(dc, bgr(border));
            SetDCBrushColor(dc, bgr(col));
            RoundRect(dc, r.left, r.top, r.right, r.bottom, px(corner), px(corner));
            SelectObject(dc, pen);
            SelectObject(dc, brush);
            InflateRect(&mut r, -1, -1);
            if (100..135).contains(&id) {
                let i = id as usize - 100;
                if color(i) {
                    fill_rect(
                        dc,
                        RECT {
                            left: px(10),
                            top: px(6),
                            right: px(25),
                            bottom: r.bottom - px(5),
                        },
                        val(h, i) as u32,
                    );
                    r.left += px(30);
                } else {
                    let mut a = r;
                    a.left = a.right - px(24);
                    text(dc, a, "▾", muted, DT_CENTER);
                    r.left += px(10);
                }
                text(dc, r, &s, fg, DT_LEFT);
            } else {
                text(
                    dc,
                    r,
                    &s,
                    if primary {
                        ink(col)
                    } else if (530..=532).contains(&id) && !selected_tab {
                        muted
                    } else {
                        fg
                    },
                    DT_CENTER,
                );
            }
            return 1;
        }
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(h, &mut ps);
            let icon = SendMessageW(h, WM_GETICON, ICON_BIG as usize, 0) as HICON;
            if !icon.is_null() {
                DrawIconEx(
                    dc,
                    px(24),
                    px(14),
                    icon,
                    px(38),
                    px(38),
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
            }
            let rule = if light { 0xd4d8df } else { 0x383a44 };
            for y in [66, 608] {
                fill_rect(
                    dc,
                    RECT {
                        left: px(24),
                        top: px(y),
                        right: px(1036),
                        bottom: px(y + 1),
                    },
                    rule,
                );
            }
            if !ADVANCED.get() {
                fill_rect(
                    dc,
                    RECT {
                        left: px(588),
                        top: px(88),
                        right: px(589),
                        bottom: px(574),
                    },
                    rule,
                );
                if PICKER.get().is_none() {
                    let rows: &[i32] = match SECTION.get() {
                        0 => &[213, 363],
                        1 => &[298],
                        _ => &[259, 405],
                    };
                    for &y in rows {
                        fill_rect(
                            dc,
                            RECT {
                                left: px(606),
                                top: px(y),
                                right: px(1036),
                                bottom: px(y + 1),
                            },
                            rule,
                        );
                    }
                }
            }
            EndPaint(h, &ps);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
pub unsafe fn alert(h: HWND, s: &str) {
    MessageBoxW(
        h,
        wide(s).as_ptr(),
        wide("Windows Pie").as_ptr(),
        MB_ICONWARNING,
    );
}
pub struct Panel {
    pub h: HWND,
}
impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.h);
            CONTROLS.with(|c| c.borrow_mut().clear());
            for f in FONTS.replace([null_mut(); 4]) {
                DeleteObject(f);
            }
        }
    }
}
impl Panel {
    pub unsafe fn new() -> Self {
        let class = wide("WindowsPieOptions");
        let inst = GetModuleHandleW(null_mut());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hIcon: LoadIconW(inst, 101 as _),
            hInstance: inst,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        });
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(canvas),
            hInstance: inst,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: wide("PieCanvas").as_ptr(),
            ..zeroed()
        });
        let style = STYLE;
        let h = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.as_ptr(),
            wide(tr(
                "Windows Pie   ·   Configuración",
                "Windows Pie   ·   Settings",
            ))
            .as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            WIDTH,
            HEIGHT,
            null_mut(),
            null_mut(),
            inst,
            null_mut(),
        );
        assert!(!h.is_null());
        let group = std::cell::Cell::new(None);
        let add = |cls: &str, s: &str, x, y, w, height, style, id: usize, f: usize| {
            let c = CreateWindowExW(
                0,
                wide(cls).as_ptr(),
                wide(s).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                x,
                y,
                w,
                height,
                h,
                id as HMENU,
                inst,
                null_mut(),
            );
            assert!(!c.is_null());
            CONTROLS.with(|a| {
                a.borrow_mut().push(Control {
                    h: c,
                    x,
                    y,
                    w,
                    height,
                    font: f,
                    section: group.get(),
                })
            });
        };
        let label = |s: &str, x, y, w| add("STATIC", s, x, y, w, 24, 0, 0, 0);
        let button = |s: &str, x, y, w, id| {
            add(
                "BUTTON",
                s,
                x,
                y,
                w,
                if y < 620 { 28 } else { 32 },
                WS_TABSTOP | BS_OWNERDRAW as u32,
                id,
                0,
            )
        };
        add("STATIC", "Windows Pie", 76, 16, 260, 38, 0, 0, 2);
        button(
            tr("Atajos, multimedia y pestañas", "Shortcuts, media and tabs"),
            744,
            16,
            292,
            502,
        );
        add(
            "STATIC",
            tr("Vista previa", "Preview"),
            24,
            88,
            182,
            26,
            0,
            0,
            2,
        );
        button(tr("Reproductor", "Player"), 268, 86, 145, 503);
        button(
            tr("Ver 8 ventanas", "Show 8 windows"),
            425,
            86,
            148,
            DENSE as usize,
        );
        add("PieCanvas", "", 24, 128, 549, 442, 0, PREVIEW as usize, 0);
        for (index, title) in [
            tr("Apariencia", "Appearance"),
            tr("Geometría", "Geometry"),
            tr("Conexiones", "Connectors"),
        ]
        .into_iter()
        .enumerate()
        {
            button(title, 606 + index as i32 * 145, 86, 140, 530 + index);
        }

        let heading = |text, y| add("STATIC", text, 606, y, 430, 32, 0, 0, 3);
        let slider = |i, name, y, unit| {
            label(name, 606, y, 158);
            add("PieCanvas", "", 764, y, 205, 24, WS_TABSTOP, 200 + i, 0);
            let style = WS_TABSTOP
                | ES_CENTER as u32
                | if matches!(i, 31 | 32) {
                    0
                } else {
                    ES_NUMBER as u32
                };
            add("EDIT", "", 972, y, 45, 24, style, 100 + i, 0);
            add("STATIC", unit, 1022, y + 3, 18, 19, 0, 70, 0);
        };

        group.set(Some(0));
        heading(tr("Tema", "Theme"), 139);
        button("", 606, 177, 430, 112);
        heading(tr("Colores", "Colors"), 228);
        for (i, label_text, column, row) in [
            (24, tr("Fondo", "Background"), 0, 0),
            (8, tr("Selección", "Selection"), 1, 0),
            (14, tr("Bordes", "Borders"), 0, 1),
            (13, tr("Conexiones", "Connectors"), 1, 1),
        ] {
            let x = 606 + column * 223;
            let y = 266 + row * 45;
            label(label_text, x, y, 102);
            button("", x + 104, y - 2, 105, 100 + i);
        }
        heading(tr("Material", "Material"), 380);
        slider(22, tr("Transparencia", "Transparency"), 425, "%");
        slider(23, tr("Desenfoque", "Blur"), 467, "%");

        group.set(Some(1));
        heading(tr("Dimensiones", "Dimensions"), 139);
        slider(9, tr("Radio de rueda", "Wheel radius"), 183, "px");
        slider(10, tr("Iconos", "Icons"), 221, "px");
        slider(11, tr("Miniaturas", "Thumbnails"), 259, "px");
        heading(tr("Gestos", "Gestures"), 316);
        slider(6, tr("Zona central", "Dead zone"), 358, "px");
        slider(7, tr("Abrir cuña", "Open fan"), 396, "px");
        label(tr("Contorno", "Outline"), 606, 454, 150);
        button("", 764, 452, 272, 129);

        group.set(Some(2));
        heading(tr("Gradiente", "Gradient"), 139);
        label(tr("Estilo de línea", "Line style"), 606, 185, 158);
        button("", 764, 183, 142, 127);
        button("", 921, 183, 115, 128);
        slider(30, tr("Ángulo", "Angle"), 223, "°");
        heading(tr("Línea activa", "Active line"), 273);
        slider(31, tr("Grosor", "Width"), 316, "px");
        slider(33, tr("Transparencia", "Transparency"), 355, "%");
        heading(tr("Línea inactiva", "Inactive line"), 416);
        slider(32, tr("Grosor", "Width"), 458, "px");
        slider(34, tr("Transparencia", "Transparency"), 497, "%");

        group.set(None);
        add(
            "STATIC",
            tr("COLOR DEL TEMA", "THEME COLOR"),
            606,
            88,
            430,
            32,
            0,
            514,
            2,
        );
        add("PieCanvas", "", 606, 137, 430, 286, 0, 513, 0);
        add(
            "EDIT",
            "",
            606,
            447,
            185,
            28,
            WS_TABSTOP | ES_AUTOHSCROLL as u32,
            511,
            0,
        );
        SendMessageW(GetDlgItem(h, 511), EM_SETLIMITTEXT, 7, 0);
        button(tr("Listo", "Done"), 919, 447, 117, 512);

        add(
            "STATIC",
            tr("Nombre del tema", "Theme name"),
            606,
            540,
            430,
            22,
            0,
            519,
            1,
        );
        add(
            "EDIT",
            "",
            606,
            568,
            203,
            28,
            WS_TABSTOP | ES_AUTOHSCROLL as u32,
            509,
            0,
        );
        SendMessageW(GetDlgItem(h, 509), EM_SETLIMITTEXT, 32, 0);
        button(tr("Cancelar", "Cancel"), 818, 568, 98, 515);
        button(tr("Guardar", "Save"), 925, 568, 111, 510);
        for i in 0..3 {
            let y = 560 + i as i32;
            button("", 745, y, 167, 100 + i * 2);
            button("", 922, y, 114, 101 + i * 2);
        }
        button(tr("Restablecer", "Reset"), 24, 626, 144, RESET as usize);
        button(tr("Guardar tema", "Save theme"), 744, 626, 154, 516);
        button(tr("Aplicar", "Apply"), 914, 626, 122, SAVE as usize);
        SECOND.set(CONTROLS.with(|c| c.borrow().len()));
        add(
            "STATIC",
            tr("ATAJOS Y PRIORIDAD", "SHORTCUTS AND PRIORITY"),
            36,
            92,
            460,
            24,
            0,
            0,
            1,
        );
        add(
            "STATIC",
            tr(
                "Windows Pie cede los atajos detectados en el menú de la aplicación activa. Para atajos internos, añade el programa a su fila.",
                "Windows Pie yields to shortcuts listed in the active app’s menu. Add apps with private shortcuts to their row.",
            ),
            24,
            126,
            1010,
            44,
            0,
            70,
            0,
        );
        for (s, x) in [
            (tr("Acción", "Action"), 24),
            (tr("Combinación", "Shortcut"), 214),
            (
                tr(
                    "Dar prioridad a estos programas",
                    "Give these apps priority",
                ),
                675,
            ),
        ] {
            add("STATIC", s, x, 180, 314, 26, 0, 0, 1);
        }
        for (j, (i, s)) in [
            (0, tr("Abrir rueda", "Open wheel")),
            (3, tr("Alternativo 1", "Alternate 1")),
            (4, tr("Alternativo 2", "Alternate 2")),
            (1, tr("Configuración", "Settings")),
            (2, tr("Salir", "Quit")),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 212 + j as i32 * 44;
            label(s, 24, y + 4, 176);
            if i >= 3 {
                button("", 214, y, 172, 100 + keys::INDEX[i]);
                button("", 396, y, 122, 101 + keys::INDEX[i]);
            }
            button(tr("Grabar", "Record"), 530, y, 132, 740 + i);
            add(
                "EDIT",
                "",
                675,
                y + 2,
                305,
                28,
                WS_TABSTOP | ES_AUTOHSCROLL as u32,
                600 + i,
                0,
            );
            button("+", 992, y, 44, 700 + i);
        }
        add(
            "STATIC",
            tr(
                "Usa + para elegir una aplicación abierta o escribe nombres separados por comas, por ejemplo code.exe, blender.exe.",
                "Use + to pick an open app or enter comma-separated names, e.g. code.exe, blender.exe.",
            ),
            24,
            437,
            1010,
            45,
            0,
            70,
            0,
        );
        add(
            "STATIC",
            tr("MULTIMEDIA Y PESTAÑAS", "MEDIA AND TABS"),
            36,
            488,
            410,
            24,
            0,
            0,
            1,
        );
        label(tr("Controles", "Controls"), 24, 519, 167);
        button("", 214, 514, 214, 115);
        add(
            "STATIC",
            tr(
                "Arrastra la barra de progreso para avanzar o retroceder.",
                "Drag the progress bar to seek.",
            ),
            465,
            518,
            566,
            30,
            0,
            70,
            0,
        );
        label(tr("Pestañas", "Tabs"), 24, 554, 165);
        button("", 214, 549, 214, 120);
        add(
            "STATIC",
            tr(
                "Rueda para ver más. Clic central para cerrar una pestaña.",
                "Scroll for more. Middle-click to close a tab.",
            ),
            465,
            553,
            564,
            30,
            0,
            70,
            0,
        );
        label("Win + E", 24, 589, 165);
        button("", 214, 584, 214, 121);
        add(
            "STATIC",
            tr(
                "Reutiliza el Explorador aunque esté minimizado.",
                "Reuse Explorer even when minimized.",
            ),
            465,
            588,
            564,
            30,
            0,
            70,
            0,
        );
        place_page(h);
        let mut rect = zeroed();
        GetWindowRect(h, &mut rect);
        relayout(h, GetDpiForWindow(h), rect, true);
        Self { h }
    }
    pub unsafe fn fill(&self, c: Settings) {
        self.set_rules(&keys::read_rules());
        for (i, v) in c.0.into_iter().enumerate() {
            set(self.h, i, v)
        }
        close_picker(self.h);
        reset_theme_edit(self.h);
        let matching = presets::list()
            .into_iter()
            .find(|(_, values)| *values == presets::values(c));
        set_theme_name(self.h, matching.as_ref().map_or("", |(name, _)| name));
        paint_theme(self.h);
    }
    pub unsafe fn set_rules(&self, rules: &keys::Rules) {
        for (i, s) in rules.iter().enumerate() {
            SetWindowTextW(GetDlgItem(self.h, 600 + i as i32), wide(s).as_ptr());
        }
    }
    pub unsafe fn rules(&self) -> keys::Rules {
        std::array::from_fn(|i| read_edit(GetDlgItem(self.h, 600 + i as i32)))
    }
    pub unsafe fn read(&self) -> Option<Settings> {
        let mut c = Settings::default();
        for (i, v) in c.0.iter_mut().enumerate() {
            *v = if numeric(i) {
                let mut b = [0; 32];
                let n = GetWindowTextW(field(self.h, i), b.as_mut_ptr(), 32);
                usize::try_from(parse_number(
                    i,
                    &String::from_utf16_lossy(&b[..n as usize]),
                )?)
                .ok()?
            } else {
                val(self.h, i)
            };
        }
        c.valid().then_some(c)
    }
    pub unsafe fn show(&self, c: Settings) {
        self.fill(c);
        ShowWindow(self.h, SW_RESTORE);
        fit_current(self.h);
        SetForegroundWindow(self.h);
    }
}
