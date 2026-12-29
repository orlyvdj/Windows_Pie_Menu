use super::*;

pub struct Theme {
    pub name: &'static str,
    pub surface: u32,
    pub panel: u32,
    pub plate: u32,
    pub accent: u32,
    pub line: u32,
    pub border: u32,
    pub opacity: u8,
    pub blur: usize,
}

const fn theme(name: &'static str, colors: [u32; 6], opacity: u8, blur: usize) -> Theme {
    let [surface, panel, plate, accent, line, border] = colors;
    Theme {
        name,
        surface,
        panel,
        plate,
        accent,
        line,
        border,
        opacity,
        blur,
    }
}

pub const THEMES: [Theme; 10] = [
    theme(
        "Oscuro",
        [0x19171d, 0x1e1c20, 0x2b292d, 0x5ae0be, 0x897466, 0x635246],
        255,
        0,
    ),
    theme(
        "Claro",
        [0xf6f3ef, 0xf3f1ef, 0xffffff, 0x007e6b, 0x8a7466, 0xb7a69a],
        255,
        0,
    ),
    theme(
        "Aire",
        [0x162331, 0x15202c, 0x223447, 0x7ceadf, 0x56898e, 0x668294],
        174,
        0,
    ),
    theme(
        "Glass",
        [0x252044, 0x201c33, 0x332c51, 0xd3beff, 0x8669ac, 0x8a78a7],
        182,
        45,
    ),
    theme(
        "macOS Glass",
        [0xf1f4fb, 0xe6ebf4, 0xf8faff, 0x2165c7, 0x7597bf, 0xc0cce1],
        166,
        24,
    ),
    theme(
        "Ubuntu",
        [0x33202e, 0x291e28, 0x45323e, 0xff945b, 0xac6655, 0x886577],
        255,
        0,
    ),
    theme(
        "Zorin",
        [0xe8f5fb, 0xe5f0f8, 0xf8fcff, 0x006d9c, 0x518ca7, 0x9ebdce],
        255,
        0,
    ),
    theme(
        "Plasma",
        [0x172b32, 0x132229, 0x253d46, 0x64e2fc, 0x4c8799, 0x567985],
        255,
        0,
    ),
    theme(
        "Windows",
        [0x202935, 0x19232e, 0x2c3949, 0x91c9ff, 0x5b81a8, 0x607a97],
        210,
        45,
    ),
    theme(
        "macOS Blur",
        [0xe8ecf5, 0xe4e9f1, 0xf6f8fc, 0x315eae, 0x8294b7, 0xa2afc9],
        207,
        78,
    ),
];

pub fn get(index: usize) -> &'static Theme {
    THEMES.get(index).unwrap_or(&THEMES[0])
}

impl Settings {
    pub fn surface(self) -> u32 {
        self.0[24] as u32
    }

    pub fn material_defaults(&mut self) {
        self.0[22] = ((255 - usize::from(self.theme().opacity)) * 100 + 127) / 255;
        self.0[23] = self.theme().blur;
        self.0[24] = self.theme().surface as usize;
    }

    pub fn opacity(self) -> u8 {
        (255 - (self.0[22] * 255 + 50) / 100) as u8
    }

    pub fn node_corner(self) -> Option<f32> {
        match self.0[29] {
            1 => return None,
            2 => return Some(0.),
            3 => return Some(0.42),
            _ => {}
        }
        match self.0[12] {
            4 => Some(0.62),
            5 => Some(0.40),
            6 => Some(0.57),
            7 => Some(0.22),
            8 => Some(0.32),
            9 => Some(0.46),
            _ => None,
        }
    }

    pub fn outline(self) -> bool {
        self.0[29] < 4
    }

    pub fn thumbnail_corner(self) -> f32 {
        match self.0[29] {
            2 => 0.,
            3 => 8.,
            _ => self.card_corner().min(12.),
        }
    }

    pub fn card_corner(self) -> f32 {
        match self.0[29] {
            1 => return 100.,
            2 => return 0.,
            3 => return 12.,
            _ => {}
        }
        match self.0[12] {
            4 => 16.,
            9 => 12.,
            3 | 6 => 10.,
            5 | 8 => 8.,
            7 => 5.,
            _ => 3.,
        }
    }

    pub fn theme(self) -> &'static Theme {
        get(self.0[12])
    }
}

// Snapshot at activation. Downsampling averages the desktop, then HALFTONE
// interpolates the result back to the overlay's size.
pub unsafe fn backdrop(origin: POINT, strength: usize) -> Option<Dib> {
    let desktop = GetDC(null_mut());
    if desktop.is_null() {
        return None;
    }
    let sample = 144 - (strength as i32 * 128 / 100);
    let small = Dib::new(sample);
    SetStretchBltMode(small.dc, HALFTONE);
    let ok = StretchBlt(
        small.dc,
        0,
        0,
        sample,
        sample,
        desktop,
        origin.x - 576,
        origin.y - 576,
        1152,
        1152,
        SRCCOPY,
    );
    ReleaseDC(null_mut(), desktop);
    if ok == 0 {
        return None;
    }
    let blurred = Dib::new(1152);
    SetStretchBltMode(blurred.dc, HALFTONE);
    let ok = StretchBlt(
        blurred.dc, 0, 0, 1152, 1152, small.dc, 0, 0, sample, sample, SRCCOPY,
    );
    GdiFlush();
    (ok != 0).then_some(blurred)
}
