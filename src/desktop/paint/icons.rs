//! Original 24-unit stroke icons. Rasterize only when painting a control.
//! Distances are computed in device pixels to keep diagonals smooth at 125%.
use super::*;

#[derive(Clone, Copy)]
pub(crate) enum Icon {
    Open,
    Folder,
    Palette,
    Expand,
    Compact,
    Crop,
    Sliders,
    Save,
    Compare,
    Refresh,
    Copy,
    Check,
    Arrow,
    Alert,
    Info,
    Time,
    Chevron,
    Image,
    Lock,
}

impl Icon {
    fn paths(self) -> &'static [&'static [(u8, u8)]] {
        use Icon::*;
        match self {
            Open => &[
                &[(3, 18), (3, 5), (9, 5), (11, 8), (20, 8), (20, 10)],
                &[(3, 19), (6, 11), (22, 11), (19, 19), (3, 19)],
            ],
            Folder => &[
                &[
                    (2, 18),
                    (2, 5),
                    (9, 5),
                    (11, 8),
                    (21, 8),
                    (21, 19),
                    (2, 19),
                    (2, 18),
                ],
                &[(2, 10), (21, 10)],
            ],
            Palette => &[
                &[
                    (14, 21),
                    (9, 21),
                    (5, 19),
                    (3, 16),
                    (2, 12),
                    (3, 8),
                    (6, 5),
                    (10, 3),
                    (15, 3),
                    (19, 5),
                    (22, 9),
                    (22, 12),
                    (20, 15),
                    (15, 15),
                    (14, 17),
                    (16, 19),
                    (14, 21),
                ],
                &[(7, 12), (7, 13)],
                &[(10, 8), (10, 9)],
                &[(15, 7), (15, 8)],
                &[(18, 10), (18, 11)],
            ],
            Expand => &[
                &[(4, 10), (4, 4), (10, 4)],
                &[(14, 4), (20, 4), (20, 10)],
                &[(20, 14), (20, 20), (14, 20)],
                &[(10, 20), (4, 20), (4, 14)],
            ],
            Compact => &[
                &[(3, 9), (9, 9), (9, 3)],
                &[(15, 3), (15, 9), (21, 9)],
                &[(21, 15), (15, 15), (15, 21)],
                &[(9, 21), (9, 15), (3, 15)],
            ],
            Crop => &[&[(6, 2), (6, 18), (22, 18)], &[(2, 6), (18, 6), (18, 22)]],
            Sliders => &[
                &[(3, 7), (7, 7)],
                &[(11, 7), (21, 7)],
                &[(3, 17), (13, 17)],
                &[(17, 17), (21, 17)],
                &[(7, 5), (11, 5), (11, 9), (7, 9), (7, 5)],
                &[(13, 15), (17, 15), (17, 19), (13, 19), (13, 15)],
            ],
            Save => &[
                &[(12, 3), (12, 15)],
                &[(7, 10), (12, 15), (17, 10)],
                &[(3, 15), (3, 20), (21, 20), (21, 15)],
            ],
            Compare => &[
                &[(9, 5), (3, 5), (3, 19), (9, 19)],
                &[(15, 5), (21, 5), (21, 19), (15, 19)],
                &[(12, 2), (12, 22)],
            ],
            Refresh => &[
                &[(20, 10), (18, 6), (14, 4), (10, 4), (6, 6), (4, 10)],
                &[(15, 10), (20, 10), (20, 5)],
                &[(4, 14), (6, 18), (10, 20), (14, 20), (18, 18), (20, 14)],
                &[(9, 14), (4, 14), (4, 19)],
            ],
            Copy => &[
                &[(8, 8), (21, 8), (21, 21), (8, 21), (8, 8)],
                &[(4, 16), (3, 16), (3, 3), (16, 3), (16, 4)],
            ],
            Check => &[&[(4, 12), (10, 18), (20, 6)]],
            Arrow => &[&[(3, 12), (20, 12)], &[(14, 6), (20, 12), (14, 18)]],
            Alert => &[
                &[(2, 20), (12, 3), (22, 20), (2, 20)],
                &[(12, 10), (12, 13)],
                &[(12, 16), (12, 16)],
            ],
            Info => &[
                &[
                    (12, 3),
                    (17, 4),
                    (20, 8),
                    (21, 12),
                    (20, 16),
                    (17, 20),
                    (12, 21),
                    (7, 20),
                    (4, 16),
                    (3, 12),
                    (4, 8),
                    (7, 4),
                    (12, 3),
                ],
                &[(12, 11), (12, 16)],
                &[(12, 7), (12, 7)],
            ],
            Time => &[
                &[(5, 3), (19, 3)],
                &[(5, 21), (19, 21)],
                &[(7, 3), (7, 8), (17, 16), (17, 21)],
                &[(17, 3), (17, 8), (7, 16), (7, 21)],
            ],
            Chevron => &[&[(5, 9), (12, 16), (19, 9)]],
            Image => &[
                &[(3, 4), (21, 4), (21, 20), (3, 20), (3, 4)],
                &[(3, 17), (9, 11), (14, 16), (17, 13), (21, 17)],
                &[(15, 9), (16, 9)],
            ],
            Lock => &[
                &[(5, 10), (19, 10), (19, 21), (5, 21), (5, 10)],
                &[(8, 10), (8, 6), (10, 3), (14, 3), (16, 6), (16, 10)],
                &[(12, 14), (12, 16)],
            ],
        }
    }
    pub(super) fn paint(self, dc: HDC, r: Rect, ink: Color, bg: Color) {
        let side = r.w.min(r.h);
        if side <= 0 {
            return;
        }
        let scale = side as f32 / 24.;
        let radius = (if matches!(self, Self::Check) {
            1.6
        } else {
            1.06
        } * scale)
            .max(0.65);
        let mut coverage = vec![0u32; (side * side) as usize];
        for path in self.paths() {
            for ab in path.windows(2) {
                let (ax, ay) = (ab[0].0 as f32 * scale, ab[0].1 as f32 * scale);
                let (bx, by) = (ab[1].0 as f32 * scale, ab[1].1 as f32 * scale);
                let (dx, dy) = (bx - ax, by - ay);
                let len = (dx * dx + dy * dy).max(0.01);
                let bounds = |a: f32, b: f32| {
                    ((a.min(b) - radius - 1.) as i32).max(0)
                        ..((a.max(b) + radius + 1.) as i32).min(side)
                };
                for y in bounds(ay, by) {
                    for x in bounds(ax, bx) {
                        let (sx, sy) = (x as f32 + 0.5 - ax, y as f32 + 0.5 - ay);
                        let t = ((sx * dx + sy * dy) / len).clamp(0., 1.);
                        let d = ((sx - t * dx).powi(2) + (sy - t * dy).powi(2)).sqrt();
                        let alpha = ((radius + 0.5 - d).clamp(0., 1.) * 100.) as u32;
                        let pixel = &mut coverage[(y * side + x) as usize];
                        *pixel = alpha.max(*pixel);
                    }
                }
            }
        }
        for pixel in &mut coverage {
            *pixel = blend(bg, ink, *pixel);
        }
        Frame::blit(dc, rect(r.x, r.y, side, side), side, side, &coverage);
    }
}
