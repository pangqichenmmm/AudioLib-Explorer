// app/audiolib-desktop/src/result_rows_tests.rs
//! Native pointer gestures must survive Metadata refreshes without crossing row identities.
use super::*;
use crate::ui_tests::{click_at, result_row_position};
use std::{cell::RefCell, rc::Rc};

fn row(id: &str, name: &str) -> AudioRow {
    AudioRow {
        id: id.into(),
        name: name.into(),
        ..Default::default()
    }
}

#[test]
fn metadata_refresh_and_append_preserve_native_double_click_for_existing_ids() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    let first = row("42", "Refresh target.wav");
    let other = row("43", "Other.wav");
    publish_audio_rows(&ui, vec![first.clone(), other.clone()]);
    let auditions = Rc::new(RefCell::new(Vec::new()));
    let observed = auditions.clone();
    ui.on_audition_requested(move |index| observed.borrow_mut().push(index));
    let weak = ui.as_weak();
    ui.on_row_clicked(move |index, _, _, play| {
        assert!(!play, "Default pointer clicks only select");
        weak.upgrade().unwrap().set_selected_row(index);
    });
    ui.show().unwrap();
    let position = result_row_position(&ui, "Refresh target.wav");
    click_at(&ui, position);
    assert_eq!(ui.get_selected_row(), 0);
    assert!(auditions.borrow().is_empty());
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(40));
    let mut refreshed = first;
    refreshed.tags = "new annotation".into();
    publish_audio_rows(&ui, vec![refreshed, other, row("44", "Appended.wav")]);
    assert_eq!(ui.get_rows().row_data(0).unwrap().tags, "new annotation");
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(60));
    click_at(&ui, position);
    assert_eq!(
        &*auditions.borrow(),
        &[0],
        "Refreshing Metadata and appending results must retain the double-click"
    );
    ui.hide().unwrap();
}

#[test]
fn refreshed_row_identity_order_count_and_missing_state_prevent_wrong_audition() {
    i_slint_backend_testing::init_no_event_loop();
    for change in ["different id", "reordered", "removed row", "missing"] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
        let first = row("42", "Original.wav");
        let other = row("43", "Other.wav");
        publish_audio_rows(&ui, vec![first.clone(), other.clone()]);
        let auditions = Rc::new(RefCell::new(Vec::new()));
        let observed = auditions.clone();
        ui.on_audition_requested(move |index| observed.borrow_mut().push(index));
        ui.show().unwrap();
        let position = result_row_position(&ui, "Original.wav");
        click_at(&ui, position);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(40));
        let replacement = match change {
            "different id" => vec![row("44", "Replacement.wav"), other],
            "reordered" => vec![other, first],
            "removed row" => vec![first],
            "missing" => vec![
                AudioRow {
                    missing: true,
                    ..first
                },
                other,
            ],
            _ => unreachable!(),
        };
        publish_audio_rows(&ui, replacement);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(60));
        click_at(&ui, position);
        assert!(
            auditions.borrow().is_empty(),
            "A refresh with {change} must not audition an obsolete click target"
        );
        ui.hide().unwrap();
    }
}

#[test]
fn row_updates_preserve_unrelated_tags_and_loaded_waveforms() {
    i_slint_backend_testing::init_no_event_loop();
    let root = tempfile::tempdir().unwrap();
    let config = AppConfig::load_in(root.path().to_path_buf()).unwrap();
    let provider = Arc::new(SqliteProvider::open(&config.paths.database).unwrap());
    let playback = PlaybackConfig::default();
    let engine = audiolib_audio::AudioEngine::new(playback.clone()).unwrap();
    let ui = AppWindow::new().unwrap();
    let controller = Controller::new(&ui, provider, engine.handle(), config, playback);
    let make = |id: i64| {
        AudioFile::from(audiolib_core::AudioFileData {
            id,
            file_path: format!("sample-{id}.wav"),
            tags: "room".into(),
            ..Default::default()
        })
    };
    let mut files = (1..=200).map(make).collect::<Vec<_>>();
    controller.publish_result_records(&ui, files.clone(), false);
    let baseline = ui.get_rows();
    let labels: Vec<_> = baseline.iter().map(|row| row.tag_preview).collect();
    controller.publish_result_records(&ui, files.clone(), false);
    assert!(
        baseline
            .iter()
            .zip(&labels)
            .all(|(row, tags)| row.tag_preview == *tags)
    );
    let thumbnail = Image::from_rgba8(SharedPixelBuffer::new(8, 4));
    let mut first = baseline.row_data(0).unwrap();
    first.wave = thumbnail.clone();
    first.wave_state = 1;
    first.played = true;
    baseline.set_row_data(0, first);

    ui.invoke_check_page_requested(true);
    assert_eq!(ui.get_checked_count(), 200);
    controller.publish_favorite_row(&ui, 1, true);
    let first = baseline.row_data(0).unwrap();
    assert!(first.checked && first.favorite && first.played);
    assert_eq!(first.wave, thumbnail);
    assert!(
        baseline
            .iter()
            .zip(&labels)
            .all(|(row, tags)| row.tag_preview == *tags)
    );

    files[0].favorite = true;
    files[0].tags = "exterior".into();
    controller.publish_saved_row(&ui, &files[0]);
    let saved = baseline.row_data(0).unwrap();
    assert_eq!(saved.tag_preview.row_data(0).unwrap(), "exterior");
    assert!(saved.checked && saved.favorite && saved.played);
    assert_eq!(saved.wave, thumbnail);
    files.push(make(201));
    controller.publish_result_records(&ui, files, true);
    assert_eq!(ui.get_rows(), baseline);
    assert_eq!(baseline.row_count(), 201);
    assert_eq!(baseline.row_data(0).unwrap(), saved);
    assert!(!baseline.row_data(200).unwrap().checked);
    assert!(
        baseline
            .iter()
            .skip(1)
            .zip(labels.iter().skip(1))
            .all(|(row, tags)| row.tag_preview == *tags)
    );
    update_result_row(&baseline, 0, 201, |row| row.favorite = false);
    assert!(baseline.row_data(0).unwrap().favorite);
    controller.shutdown();
}
