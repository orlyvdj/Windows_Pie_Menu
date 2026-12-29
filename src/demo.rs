use super::*;

// The sample reuses the real layout and renderer, without reading window contents.
pub struct Demo {
    track: Option<(f32, f32, f32)>,
    wheel: Wheel,
    apps: Vec<App>,
}
impl Demo {
    pub unsafe fn new() -> Self {
        let root = std::env::var("WINDIR").unwrap();
        let sys = |file: &str| icon(&format!("{root}\\System32\\{file}"));
        let mut apps = Vec::new();
        for (name, file) in [
            ("Notas", "notepad.exe"),
            ("Web", "#13"),
            ("Explorer", ""),
            ("Terminal", "cmd.exe"),
            ("Audio", "sndvol.exe"),
            ("Security", "#77"),
            ("Ajustes", "control.exe"),
            ("Media", "#40"),
            ("Drive", "#8"),
            ("Network", "#103"),
            ("Red", "mstsc.exe"),
            ("Fuentes", "charmap.exe"),
        ] {
            let img = if let Some(id) = file.strip_prefix('#') {
                let mut info: SHSTOCKICONINFO = zeroed();
                info.cbSize = size_of::<SHSTOCKICONINFO>() as u32;
                SHGetStockIconInfo(id.parse().unwrap(), SHGSI_ICON, &mut info);
                icon_bitmap(info.hIcon)
            } else if file.is_empty() {
                icon(&format!("{root}\\explorer.exe"))
            } else {
                sys(file)
            };
            apps.push(App {
                deck: Default::default(),
                path: String::new(),
                name: name.into(),
                wins: vec![(null_mut(), name.into())],
                icon: img,
            });
        }
        apps.push(App::desktop());
        Self {
            wheel: Wheel::new(),
            track: None,
            apps,
        }
    }
    pub fn track(&self) -> Option<(f32, f32, f32)> {
        self.track
    }
    pub fn progress(&self) -> Option<f32> {
        self.wheel.scrub
    }
    pub fn drag(&mut self, x: f32, y: f32, start: bool) -> bool {
        if let Some((left, top, w)) = self.track {
            if !start || ((top - y).abs() <= 10. && x >= left - 6. && x <= left + w + 6.) {
                self.wheel.scrub = Some(((x - left) / w).clamp(0., 1.));
                return true;
            }
        }
        false
    }
    pub fn render(
        &mut self,
        dc: HDC,
        width: i32,
        height: i32,
        c: Settings,
        dense: bool,
        guide: usize,
        player: bool,
    ) {
        let count = if dense { 12 } else { 8 };
        let index = count / 4;
        if index == 3 {
            self.apps.swap(2, 3)
        }
        let names = [
            tr("Imágenes", "Pictures"),
            tr("Proyectos", "Projects"),
            tr("Descargas", "Downloads"),
            tr("Diseño", "Design"),
            tr("Trabajo", "Work"),
            tr("Vídeos", "Videos"),
            tr("Música", "Music"),
            tr("Texturas", "Textures"),
            tr("Modelos", "Models"),
        ];
        let n = if dense { 8 } else { 3 };
        self.apps[index].wins = names[..n]
            .iter()
            .map(|s| (null_mut(), s.to_string()))
            .collect();
        let p = &mut self.wheel;
        p.cfg = c;
        p.players.clear();
        if player {
            self.apps.swap(2, 4);
            p.players = vec![None; count];
            p.players[index] = Some(media::Player {
                id: "demo".into(),
                timeline: Some(timeline::Timeline::sample()),
                title: "Luz de invierno".into(),
                artist: "Mar de Abril".into(),
                cover: Some(std::sync::Arc::new(cover::sample())),
                playing: true,
                enabled: [true; 3],
            });
        }
        let desktop = self.apps.len() - 1;
        self.apps.swap(count / 2, desktop);
        p.render(
            &self.apps[..count],
            Pick {
                app: Some(index),
                child: (!player).then_some(n / 2),
            },
        );
        self.apps.swap(count / 2, desktop);
        if player {
            self.apps.swap(2, 4);
        }
        if index == 3 {
            self.apps.swap(2, 3)
        }
        let mut left = 576. - (c.0[9] as f32 + if dense { 88. } else { 64. });
        let mut right = 1152. - left;
        let mut half = 576. - left;
        if player {
            right = 576. + c.0[9] as f32 + if c.0[15] == 1 { 330. } else { 365. };
        }
        for k in 0..if player { 0 } else { n } {
            let (x, y, w, h) = thumb::card(c, 0., n, k);
            right = right.max((x + w + 12) as f32);
            half = half.max((576 - y).max(y + h - 576) as f32 + 12.);
            let (x, y, w, h) = (x as f32 + 5., y as f32 + 5., w as f32 - 10., h as f32 - 24.);
            let mut rect = |a: f32, b: f32, r: f32, s: f32, col: u32| {
                let mut paint = Paint::default();
                paint.set_color_rgba8((col >> 16) as u8, (col >> 8) as u8, col as u8, 255);
                p.p.fill_rect(
                    tiny_skia::Rect::from_xywh(x + a * w, y + b * h, r * w, s * h).unwrap(),
                    &paint,
                    Transform::identity(),
                    None,
                );
            };
            rect(0., 0., 1., 1., 0xf1f3f6);
            rect(0., 0., 1., 0.17, 0xc0c8d2);
            rect(0., 0.17, 0.22, 0.83, 0xdbe0e6);
            for j in 0..4 {
                rect(0.03, 0.27 + j as f32 * 0.16, 0.15, 0.05, 0xa0abb8)
            }
            for j in 0..6 {
                let a = 0.27 + 0.24 * (j % 3) as f32;
                let b = 0.26 + 0.36 * (j / 3) as f32;
                if k % 3 == 1 {
                    rect(a, b, 0.09, 0.06, 0xe4a840);
                    rect(a, b + 0.04, 0.18, 0.16, 0xffcb55)
                } else {
                    rect(
                        a,
                        b,
                        0.18,
                        0.2,
                        [0x658db7, 0x679e8e, 0xe1987f, 0x9693c2][(j + k) % 4],
                    );
                }
                rect(a + 0.025, b + 0.24, 0.13, 0.035, 0x9ca6b1)
            }
        }
        if matches!(guide, 6 | 7) {
            let r = c.0[guide] as f32;
            let mut paint = Paint::default();
            let col = c.0[8];
            paint.set_color_rgba8((col >> 16) as u8, (col >> 8) as u8, col as u8, 230);
            let stroke = tiny_skia::Stroke {
                width: 2.,
                dash: tiny_skia::StrokeDash::new(vec![6., 5.], 0.),
                ..Default::default()
            };
            p.p.stroke_path(
                &PathBuilder::from_circle(576., 576., r).unwrap(),
                &paint,
                &stroke,
                Transform::identity(),
                None,
            );
            left = left.min(564. - r);
            half = half.max(r + 12.);
        }
        let bg = c.theme().plate;
        let mut out = Pixmap::new(width as u32, height as u32).unwrap();
        out.fill(tiny_skia::Color::from_rgba8(
            (bg >> 16) as u8,
            (bg >> 8) as u8,
            bg as u8,
            255,
        ));
        let scale = (width as f32 / 710.)
            .min(width as f32 / (right - left))
            .min(height as f32 / (2. * half));
        let x = width as f32 / 2. - scale * (left + right) * 0.5;
        let y = height as f32 / 2. - scale * 576.;
        self.track = if player {
            let card = timeline::Card::new(c, index, count);
            Some((
                x + scale * (card.x + 14.),
                y + scale * (card.y + 80.),
                scale * (card.w - 28.),
            ))
        } else {
            p.scrub = None;
            None
        };
        let theme = c.theme();
        if c.opacity() < 255 {
            let [_, ar, ag, ab] = theme.accent.to_be_bytes();
            let [_, br, bg, bb] = theme.plate.to_be_bytes();
            for (index, pixel) in out.data_mut().chunks_exact_mut(4).enumerate() {
                let x = (index % width as usize) as f32 / width as f32;
                let y = (index / width as usize) as f32 / height as f32;
                let haze = c.0[23] as f32 / 100.;
                let tile = if ((x * 9.) as usize + (y * 7.) as usize) % 2 == 0 {
                    0.2 * (1. - haze)
                } else {
                    0.
                };
                let glow = (1. - ((x - 0.28).powi(2) + (y - 0.38).powi(2)) * 3.).clamp(0., 1.)
                    * (0.46 + haze * 0.12)
                    + tile;
                for (channel, (base, accent)) in
                    [(br, ar), (bg, ag), (bb, ab)].into_iter().enumerate()
                {
                    pixel[channel] = (base as f32 * (1. - glow) + accent as f32 * glow) as u8;
                }
            }
        }
        if c.opacity() < 255 {
            let [_, red, green, blue] = c.surface().to_be_bytes();
            let opacity = u16::from(c.opacity());
            let rgb = [red, green, blue].map(|channel| (u16::from(channel) * opacity / 255) as u8);
            for pixel in p.p.data_mut().chunks_exact_mut(4) {
                if pixel == [red, green, blue, 255] {
                    pixel.copy_from_slice(&[rgb[0], rgb[1], rgb[2], c.opacity()]);
                }
            }
        }
        out.draw_pixmap(
            0,
            0,
            p.p.as_ref(),
            &PixmapPaint {
                quality: tiny_skia::FilterQuality::Bilinear,
                ..Default::default()
            },
            Transform::from_row(scale, 0., 0., scale, x, y),
            None,
        );
        for px in out.data_mut().chunks_exact_mut(4) {
            px.swap(0, 2)
        }
        unsafe {
            let mut b: BITMAPINFO = zeroed();
            b.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            b.bmiHeader.biWidth = width;
            b.bmiHeader.biHeight = -height;
            b.bmiHeader.biPlanes = 1;
            b.bmiHeader.biBitCount = 32;
            SetDIBitsToDevice(
                dc,
                0,
                0,
                width as u32,
                height as u32,
                0,
                0,
                0,
                height as u32,
                out.data().as_ptr().cast(),
                &b,
                DIB_RGB_COLORS,
            );
        }
    }
}
