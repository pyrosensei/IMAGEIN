use super::*;
use std::{fs, sync::mpsc, time::Duration};

fn blank() -> (Session, mpsc::Receiver<()>, PathBuf) {
    let path = crate::test_dir("blank-draft").join("pass.png");
    fs::copy("docs/Field School.png", &path).unwrap();
    let (tx, rx) = mpsc::channel();
    let mut session = Session::waiting(move || {
        let _ = tx.send(());
    });
    session.open(Ok(path.clone()));
    (session, rx, path)
}

fn reply(session: &mut Session, rx: &mpsc::Receiver<()>) {
    loop {
        rx.recv_timeout(Duration::from_secs(15)).unwrap();
        if session.poll() {
            return;
        }
    }
}

fn request() -> Request {
    Request {
        ceiling: 137_000,
        ..Request::default()
    }
}

#[test]
fn blank_draft_has_only_a_bounded_preview_and_cannot_save() {
    let (mut s, rx, path) = blank();
    s.save(None);
    assert!(!s.queued());
    reply(&mut s, &rx);
    assert_eq!(s.stage, Stage::Editing);
    assert!(s.awaiting_edit() && s.source.is_some());
    s.begin();
    s.save(None);
    reply(&mut s, &rx);
    assert_eq!(s.stage, Stage::Editing);
    let photo = s.photo.clone().unwrap();
    assert_eq!(photo.pixels.dims(), (1024, 656));
    assert!(photo.pixels.retained_pixel_bytes() <= 384 * 384 * 4);
    assert!(s.error.is_none() && s.proof.is_none() && !s.queued());
    assert_eq!(s.last_job.trials, 0);
    s.save(Some(path.with_file_name("blocked.png")));
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    s.edit_recipe(Ok(request().into()));
    s.begin();
    reply(&mut s, &rx);
    assert_eq!(s.stage, Stage::Ready);
    assert!(!Arc::ptr_eq(&photo, s.photo.as_ref().unwrap()));
    let verified = s.photo.clone().unwrap();
    s.wait_for_edit();
    assert!(s.proof.is_none() && s.awaiting_edit());
    assert!(Arc::ptr_eq(&verified, s.photo.as_ref().unwrap()));
}

#[test]
fn edit_while_reading_starts_only_the_requested_job() {
    let (mut s, rx, _) = blank();
    s.edit_recipe(Ok(request().into()));
    reply(&mut s, &rx);
    assert_eq!(s.stage, Stage::Preparing);
    assert!(!s.awaiting_edit());
    reply(&mut s, &rx);
    assert_eq!(s.stage, Stage::Ready);
    assert_eq!(s.proof.unwrap().request, request());
}

#[test]
fn clearing_while_reading_or_preparing_revokes_queued_saves() {
    for preparing in [false, true] {
        let (mut s, rx, path) = blank();
        s.edit_recipe(Ok(request().into()));
        s.save(None);
        assert!(s.queued());
        if preparing {
            reply(&mut s, &rx);
            assert_eq!(s.stage, Stage::Preparing);
        }
        let generation = s.generation;
        s.wait_for_edit();
        assert_ne!(s.generation, generation);
        assert!(!s.queued());
        while s.photo.is_none() {
            reply(&mut s, &rx);
        }
        assert_eq!(s.stage, Stage::Editing);
        assert!(s.awaiting_edit() && s.proof.is_none() && s.saved.is_none());
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }
}

#[test]
fn real_edit_supersedes_a_pending_thumbnail() {
    let (mut s, rx, _) = blank();
    reply(&mut s, &rx);
    s.edit(Ok(request()));
    s.begin();
    reply(&mut s, &rx);
    assert_eq!(s.stage, Stage::Ready);
    assert_eq!(s.proof.unwrap().request, request());
}

fn detail(x: f64) -> Viewport {
    Viewport {
        width: 64,
        height: 48,
        region: Some((x, 360., 64., 48.)),
    }
}

#[test]
fn latest_detail_wins_and_collapse_releases_both_surfaces() {
    let (mut s, rx, path) = blank();
    s.edit(Ok(request()));
    reply(&mut s, &rx);
    reply(&mut s, &rx);
    let generation = s.generation;
    for x in 410..=500 {
        s.request_display(Some(detail(x as f64)), Some(detail(x as f64)));
    }
    reply(&mut s, &rx);
    assert!(s.detail_reply());
    assert_eq!(s.stage, Stage::Ready);
    assert_eq!(s.generation, generation);
    assert!(s.display_pixels(false, detail(410.)).is_none());
    let expected = image::open(path).unwrap().to_rgb8();
    let pixels = s.display_pixels(false, detail(500.)).unwrap();
    assert_eq!(pixels.len(), 64 * 48);
    let [r, g, b] = expected.get_pixel(500, 360).0;
    assert_eq!(pixels[0], u32::from_be_bytes([0, r, g, b]));
    assert_eq!(s.display_pixels(true, detail(500.)).unwrap().len(), 64 * 48);
    let serial = s.worker.serial;
    s.request_display(Some(detail(500.)), Some(detail(500.)));
    assert_eq!(s.worker.serial, serial);
    s.request_display(None, None);
    assert!(s.display.pixels.iter().all(|p| p.capacity() == 0));
}

#[test]
fn detail_cannot_steal_a_save_or_survive_an_edit() {
    let (mut s, rx, path) = blank();
    s.request_display(Some(detail(0.)), None);
    reply(&mut s, &rx);
    reply(&mut s, &rx);
    s.request_display(Some(detail(0.)), None);
    s.edit(Ok(request()));
    assert!(!s.display.pending);
    s.begin();
    s.request_display(Some(detail(0.)), None);
    reply(&mut s, &rx);
    assert_eq!(s.stage, Stage::Ready);
    s.request_display(Some(detail(0.)), Some(detail(0.)));
    s.save(None);
    s.request_display(Some(detail(0.)), None);
    reply(&mut s, &rx);
    assert_eq!(s.stage, Stage::Saved);
    assert!(s.saved.as_ref().unwrap().exists());
    assert!(!s.detail_reply());
    s.request_display(Some(detail(0.)), None);
    s.open(Ok(path));
    assert!(!s.display.pending);
    assert_eq!(s.display.views, [None, None]);
}

#[test]
fn oversized_details_do_not_invalidate_ready_proof() {
    let (mut s, rx, _) = blank();
    s.edit(Ok(request()));
    reply(&mut s, &rx);
    reply(&mut s, &rx);
    let large = Viewport {
        width: 2000,
        height: 1600,
        region: None,
    };
    s.request_display(Some(large), None);
    reply(&mut s, &rx);
    assert!(s.display_failed());
    assert_eq!(s.stage, Stage::Ready);
    assert!(s.error.is_none() && s.proof.is_some());
    s.request_display(Some(detail(0.)), None);
    reply(&mut s, &rx);
    assert!(!s.display_failed());
}
