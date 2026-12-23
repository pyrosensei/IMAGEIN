use super::*;
use crate::paint::Icon;
use crate::view::{Face, LEFT, Picture, RIGHT, Scene, WRAP, rect, segment};

impl Scene {
    pub(crate) fn editor_page(&mut self, app: &App, width: i32, height: i32) {
        let p = app.palette();
        let src = app.editor.source;
        let split = width >= 804;
        let pad = if width < 440 { 10 } else { 18 };
        let page_w = (width - 2 * pad).min(if split { 1370 } else { 640 });
        let start = (width - page_w) / 2;
        let controls = if split {
            ((page_w * 43) / 100).clamp(380, 460)
        } else {
            page_w
        };
        let side = start + page_w - controls;
        let x = side + 16;
        let gap = if split { 18 } else { 0 };
        let preview_w = if split { side - start - gap } else { page_w };
        let preview_h = if split {
            (height - 144).max(310)
        } else {
            (height - 410).clamp(134, 304)
        };
        let controls = controls - 32;
        self.panel(rect(0, 0, width, 56), p.paper, p.paper, 0);
        self.panel(rect(0, 55, width, 1), p.edge, p.edge, 0);
        self.draws.push(Draw::Symbol(
            rect(start, 16, 24, 24),
            Icon::Crop,
            p.brand,
            p.paper,
        ));
        let panel = rect(start, 70, preview_w, preview_h);
        self.text(
            rect(start + 36, 10, page_w - 154, 36),
            "Crop & exact size",
            p.ink,
            21,
            true,
            LEFT,
        );
        self.button(
            RESET,
            rect(start + page_w - 96, 11, 96, 34),
            "Reset",
            Face::Regular,
        )
        .name = "Reset crop and canvas".into();
        self.panel(panel, p.mat, p.edge, 12);
        let image = selection::fit(panel.inset(12), src);
        self.draws.push(Draw::Image(image, Picture::Thumbnail));
        if let Ok(crop) = app.read_crop() {
            self.draws.push(Draw::Selection(
                image,
                selection::project(image, src, crop),
                p.brand,
            ));
        }
        let below = panel.bottom() + 6;
        self.text(
            rect(start, below, preview_w, 42),
            "Drag an edge to crop. Drag inside to move, or outside to draw.",
            p.mute,
            13,
            false,
            WRAP,
        );
        let top = if split { 70 } else { below + 43 };
        let mut y = top + 16;
        let before = self.draws.len();
        let column = |col: i32, num: i32, top: i32| {
            let a = (controls + 8) * col / num;
            let b = (controls + 8) * (col + 1) / num - 8;
            rect(x + a, top, b - a, 35)
        };
        self.text(
            rect(x, y, controls / 2, 22),
            "Crop in pixels",
            p.ink,
            15,
            true,
            LEFT,
        );
        self.text(
            rect(x + controls / 2, y, controls - controls / 2, 22),
            format!("{} × {} source", src.0, src.1),
            p.mute,
            13,
            false,
            RIGHT,
        );
        y += 26;
        for (i, (id, label, name)) in [
            (X, "X", "Left offset"),
            (Y, "Y", "Top offset"),
            (W, "Width", "Crop width"),
            (H, "Height", "Crop height"),
        ]
        .into_iter()
        .enumerate()
        {
            let field = column(i as i32, 4, y + 21);
            self.text(
                rect(field.x, y, field.w, 19),
                label,
                p.mute,
                13,
                false,
                LEFT,
            );
            self.input(id, field, &format!("{name} in pixels"), 15, app);
        }
        y += 62;
        self.text(
            rect(x, y, controls, 20),
            "↑ ↓ adjust by 1 px. Hold Shift for 10 px.",
            p.mute,
            13,
            false,
            LEFT,
        );
        y += 31;
        self.button(
            EXACT,
            rect(x, y, controls, 36),
            "Exact output dimensions",
            Face::Toggle(app.editor.exact),
        );
        y += 47;
        if app.editor.exact {
            for (i, id, label) in [(0, OUT_W, "Width · px"), (1, OUT_H, "Height · px")] {
                let field = column(i, 3, y + 21);
                self.text(
                    rect(field.x, y, field.w, 19),
                    label,
                    p.mute,
                    13,
                    false,
                    LEFT,
                );
                self.input(
                    id,
                    field,
                    if id == OUT_W {
                        "Exact output width"
                    } else {
                        "Exact output height"
                    },
                    15,
                    app,
                );
            }
            let ratio = self.button(MATCH, column(2, 3, y + 21), "Match ratio", Face::Regular);
            ratio.name = "Trim crop to canvas ratio, keeping the center".into();
            ratio.enabled = app
                .read_crop()
                .ok()
                .zip(app.canvas().ok())
                .is_some_and(|(crop, size)| matched(crop, size).is_some_and(|next| next != crop));
            y += 62;
            self.text(
                rect(x, y, controls, 20),
                "Match ratio trims this crop around its center.",
                p.mute,
                13,
                false,
                LEFT,
            );
            y += 31;
            self.text(rect(x, y, controls, 20), "Padding", p.ink, 14, true, LEFT);
            y += 25;
            let track = rect(x, y, controls, 36);
            self.panel(track, p.track(), p.track(), 10);
            for (i, (id, label)) in [
                (NONE, "None"),
                (WHITE, "White"),
                (CLEAR, "Clear"),
                (RGB, "RGB"),
            ]
            .into_iter()
            .enumerate()
            {
                self.button(
                    id,
                    segment(track, i, 4),
                    label,
                    Face::Segment(app.editor.padding == id),
                );
                if let Some(n) = self.nodes.last_mut() {
                    let label = if id == CLEAR { "Transparent" } else { label };
                    n.name = format!(
                        "{label} padding{}",
                        if app.editor.padding == id {
                            ", selected"
                        } else {
                            ""
                        }
                    );
                }
            }
            y += 44;
            if app.editor.padding == RGB {
                self.text(rect(x, y, 106, 35), "Hex RGB", p.mute, 14, false, LEFT);
                self.input(
                    HEX,
                    rect(x + 112, y, controls - 156, 35),
                    "Padding hex RGB, six digits",
                    15,
                    app,
                );
                if let Ok([r, g, b]) = rgb(&app.fields[&HEX]) {
                    let color = u32::from_be_bytes([0, r, g, b]);
                    self.panel(rect(x + controls - 35, y, 35, 35), color, p.edge, 7);
                }
                y += 44;
            }
        }
        let draft = app.draft();
        let (msg, color) = match &draft {
            Err(e) => (e.clone(), p.bad),
            Ok(g) => {
                let (keep, width, height) = app.conflicts(*g);
                if keep || width || height {
                    let mut conflicts = vec![];
                    if keep {
                        conflicts.push("Keep dimensions");
                    }
                    if width {
                        conflicts.push("Max width");
                    }
                    if height {
                        conflicts.push("Max height");
                    }
                    (
                        format!(
                            "Apply clears conflicting settings: {}.",
                            conflicts.join(", ")
                        ),
                        p.warn,
                    )
                } else if let Some(ex) = g.exact {
                    let (w, h) =
                        content(g.crop.unwrap_or_else(|| full(src)), (ex.width, ex.height))
                            .unwrap();
                    if (w, h) == (ex.width, ex.height) {
                        (format!("Exact {w} × {h} px. No padding needed."), p.mute)
                    } else {
                        let kind = match ex.padding {
                            Some(Padding::Transparent) => "transparent",
                            Some(Padding::Solid([255, 255, 255])) => "white",
                            _ => "RGB",
                        };
                        (
                            format!("{w} × {h} px centered with {kind} padding."),
                            p.mute,
                        )
                    }
                } else {
                    (
                        "Without exact size, the final dimensions can be smaller.".to_owned(),
                        p.mute,
                    )
                }
            }
        };
        self.text(rect(x, y, controls, 46), msg, color, 14, false, WRAP);
        y += 49;
        let foot = if split { y.max(height - 72) } else { y };
        self.draws.insert(
            before,
            Draw::Box(
                rect(side, top, controls + 32, foot + 55 - top),
                p.paper,
                p.edge,
                16,
            ),
        );
        self.button(
            CANCEL,
            rect(x, foot, controls / 3, 39),
            "Cancel",
            Face::Regular,
        );
        self.button(
            APPLY,
            rect(x + controls / 3 + 9, foot, controls - controls / 3 - 9, 39),
            "Apply to preview",
            Face::Primary,
        )
        .enabled = draft.is_ok();
        self.total = (foot + 71).max(below + 47);
    }
}
