use super::*;
use windows::Win32::Foundation::RECT as Bounds;
use windows_sys::Win32::Storage::Xps::PrintWindow;

// Render only the tab band into a short-lived DIB. Do not query URLs or browser profiles.
pub struct Strip {
    dib: Dib,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    unit: i32,
}
impl Strip {
    pub unsafe fn read(h: HWND, strip: Bounds) -> Option<Self> {
        if IsIconic(h) != 0 || IsHungAppWindow(h) != 0 {
            return None;
        }
        let mut rect = zeroed();
        GetWindowRect(h, &mut rect);
        let scale = GetDpiForWindow(h) as f32 / 96.;
        let (w, b) = (rect.right - rect.left, strip.bottom - rect.top);
        if !(80..=16384).contains(&w) || b < 12 || b > (145. * scale) as i32 {
            return None;
        }
        let dib = Dib::rect(w, b);
        std::ptr::write_bytes(dib.data, 0, (w * b * 4) as usize);
        if PrintWindow(h, dib.dc, 2) == 0 {
            return None;
        }
        GdiFlush();
        Some(Self {
            dib,
            left: rect.left,
            top: rect.top,
            width: w,
            height: b,
            unit: (scale * 16.).round() as i32,
        })
    }
    pub fn image(&self, r: Bounds) -> Option<std::sync::Arc<Pixmap>> {
        let n = self.unit;
        let y = (r.bottom + r.top) / 2 - self.top;
        let x = r.left - self.left;
        let w = r.right - r.left;
        if n < 12
            || w < n
            || x < 0
            || x + w > self.width + 2
            || y < n / 2
            || y + n / 2 >= self.height
        {
            return None;
        }
        let data = unsafe {
            std::slice::from_raw_parts(self.dib.data, (self.width * self.height * 4) as usize)
        };
        let pixel = |u: i32, v: i32| {
            let a = ((v * self.width + u) * 4) as usize;
            [data[a + 2], data[a + 1], data[a]]
        };
        let diff = |a: [u8; 3], b: [u8; 3]| (0..3).map(|k| a[k].abs_diff(b[k])).max().unwrap();
        let start = x + if w < 3 * n { (w - n) / 2 } else { n / 2 };
        let end = (start + if w < 3 * n { n } else { n * 2 }).min(self.width - 1);
        let bg = pixel((x + w / 2).min(self.width - 1), (y - n / 2 - 2).max(0));
        let mut cols = vec![];
        for u in start..end {
            let count = (y - n / 2..y + n / 2)
                .filter(|v| diff(pixel(u, *v), bg) > 32)
                .count();
            if count > 1 {
                cols.push(u)
            }
        }
        if cols.len() < (n / 3) as usize {
            return None;
        }
        let mut first = *cols.first()?;
        if let Some(&next) = cols.iter().find(|&&u| u - first > n / 3) {
            if cols.iter().take_while(|&&u| u < next).count() <= 3 && next - first > n / 3 {
                first = next;
            }
        }
        let last = *cols.iter().take_while(|&&u| u < first + n + 1).last()?;
        let left = ((first + last + 1 - n) / 2).clamp(0, self.width - n);
        let mut out = Pixmap::new(n as u32, n as u32)?;
        for (j, c) in out.data_mut().chunks_exact_mut(4).enumerate() {
            let color = pixel(left + j as i32 % n, y - n / 2 + j as i32 / n);
            if diff(color, bg) > 20 {
                c.copy_from_slice(&[color[0], color[1], color[2], 255]);
            }
        }
        Some(std::sync::Arc::new(out))
    }
}
