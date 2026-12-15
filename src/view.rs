use super::*;
type C = Color32;
const fn c(hex: u32) -> C {
    C::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn font(size: f32) -> FontId {
    if size < 0. {
        FontId::new(-size, FontFamily::Name("bold".into()))
    } else {
        FontId::proportional(size)
    }
}
fn label(p: &Painter, at: Pos2, align: Align2, text: &str, size: f32, color: C) {
    p.text(at, align, text, font(size), color);
}
fn left(p: &Painter, x: f32, y: f32, text: &str, size: f32, color: C) {
    label(p, pos2(x, y), Align2::LEFT_CENTER, text, size, color)
}
fn mid(p: &Painter, x: f32, y: f32, text: &str, size: f32, color: C) {
    label(p, pos2(x, y), Align2::CENTER_CENTER, text, size, color)
}
fn block(p: &Painter, x: f32, y: f32, w: f32, text: &str, color: C) {
    let galley = p.layout(text.into(), font(14.), color, w);
    p.galley(pos2(x, y), galley, color)
}
fn frame(p: &Painter, r: Rect, radius: u8, color: C) {
    p.rect_stroke(r, radius, (1., color), StrokeKind::Inside);
}
fn tick(p: &Painter, pt: Pos2, stroke: C) {
    p.line_segment([pt + vec2(-6., 0.), pt + vec2(-2., 4.)], (2.4, stroke));
    p.line_segment([pt + vec2(-2., 4.), pt + vec2(6., -5.)], (2.4, stroke));
}
fn grouped(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',')
        }
        out.push(ch)
    }
    out
}
fn dims(img: &image::RgbImage) -> String {
    format!("{} × {} px", img.width(), img.height())
}
const ACCENTS: [u32; 4] = [0x5041da, 0x006e62, 0xb53852, 0x145dbb];
struct Ink {
    bg: C,
    card: C,
    stage: C,
    text: C,
    sub: C,
    line: C,
    accent: C,
    link: C,
    tint: C,
    good: C,
    warn: C,
}
impl Ink {
    fn new(theme: usize, a: usize) -> Self {
        let accent = c(ACCENTS[a]);
        let dark = theme == 1;
        let link = if dark {
            c([0xbdb2ff, 0x6adfc9, 0xff9ab1, 0x94c8ff][a])
        } else {
            accent
        };
        let card = if dark { c(0x24252c) } else { C::WHITE };
        let tint = card.lerp_to_gamma(link, if dark { 0.16 } else { 0.09 });
        if dark {
            Self {
                bg: c(0x17181d),
                card,
                stage: c(0x101115),
                text: c(0xf6f6fa),
                sub: c(0xb0b3c2),
                line: c(0x42444e),
                accent,
                link,
                tint,
                good: c(0x62dfbb),
                warn: c(0xffb99a),
            }
        } else {
            Self {
                bg: c(0xf4f5f9),
                card,
                stage: c(0xe9eaee),
                text: c(0x191a28),
                sub: c(0x5b6070),
                line: c(0xdadce5),
                accent,
                link,
                tint,
                good: c(0x007359),
                warn: c(0xa43920),
            }
        }
    }
    fn button(&self, ui: &mut Ui, r: Rect, text: &str, style: u8) -> bool {
        let response = ui.interact(
            r,
            Id::new(("button", text)),
            if style == 3 {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        let p = ui.painter();
        let (mut bg, fg) = match style {
            1 => (self.accent, C::WHITE),
            2 => (self.tint, self.link),
            3 => (self.stage, self.sub),
            _ => (self.card, self.text),
        };
        if response.hovered() && style != 3 {
            bg = bg.lerp_to_gamma(
                fg,
                if response.is_pointer_button_down_on() {
                    0.16
                } else {
                    0.07
                },
            );
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        p.rect_filled(r, 8, bg);
        if style == 0 || style == 2 {
            frame(p, r, 8, if style == 2 { self.link } else { self.line })
        }
        if response.has_focus() {
            p.rect_stroke(r.expand(3.), 10, (2., self.link), StrokeKind::Outside);
        }
        mid(
            p,
            r.center().x,
            r.center().y - 1.,
            text,
            if r.height() > 40. { -16. } else { -14. },
            fg,
        );
        style != 3 && response.clicked()
    }
}
impl Fits {
    pub fn draw(&mut self, ctx: &Context) {
        let k = Ink::new(self.theme, self.accent);
        let mut visuals = if self.theme == 1 {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.selection.bg_fill = k.accent;
        visuals.selection.stroke = Stroke::new(1_f32, k.link);
        ctx.set_visuals(visuals);
        ctx.style_mut(|s| s.animation_time = 0.);
        CentralPanel::default()
            .frame(Frame::NONE.fill(k.bg))
            .show(ctx, |ui| {
                let p = ui.painter().clone();
                let screen = ui.max_rect();
                let (w, h) = (screen.width(), screen.height());
                if self.theme == 2 {
                    let mut mesh = Mesh::default();
                    for (pt, tone) in [
                        (screen.left_top(), 0xe3ddff),
                        (screen.right_top(), 0xffdfcf),
                        (screen.right_bottom(), 0xffecdb),
                        (screen.left_bottom(), 0xc0e6ec),
                    ] {
                        mesh.colored_vertex(pt, c(tone))
                    }
                    mesh.add_triangle(0, 1, 2);
                    mesh.add_triangle(0, 2, 3);
                    p.add(mesh);
                }
                p.rect_filled(rect(23., 19., 32., 32.), 9, k.accent);
                tick(&p, pos2(39., 35.), C::WHITE);
                left(&p, 65., 33., "Fits", -26., k.text);
                if k.button(
                    ui,
                    rect(124., 18., 124., 34.),
                    "+  Open image",
                    if self.saving { 3 } else { 0 },
                ) {
                    self.choose(ctx)
                }
                if k.button(
                    ui,
                    rect(w - 151., 18., 129., 34.),
                    "Appearance",
                    if self.appearance { 2 } else { 0 },
                ) {
                    self.appearance = !self.appearance
                }
                let side = 310.;
                let body = rect(20., 70., w - 56. - side, h - 90.);
                let settings = rect(w - side - 20., 70., side, h - 90.);
                for r in [body, settings] {
                    p.rect_filled(r, 16, k.card);
                    frame(&p, r, 16, k.line);
                }
                self.sidebar(ui, &k, settings);
                self.canvas(ui, &k, body);
                if self.appearance {
                    let modal = Modal::new(Id::new("appearance"))
                        .frame(Frame::new().fill(k.card).corner_radius(16).inner_margin(22))
                        .show(ctx, |ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(342., 236.), Sense::hover());
                            let (x, y) = (r.left(), r.top());
                            left(ui.painter(), x, y + 12., "Appearance", -21., k.text);
                            for (i, name) in ["Light", "Dark", "Dawn"].iter().enumerate() {
                                let a = rect(x + 117. * i as f32, y + 46., 108., 40.);
                                if k.button(ui, a, name, if self.theme == i { 2 } else { 0 }) {
                                    self.theme = i;
                                }
                            }
                            left(ui.painter(), x, y + 111., "Accent", -14., k.sub);
                            for (i, name) in ["Iris", "Pine", "Rose", "Lake"].iter().enumerate() {
                                let a = rect(x + 87. * i as f32, y + 130., 81., 36.);
                                if Ink::new(self.theme, i).button(
                                    ui,
                                    a,
                                    name,
                                    if self.accent == i { 1 } else { 2 },
                                ) {
                                    self.accent = i;
                                }
                            }
                            left(ui.painter(), x, y + 213., "For this session", 14., k.sub);
                            k.button(ui, rect(x + 240., y + 194., 102., 40.), "Done", 1)
                        });
                    if modal.should_close() || modal.inner {
                        self.appearance = false
                    }
                }
                if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                    p.rect_stroke(screen.shrink(5.), 12, (4., k.link), StrokeKind::Inside);
                }
            });
    }
    fn sidebar(&mut self, ui: &mut Ui, k: &Ink, r: Rect) {
        let p = ui.painter().clone();
        let ctx = ui.ctx().clone();
        let (x, y, w, b) = (
            r.left() + 22.,
            r.top() + 22.,
            r.width() - 44.,
            r.bottom() - 22.,
        );
        left(&p, x, y + 10., "Upload limit", -20., k.text);
        let field = rect(x, y + 37., w, 56.);
        p.rect_filled(field, 9, k.bg);
        let edit = ui
            .add_enabled_ui(!self.saving, |ui| {
                ui.put(
                    field.shrink2(vec2(12., 6.)).with_max_x(field.right() - 60.),
                    TextEdit::singleline(&mut self.limit)
                        .id(Id::new("limit"))
                        .font(font(-27.))
                        .vertical_align(Align::Center)
                        .text_color(k.text)
                        .frame(false)
                        .char_limit(10),
                )
            })
            .inner;
        let valid = limit(&self.limit);
        p.rect_stroke(
            field,
            9,
            (
                if edit.has_focus() { 2. } else { 1. },
                if valid.is_none() {
                    k.warn
                } else if edit.has_focus() {
                    k.link
                } else {
                    k.line
                },
            ),
            StrokeKind::Inside,
        );
        left(&p, x + w - 41., field.center().y, "KB", -16., k.sub);
        if edit.changed() {
            self.queue(&ctx, 140)
        }
        for (i, n) in ["50", "100", "200", "500"].iter().enumerate() {
            let selected = self.limit == *n;
            if k.button(
                ui,
                rect(x + i as f32 * 68., y + 104., 62., 33.),
                n,
                if self.saving {
                    3
                } else if selected {
                    2
                } else {
                    0
                },
            ) && !selected
            {
                self.limit = n.to_string();
                self.queue(&ctx, 0)
            }
        }
        if let Some(max) = valid {
            left(
                &p,
                x,
                y + 159.,
                &format!("Strictly under {} bytes", grouped(max)),
                14.,
                k.sub,
            );
        } else {
            left(&p, x, y + 159., "Enter 1 to 99,999 whole KB.", 14., k.warn)
        }
        let compact = r.height() < 470.;
        p.hline(
            x..=x + w,
            y + if compact { 176. } else { 184. },
            (1., k.line),
        );
        let t = y + if compact { 195. } else { 209. };
        let save = rect(x, b - 46., w, 46.);
        if let (Some(proof), Some(photo)) = (&self.proof, &self.photo) {
            let title = if self.saved.is_some() {
                "Saved and verified"
            } else {
                "Under the limit"
            };
            p.circle_filled(pos2(x + 10., t), 10., k.good);
            tick(&p, pos2(x + 10., t), k.card);
            left(&p, x + 29., t, title, -16., k.good);
            let n = grouped(proof.bytes.len());
            left(&p, x, t + 39., &format!("{n} bytes"), -27., k.text);
            left(
                &p,
                x,
                t + 70.,
                &format!("JPEG   ·   {}", dims(&proof.pixels)),
                15.,
                k.sub,
            );
            let smaller = proof.pixels.dimensions() != photo.pixels.dimensions();
            let status = if smaller {
                "Resized proportionally. No crop."
            } else if self.white {
                "White background. No crop."
            } else if photo.size < valid.unwrap_or_default() {
                "Original also meets the size limit."
            } else {
                "Original dimensions. No crop."
            };
            left(&p, x, t + 96., status, 14., k.sub);
            if let Some(e) = &self.error {
                block(&p, x, t + if compact { 106. } else { 115. }, w, e, k.warn)
            } else if let Some(path) = &self.saved {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                left(
                    &p.with_clip_rect(rect(x, t + 110., w, 32.)),
                    x,
                    t + 126.,
                    &name,
                    -14.,
                    k.link,
                );
            } else {
                let tip = if proof.bytes.len() > photo.size {
                    "JPEG is larger than the original."
                } else {
                    "Check text, minimum size and pixels."
                };
                left(
                    &p,
                    x,
                    t + if compact { 117. } else { 126. },
                    tip,
                    14.,
                    k.sub,
                );
            }
            if let Some(path) = &self.saved {
                if k.button(
                    ui,
                    save,
                    if self.copied {
                        "Path copied"
                    } else {
                        "Copy file path"
                    },
                    1,
                ) {
                    ctx.copy_text(path.to_string_lossy().into_owned());
                    self.copied = true
                }
            } else if k.button(
                ui,
                save,
                if self.saving {
                    "Verifying…"
                } else {
                    "Save a copy…"
                },
                if self.saving { 3 } else { 1 },
            ) {
                self.save(&ctx)
            }
        } else {
            left(&p, x, t, "JPEG copy", -18., k.text);
            let tip = if let Some(e) = &self.error {
                e.as_str()
            } else if self.needs_white() {
                "This image has transparency. JPEG needs a solid background. Use white for this copy?"
            } else if self.inbox.is_some() || self.due.is_some() {
                "Preparing the preview…"
            } else if valid.is_none() {
                "Set a valid limit to continue."
            } else {
                "Open a picture to check its size. Fits keeps the original untouched."
            };
            block(
                &p,
                x,
                t + 23.,
                w,
                tip,
                if self.error.is_some() { k.warn } else { k.sub },
            );
            if self.needs_white() {
                if k.button(ui, save, "Use white background", 1) {
                    self.white = true;
                    self.queue(&ctx, 0)
                }
            } else {
                k.button(ui, save, "Save a copy…", 3);
            }
        }
    }

    fn canvas(&mut self, ui: &mut Ui, k: &Ink, r: Rect) {
        let p = ui.painter().clone();
        let ctx = ui.ctx().clone();
        let (x, y, w, h) = (r.left(), r.top(), r.width(), r.height());
        let cc = r.center();
        let Some(photo) = &self.photo else {
            for j in 0..((h - 40.) / 18.) as i32 {
                for i in 0..((w - 40.) / 18.) as i32 {
                    let pt = pos2(x + 26. + 18. * i as f32, y + 26. + 18. * j as f32);
                    let d = (pt - cc).length();
                    if d > 155. {
                        p.circle_filled(pt, 0.95, k.line);
                    }
                }
            }
            let (a, b) = (cc.x, cc.y);
            picture(&p, pos2(a, b - 89.), k);
            let busy = self.inbox.is_some();
            mid(
                &p,
                a,
                b + 3.,
                if busy {
                    "Opening image…"
                } else {
                    "Drop a picture here"
                },
                -27.,
                k.text,
            );
            mid(
                &p,
                a,
                b + 37.,
                "JPEG or PNG   ·   Processed on this device",
                15.,
                k.sub,
            );
            if k.button(ui, rect(a - 85., b + 69., 170., 44.), "Choose image", 1) {
                self.choose(&ctx)
            }
            mid(&p, a, b + 141., "or press Ctrl + O", 14., k.sub);
            return;
        };
        let name = self
            .path
            .as_ref()
            .unwrap()
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let info = format!(
            "{}   ·   {} bytes",
            dims(&photo.pixels),
            grouped(photo.size)
        );
        left(
            &p.with_clip_rect(rect(x + 18., y, w - 36., 32.)),
            x + 18.,
            y + 20.,
            &name,
            -16.,
            k.text,
        );
        left(&p, x + 18., y + 43., &info, 14., k.sub);
        let stage = rect(x + 12., y + 65., w - 24., h - 135.);
        p.rect_filled(stage, 10, k.stage);
        let bottom = r.bottom() - 53.;
        if k.button(
            ui,
            rect(x + 14., bottom, 104., 36.),
            "Compare",
            if self.proof.is_none() {
                3
            } else if self.compare {
                2
            } else {
                0
            },
        ) {
            self.compare = !self.compare
        }
        if k.button(
            ui,
            rect(r.right() - 155., bottom, 60., 36.),
            "Fit",
            if self.actual { 0 } else { 2 },
        ) {
            self.actual = false;
            self.center = Vec2::splat(0.5)
        }
        if k.button(
            ui,
            rect(r.right() - 89., bottom, 75., 36.),
            "100%",
            if self.actual { 2 } else { 0 },
        ) {
            self.actual = true
        }
        if w > 418. {
            mid(
                &p,
                x + w / 2. - 15.,
                bottom + 18.,
                if self.actual {
                    "Drag to pan"
                } else {
                    "Click to zoom"
                },
                14.,
                k.sub,
            )
        }
        let split = self.compare && self.proof.is_some();
        let mut panes = Vec::new();
        if split {
            let half = stage.width() / 2.;
            panes.push((rect(stage.left(), stage.top(), half, stage.height()), true));
            panes.push((
                rect(stage.left() + half, stage.top(), half, stage.height()),
                false,
            ));
            p.vline(stage.center().x, stage.y_range(), (1., k.line));
        } else {
            panes.push((stage, self.proof.is_none()))
        }
        let px = ctx.pixels_per_point();
        let output = self
            .proof
            .as_ref()
            .map_or(&photo.pixels, |proof| &proof.pixels);
        let native = vec2(output.width() as f32, output.height() as f32) / px;
        if self.actual && !self.appearance && !ui.memory(|m| m.has_focus(Id::new("limit"))) {
            let delta = ctx.input_mut(|i| {
                let mut d = Vec2::ZERO;
                for (key, v) in [
                    (Key::ArrowRight, Vec2::X),
                    (Key::ArrowLeft, -Vec2::X),
                    (Key::ArrowDown, Vec2::Y),
                    (Key::ArrowUp, -Vec2::Y),
                ] {
                    if i.consume_key(Modifiers::NONE, key) {
                        d += v;
                    }
                }
                d
            });
            self.center += delta * 48. / native;
        }
        for (area, before) in panes {
            let (img, texture) = if before {
                (&photo.pixels, &mut self.source)
            } else {
                (output, &mut self.copy)
            };
            let title = if before && photo.transparent {
                "Original on white"
            } else if before {
                "Original"
            } else {
                "JPEG copy"
            };
            mid(&p, area.center().x, area.top() + 17., title, -13., k.sub);
            let view = area
                .shrink2(vec2(12., 0.))
                .with_min_y(area.top() + 34.)
                .with_max_y(area.bottom() - 14.);
            let scale = if self.actual {
                1.
            } else {
                (view.width() / native.x)
                    .min(view.height() / native.y)
                    .min(1.)
            };
            let size = native * scale;
            let response = ui.interact(view, Id::new(("pan", before)), Sense::click_and_drag());
            let full = Rect::from_center_size(view.center(), size);
            if !self.actual
                && response.hovered()
                && response.hover_pos().is_some_and(|pt| full.contains(pt))
            {
                ctx.set_cursor_icon(CursorIcon::ZoomIn);
                if response.clicked()
                    && let Some(pt) = response.interact_pointer_pos()
                {
                    self.center = (pt - full.min) / size;
                    self.actual = true;
                    ctx.request_discard("Center the zoomed proof");
                    return;
                }
            }
            if self.actual {
                if response.hovered() || response.dragged() {
                    ctx.set_cursor_icon(if response.dragged() {
                        CursorIcon::Grabbing
                    } else {
                        CursorIcon::Grab
                    })
                }
                self.center -= response.drag_delta() / size;
                let lo = (view.size() / size * 0.5).min(Vec2::splat(0.5));
                self.center = self.center.clamp(lo, Vec2::splat(1.) - lo);
            }
            let origin = view.center() - size * self.center;
            let origin = pos2((origin.x * px).round() / px, (origin.y * px).round() / px);
            let dest = Rect::from_min_size(origin, size);
            let max = ctx.input(|i| i.max_texture_side);
            if img.width().max(img.height()) as usize > max {
                mid(
                    &p,
                    view.center().x,
                    view.center().y,
                    "Preview too large for GPU",
                    13.,
                    k.warn,
                );
                continue;
            }
            let tex = texture.get_or_insert_with(|| {
                ctx.load_texture(
                    title,
                    ColorImage::from_rgb(
                        [img.width() as usize, img.height() as usize],
                        img.as_raw(),
                    ),
                    TextureOptions::LINEAR,
                )
            });
            p.with_clip_rect(view)
                .image(tex.id(), dest, rect(0., 0., 1., 1.), C::WHITE);
        }
    }
}

// A small print with an offset back sheet, sun and two ridges.
fn picture(p: &Painter, o: Pos2, k: &Ink) {
    let at = |x, y| o + vec2(x, y);
    p.add(Shape::convex_polygon(
        vec![at(-70., -32.), at(36., -54.), at(54., 23.), at(-53., 46.)],
        k.link,
        Stroke::NONE,
    ));
    p.rect_filled(
        Rect::from_center_size(o + vec2(5., 5.), vec2(120., 90.)),
        9,
        k.card,
    );
    frame(
        p,
        Rect::from_center_size(o + vec2(5., 5.), vec2(120., 90.)),
        9,
        k.line,
    );
    p.rect_filled(
        Rect::from_center_size(o + vec2(5., 5.), vec2(106., 76.)),
        4,
        c(0xcee6fc),
    );
    p.circle_filled(at(26., -10.), 12., c(0xff844e));
    p.add(Shape::convex_polygon(
        vec![at(-48., 18.), at(-15., -14.), at(44., 42.), at(-48., 42.)],
        c(0x8075e9),
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![at(-37., 42.), at(24., 7.), at(58., 30.), at(58., 42.)],
        c(0x293064),
        Stroke::NONE,
    ));
    p.circle_filled(at(56., 40.), 20., k.card);
    p.circle_filled(at(56., 40.), 16., k.accent);
    tick(p, at(56., 40.), C::WHITE);
}
