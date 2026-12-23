//! Paint rounded shapes with antialiased edges over any backdrop, including Dawn.
//! Only rasterize the corners and one center pixel. GDI stretches the flat strips.
use super::*;

pub(super) fn paint(dc: HDC, area: Rect, fill: Color, stroke: Color, radius: i32) -> bool {
    let r = radius.min(area.w / 2).min(area.h / 2).min(96);
    if r < 2 {
        return false;
    }
    if fill == stroke && r < 4 {
        return false;
    }
    let size = r * 2 + 1;
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = size;
    info.bmiHeader.biHeight = -size;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut ptr = null_mut();
    // The DIB belongs to this paint only. Restore the previous bitmap before
    // destroying it. The target can also be a client-only PrintWindow DC.
    unsafe {
        let tmp = CreateCompatibleDC(dc);
        if tmp.is_null() {
            return false;
        }
        let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        if dib.is_null() {
            DeleteDC(tmp);
            return false;
        }
        let pixels = std::slice::from_raw_parts_mut(ptr.cast::<u32>(), (size * size) as usize);
        for y in 0..=r {
            for x in 0..=r {
                let dx = (r as f32 - x as f32 - 0.5).max(0.);
                let dy = (r as f32 - y as f32 - 0.5).max(0.);
                let distance = r as f32 - (dx * dx + dy * dy).sqrt();
                let coverage = (distance + 0.5).clamp(0., 1.);
                let inside = ((distance - 0.5).clamp(0., 1.) * 100.) as u32;
                let color = blend(stroke, fill, inside);
                let a = (coverage * 255.).round() as u32;
                let pm = |shift: u32| (((color >> shift & 255) * a + 127) / 255) << shift;
                let pixel = (a << 24) | pm(16) | pm(8) | pm(0);
                for row in [y, size - 1 - y] {
                    for col in [x, size - 1 - x] {
                        pixels[(row * size + col) as usize] = pixel;
                    }
                }
            }
        }
        let old = SelectObject(tmp, dib);
        let bf = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let splits = |len: i32| [(0, r, 0, r), (r, len - 2 * r, r, 1), (len - r, r, r + 1, r)];
        let mut ok = true;
        for (y, h, sy, sh) in splits(area.h) {
            for (x, w, sx, sw) in splits(area.w) {
                if sw == 1 && sh == 1 {
                    // The flat center can cover most of a maximized window.
                    // Avoid scaling an alpha bitmap for that opaque region.
                    box_at(dc, rect(area.x + x, area.y + y, w, h), fill, fill, 0);
                } else if w > 0 && h > 0 {
                    ok &= GdiAlphaBlend(dc, area.x + x, area.y + y, w, h, tmp, sx, sy, sw, sh, bf)
                        != 0;
                }
            }
        }
        SelectObject(tmp, old);
        DeleteObject(dib);
        DeleteDC(tmp);
        ok
    }
}
