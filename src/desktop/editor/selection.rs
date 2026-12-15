//! Selection math uses upright pixel boundaries. Round only when crossing the
//! display boundary; retaining the initial coordinates prevents drift on drag.
use crate::view::{Rect, rect};
use imagein::Region;

pub(super) fn full((w, h): (u32, u32)) -> Region {
    Region {
        x: 0,
        y: 0,
        width: w,
        height: h,
    }
}

pub(super) fn fit(area: Rect, (w, h): (u32, u32)) -> Rect {
    let scale = (area.w as f64 / w as f64)
        .min(area.h as f64 / h as f64)
        .min(1.);
    let width = ((w as f64 * scale).round() as i32).max(1);
    let height = ((h as f64 * scale).round() as i32).max(1);
    rect(
        area.x + (area.w - width) / 2,
        area.y + (area.h - height) / 2,
        width,
        height,
    )
}

pub(super) fn project(image: Rect, (w, h): (u32, u32), r: Region) -> Rect {
    let x = |v: u32| image.x + (v as f64 * image.w as f64 / w as f64).round() as i32;
    let y = |v: u32| image.y + (v as f64 * image.h as f64 / h as f64).round() as i32;
    let left = x(r.x).min(image.right() - 1);
    let top = y(r.y).min(image.bottom() - 1);
    rect(
        left,
        top,
        (x(r.x + r.width) - left).max(1),
        (y(r.y + r.height) - top).max(1),
    )
}

// This only runs on an explicit "Match ratio" click. Trim within the
// selected region using the largest exact integer multiple of the ratio.
pub(super) fn matched(r: Region, (w, h): (u32, u32)) -> Option<Region> {
    if w == 0 || h == 0 {
        return None;
    }
    let (mut a, mut b) = (w, h);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let (unit_w, unit_h) = (w / a, h / a);
    let n = (r.width / unit_w).min(r.height / unit_h);
    if n == 0 {
        return None;
    }
    let (width, height) = (n * unit_w, n * unit_h);
    Some(Region {
        x: r.x + (r.width - width) / 2,
        y: r.y + (r.height - height) / 2,
        width,
        height,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Edge {
    Start,
    End,
    Both,
    Fixed,
    Draw,
}

fn edge(v: i32, a: i32, b: i32, slop: i32) -> Edge {
    let d1 = (v - a).abs();
    let d2 = (v - b).abs();
    if d1.min(d2) > slop {
        Edge::Fixed
    } else if d1 <= d2 {
        Edge::Start
    } else {
        Edge::End
    }
}

#[derive(Clone, Copy)]
pub(super) struct Drag {
    start: (i32, i32),
    image: Rect,
    source: (u32, u32),
    region: Region,
    action: (Edge, Edge),
}

impl Drag {
    pub(super) fn start(
        image: Rect,
        source: (u32, u32),
        region: Region,
        point: (i32, i32),
        slop: i32,
    ) -> Option<Self> {
        let (x, y) = point;
        let r = project(image, source, region);
        let action = if r.inset(-slop).contains(x, y) {
            let edges = (
                edge(x, r.x, r.right(), slop),
                edge(y, r.y, r.bottom(), slop),
            );
            if edges == (Edge::Fixed, Edge::Fixed) {
                (Edge::Both, Edge::Both)
            } else {
                edges
            }
        } else if image.contains(x, y) {
            (Edge::Draw, Edge::Draw)
        } else {
            return None;
        };
        Some(Self {
            start: point,
            image,
            source,
            region,
            action,
        })
    }

    pub(super) fn moved(self, (x, y): (i32, i32)) -> Region {
        let r = self.region;
        let motion = |(from, to): (i32, i32),
                      (origin, length): (i32, i32),
                      limit: u32,
                      (start, width): (u32, u32),
                      kind: Edge| {
            let pixels = |delta: i32| (delta as f64 * limit as f64 / length as f64).round() as i32;
            let d = pixels(to - from);
            let (a, b, n) = (start as i32, (start + width) as i32, limit as i32);
            let (l, r) = match kind {
                Edge::Start => ((a + d).clamp(0, b - 1), b),
                Edge::End => (a, (b + d).clamp(a + 1, n)),
                Edge::Both => {
                    let dx = d.clamp(-a, n - b);
                    (a + dx, b + dx)
                }
                Edge::Fixed => (a, b),
                Edge::Draw => {
                    let a = pixels(from - origin).clamp(0, n - 1);
                    let b = pixels(to - origin).clamp(0, n);
                    (a.min(b), a.max(b).max(a.min(b) + 1).min(n))
                }
            };
            (l as u32, (r - l) as u32)
        };
        let (left, width) = motion(
            (self.start.0, x),
            (self.image.x, self.image.w),
            self.source.0,
            (r.x, r.width),
            self.action.0,
        );
        let (top, height) = motion(
            (self.start.1, y),
            (self.image.y, self.image.h),
            self.source.1,
            (r.y, r.height),
            self.action.1,
        );
        Region {
            x: left,
            y: top,
            width,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_and_match_are_upright_and_centered() {
        let src = (1024, 656);
        assert_eq!(fit(rect(0, 0, 512, 512), src), rect(0, 92, 512, 328));
        let crop = matched(full(src), (600, 800)).unwrap();
        assert_eq!(
            crop,
            Region {
                x: 266,
                y: 0,
                width: 492,
                height: 656
            }
        );
        assert_eq!(
            project(rect(0, 92, 512, 328), src, crop),
            rect(133, 92, 246, 328)
        );
        assert_eq!(matched(crop, (0, 12)), None);
        assert_eq!(matched(crop, (8191, 8192)), None);
    }

    #[test]
    fn handles_clamp_without_accumulating_rounding_errors() {
        let src = (1201, 801);
        let image = rect(10, 40, 600, 400);
        let drag = Drag::start(image, src, full(src), (10, 40), 8).unwrap();
        assert_eq!(drag.moved((10, 40)), full(src));
        let r = drag.moved((630, 510));
        assert_eq!(
            r,
            Region {
                x: 1200,
                y: 800,
                width: 1,
                height: 1
            }
        );
        assert_eq!(project(image, src, r), rect(609, 439, 1, 1));
        assert_eq!(drag.moved((310, 240)).x, 601);
        assert_eq!(drag.moved((10, 40)), full(src));
    }

    #[test]
    fn pan_and_reverse_draw_preserve_bounds() {
        let src = (512, 512);
        let image = rect(0, 0, 256, 256);
        let crop = Region {
            x: 20,
            y: 20,
            width: 100,
            height: 80,
        };
        let pan = Drag::start(image, src, crop, (35, 30), 7).unwrap();
        assert_eq!(
            pan.moved((800, -3)),
            Region {
                x: 412,
                y: 0,
                ..crop
            }
        );
        let draw = Drag::start(image, src, crop, (100, 120), 7).unwrap();
        assert_eq!(
            draw.moved((30, 40)),
            Region {
                x: 60,
                y: 80,
                width: 140,
                height: 160
            }
        );
        let side = Drag::start(image, src, crop, (60, 30), 7).unwrap();
        assert_eq!(side.moved((256, 0)), Region { width: 492, ..crop });
        assert!(Drag::start(image, src, crop, (-8, -7), 7).is_none());
    }
}
