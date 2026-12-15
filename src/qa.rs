//! Optional local screenshot harness. Excluded from normal builds.
//! Set FITS_QA to a scene name and pass the image as the first CLI argument.
use super::*;
#[derive(Default)]
pub struct Run {
    frame: usize,
    ready: usize,
    requested: bool,
}
// Exercise the app's egui drop and pointer paths without automating Windows.
pub fn input(app: &Fits, raw: &mut RawInput) {
    let Ok(scene) = std::env::var("FITS_QA") else {
        return;
    };
    if scene == "saved" && app.qa.frame == 0 {
        raw.dropped_files.push(DroppedFile {
            path: Some(".lab/Field School.png".into()),
            ..Default::default()
        });
    }
    if scene == "compare" && app.proof.is_some() && (1..=4).contains(&app.qa.ready) {
        let pos = if app.qa.ready <= 2 {
            pos2(83., 593.)
        } else {
            pos2(504., 373.)
        };
        raw.events.retain(|e| {
            !matches!(
                e,
                Event::PointerMoved(_) | Event::PointerGone | Event::PointerButton { .. }
            )
        });
        raw.events.push(Event::PointerMoved(pos));
        if app.qa.ready % 2 == 1 {
            return;
        }
        for pressed in [true, false] {
            raw.events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
    }
}
pub fn step(app: &mut Fits, ctx: &Context) {
    let Ok(scene) = std::env::var("FITS_QA") else {
        return;
    };
    app.qa.frame += 1;
    if app.qa.frame == 1 {
        match scene.as_str() {
            "compare" => {
                app.theme = 1;
                app.accent = 1;
            }
            "small" => {
                app.theme = 1;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(760., 556.)));
            }
            "dawn" => {
                app.theme = 2;
                app.accent = 2;
            }
            "error" => {
                app.limit = "1".into();
                app.queue(ctx, 0);
            }
            "scale" => ctx.set_pixels_per_point(1.5),
            "focus" => ctx.memory_mut(|m| m.request_focus(Id::new("limit"))),
            "appearance" => {
                app.theme = 2;
                app.appearance = true
            }
            _ => {}
        }
    }
    if scene == "saved"
        && !app.qa.requested
        && let Some(proof) = app.proof.clone()
    {
        app.qa.requested = true;
        let dir = PathBuf::from(format!(".lab/run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        app.write_copy(ctx, proof, dir.join("Field School-under-200KB.jpg"));
    }
    if app.inbox.is_none() && app.due.is_none() {
        app.qa.ready += 1;
    }
    if app.qa.ready == 6 {
        if scene == "saved" {
            assert!(app.saved.is_some())
        }
        if scene == "compare" {
            assert!(app.compare, "compare button must select the split view");
            assert!(app.actual, "zoom click must reach the preview")
        }
        ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::default()))
    }
    for event in ctx.input(|i| i.events.clone()) {
        if let Event::Screenshot { image, .. } = event {
            let data: Vec<u8> = image.pixels.iter().flat_map(|pix| pix.to_array()).collect();
            image::save_buffer(
                format!(".lab/{scene}.png"),
                &data,
                image.width() as u32,
                image.height() as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
            ctx.send_viewport_cmd(ViewportCommand::Close)
        }
    }
    if app.qa.frame > 500 {
        ctx.send_viewport_cmd(ViewportCommand::Close)
    }
    ctx.request_repaint_after(Duration::from_millis(25));
}
