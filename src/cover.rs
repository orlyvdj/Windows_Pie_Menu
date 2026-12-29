use super::*;
use windows::Graphics::Imaging::*;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties as Properties;

pub fn cover(props: &Properties) -> windows::core::Result<Option<Pixmap>> {
    let stream = props.Thumbnail()?.OpenReadAsync()?.join()?;
    if stream.Size()? > 16 * 1024 * 1024 {
        return Ok(None);
    }
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    if w == 0 || h == 0 || w as u64 * h as u64 > 50_000_000 {
        return Ok(None);
    }
    let scale = 112. / w.min(h) as f32;
    let (w, h) = (
        (w as f32 * scale).round() as u32,
        (h as f32 * scale).round() as u32,
    );
    if w.max(h) > 2048 {
        return Ok(None);
    }
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(w)?;
    transform.SetScaledHeight(h)?;
    transform.SetBounds(BitmapBounds {
        X: (w - 112) / 2,
        Y: (h - 112) / 2,
        Width: 112,
        Height: 112,
    })?;
    let bytes = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Premultiplied,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    let mut image = Pixmap::new(112, 112).unwrap();
    if bytes.len() != image.data().len() {
        return Ok(None);
    }
    image.data_mut().copy_from_slice(&bytes);
    Ok(Some(image))
}
fn outline(x: f32, y: f32, w: f32, h: f32, r: f32) -> tiny_skia::Path {
    let r = r.min(w / 2.).min(h / 2.);
    let a = x + w;
    let b = y + h;
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(a - r, y);
    p.quad_to(a, y, a, y + r);
    p.line_to(a, b - r);
    p.quad_to(a, b, a - r, b);
    p.line_to(x + r, b);
    p.quad_to(x, b, x, b - r);
    p.line_to(x, y + r);
    p.quad_to(x, y, x + r, y);
    p.close();
    p.finish().unwrap()
}
impl Wheel {
    pub fn rounded(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32, alpha: u8) {
        let mut paint = Paint::default();
        paint.set_color_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, alpha);
        self.p.fill_path(
            &outline(x, y, w, h, r),
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    pub fn now_playing(&mut self, player: &media::Player, card: timeline::Card) {
        let timeline::Card { x, y, w, h } = card;
        let light = ink(self.cfg.surface()) == 0x19171d;
        let bg = self.cfg.surface();
        let fg = ink(bg);
        let secondary = if light { 0x574e5a } else { 0xcac5cf };
        let accent = self.cfg.0[8] as u32;
        let edge = self.cfg.0[14];
        self.rounded(x, y, w, h, self.cfg.card_corner() + 8., bg, 255);
        let mut border = Paint::default();
        border.set_color_rgba8((edge >> 16) as u8, (edge >> 8) as u8, edge as u8, 245);
        self.p.stroke_path(
            &outline(x, y, w, h, 16.),
            &border,
            &tiny_skia::Stroke {
                width: 1.75,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
        let (ax, ay) = (x + 10., y + 10.);
        if let Some(pic) = &player.cover {
            let mut tile = Pixmap::new(56, 56).unwrap();
            tile.draw_pixmap(
                0,
                0,
                pic.as_ref().as_ref(),
                &PixmapPaint {
                    quality: tiny_skia::FilterQuality::Bilinear,
                    ..Default::default()
                },
                Transform::from_scale(56. / pic.width() as f32, 56. / pic.height() as f32),
                None,
            );
            let mut mask = tiny_skia::Mask::new(56, 56).unwrap();
            mask.fill_path(
                &outline(0., 0., 56., 56., 8.),
                FillRule::Winding,
                true,
                Transform::identity(),
            );
            tile.apply_mask(&mask);
            self.p.draw_pixmap(
                ax as i32,
                ay as i32,
                tile.as_ref(),
                &Default::default(),
                Transform::identity(),
                None,
            );
        } else {
            self.rounded(ax, ay, 56., 56., 9., 0x383242, 255);
            self.dot(ax + 28., ay + 28., 21., 0x16141a);
            self.dot(ax + 28., ay + 28., 9., accent);
            self.dot(ax + 28., ay + 28., 3., bg);
        }
        let mid = x + 76. + (w - 86.) / 2.;
        let title = if player.title.is_empty() {
            tr("Sin título", "Untitled")
        } else {
            &player.title
        };
        let artist = if !player.artist.is_empty() {
            &player.artist
        } else if player.playing {
            tr("En reproducción", "Now playing")
        } else {
            tr("En pausa", "Paused")
        };
        let limit = w - 86.;
        let mut width = 0.;
        let mut split = None;
        let mut space = None;
        for (k, ch) in title.char_indices() {
            if ch.is_whitespace() {
                space = Some(k);
            }
            width += self.font.metrics(ch, 14.).advance_width;
            if width > limit {
                split = Some(space.filter(|&s| s >= k / 2).unwrap_or(k));
                break;
            }
        }
        if let Some(at) = split {
            self.label(mid, y + 18., title[..at].trim(), 14., limit, fg);
            self.label(mid, y + 35., title[at..].trim(), 14., limit, fg);
            self.label(mid, y + 55., artist, 12., limit, secondary);
        } else {
            self.label(mid, y + 27., title, 14., limit, fg);
            self.label(mid, y + 49., artist, 12., limit, secondary);
        }
        self.timeline(player, x, y, w, fg, secondary);
    }
}
pub fn sample() -> Pixmap {
    let mut pic = Pixmap::new(112, 112).unwrap();
    for (i, p) in pic.data_mut().chunks_exact_mut(4).enumerate() {
        let x = (i % 112) as f32;
        let y = (i / 112) as f32;
        let mut rgb = [(86. + y) as u8, (57. + y * 0.8) as u8, 147];
        if (x - 71.).hypot(y - 41.) < 21. {
            rgb = [255, 207, 146]
        }
        for j in 0..4 {
            let t = j as f32;
            if y > 52. + t * 13. + 10. * (x * 0.054 - t * 1.6).sin() {
                rgb = [[184, 118, 158], [117, 85, 150], [53, 57, 105], [33, 36, 64]][j]
            }
        }
        p.copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255])
    }
    pic
}
