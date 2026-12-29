use super::*;

#[derive(Clone, Copy)]
pub struct Picker {
    pub field: usize,
    hue: f32,
    saturation: f32,
    value: f32,
    drag_hue: bool,
}

impl Picker {
    pub fn new(field: usize, color: u32) -> Self {
        let [_, r, g, b] = color.to_be_bytes();
        let (r, g, b) = (f32::from(r), f32::from(g), f32::from(b));
        let high = r.max(g).max(b);
        let delta = high - r.min(g).min(b);
        let hue = if delta == 0. {
            0.
        } else if high == r {
            (g - b) / delta
        } else if high == g {
            2. + (b - r) / delta
        } else {
            4. + (r - g) / delta
        };
        Self {
            field,
            hue: hue.rem_euclid(6.) / 6.,
            saturation: if high == 0. { 0. } else { delta / high },
            value: high / 255.,
            drag_hue: false,
        }
    }

    fn rgb(hue: f32, saturation: f32, value: f32) -> [u8; 3] {
        let component = |offset: f32| {
            let k = (hue * 6. + offset) % 6.;
            (255. * value * (1. - saturation * k.min(4. - k).clamp(0., 1.))).round() as u8
        };
        [component(5.), component(3.), component(1.)]
    }

    pub fn color(self) -> usize {
        let [r, g, b] = Self::rgb(self.hue, self.saturation, self.value);
        u32::from_be_bytes([0, r, g, b]) as usize
    }

    pub fn drag(&mut self, x: f32, y: f32, start: bool) {
        if start {
            self.drag_hue = y > 0.80;
        }
        let x = ((x - 0.05) / 0.90).clamp(0., 1.);
        if self.drag_hue {
            self.hue = x.min(0.99999);
        } else {
            self.saturation = x;
            self.value = (1. - (y - 0.06) / 0.70).clamp(0., 1.);
        }
    }

    pub unsafe fn paint(self, dc: HDC, width: i32, height: i32, panel: u32) {
        let draw = |top: f32, size: f32, hue_only: bool| {
            const W: usize = 180;
            let rows = if hue_only { 1 } else { 96 };
            let mut pixels = Vec::with_capacity(W * rows);
            for row in 0..rows {
                for col in 0..W {
                    let x = col as f32 / (W - 1) as f32;
                    let [r, g, b] = if hue_only {
                        Self::rgb(x, 1., 1.)
                    } else {
                        Self::rgb(self.hue, x, 1. - row as f32 / (rows - 1) as f32)
                    };
                    pixels.push(u32::from_be_bytes([0, r, g, b]));
                }
            }
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = W as i32;
            info.bmiHeader.biHeight = -(rows as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            StretchDIBits(
                dc,
                width / 20,
                (top * height as f32) as i32,
                width * 9 / 10,
                (size * height as f32) as i32,
                0,
                0,
                W as i32,
                rows as i32,
                pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        };
        SetDCBrushColor(dc, panel.swap_bytes() >> 8);
        FillRect(
            dc,
            &RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            },
            GetStockObject(DC_BRUSH) as _,
        );
        draw(0.06, 0.70, false);
        draw(0.83, 0.09, true);
        let old_pen = SelectObject(dc, GetStockObject(DC_PEN));
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        for (x, y) in [
            (self.saturation, 0.06 + (1. - self.value) * 0.70),
            (self.hue, 0.875),
        ] {
            let x = ((0.05 + x * 0.90) * width as f32) as i32;
            let y = (y * height as f32) as i32;
            SetDCPenColor(dc, 0);
            Ellipse(dc, x - 7, y - 7, x + 8, y + 8);
            SetDCPenColor(dc, 0xffffff);
            Ellipse(dc, x - 5, y - 5, x + 6, y + 6);
        }
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
    }
}
