// app/audiolib-desktop/src/ui_tests.rs
//! UI regression checks use an isolated Slint backend, with no audio or user database.
use crate::{AppWindow, AudioRow, FolderRow, SourceRow};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::{ComponentHandle, Model, ModelRc, VecModel, platform::WindowEvent};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[test]
fn artwork_management_actions_are_reachable_in_both_modes_and_languages() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        for remote in [false, true] {
            let ui = AppWindow::new().unwrap();
            ui.window()
                .set_size(slint::LogicalSize::new(1400.0, 1000.0));
            ui.set_chinese(chinese);
            ui.set_sm_sources(source_rows(remote));
            ui.set_remote_mode(remote);
            ui.invoke_open_library(0);
            ui.set_sm_selected(if remote { 1 } else { 0 });
            ui.set_sm_page(if remote { 2 } else { 0 });
            ui.set_has_selection(true);
            ui.set_selected_album("Sound pack".into());
            let actions = Rc::new(RefCell::new(Vec::new()));
            let observed = actions.clone();
            ui.on_artwork_action_requested(move |action| observed.borrow_mut().push(action));
            ui.show().unwrap();
            click_label(
                &ui,
                if chinese {
                    "当前目录的专辑封面 ▸"
                } else {
                    "Album cover in this folder ▸"
                },
            );
            assert!(ui.get_artwork_management_expanded());
            let labels = if chinese {
                [
                    "指定 / 替换本目录图片…",
                    "移除本目录封面",
                    "恢复本目录默认",
                    "重新加载本目录封面",
                ]
            } else {
                [
                    "Set folder image…",
                    "Remove folder cover",
                    "Restore folder default",
                    "Reload folder cover",
                ]
            };
            for (label, action) in labels.into_iter().zip([2, 3, 4, 0]) {
                click_label(&ui, label);
                assert_eq!(actions.borrow().last(), Some(&action));
            }
            ui.set_artwork_busy(true);
            click_label(
                &ui,
                if chinese {
                    "移除本目录封面"
                } else {
                    "Remove folder cover"
                },
            );
            assert_eq!(
                actions.borrow().len(),
                4,
                "busy artwork actions are disabled"
            );
            ui.hide().unwrap();
        }
    }
}

#[test]
fn artwork_preferences_and_actions_are_disabled_during_library_transitions_and_close() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        for remote in [false, true] {
            let ui = AppWindow::new().unwrap();
            ui.window()
                .set_size(slint::LogicalSize::new(1400.0, 1000.0));
            ui.set_chinese(chinese);
            ui.set_sm_sources(source_rows(remote));
            ui.set_remote_mode(remote);
            ui.invoke_open_library(0);
            ui.set_sm_selected(if remote { 1 } else { 0 });
            ui.set_sm_page(if remote { 2 } else { 0 });
            ui.set_has_selection(true);
            ui.set_selected_album("Sound pack".into());
            ui.set_artwork_management_expanded(true);
            let actions = Rc::new(RefCell::new(Vec::new()));
            let observed = actions.clone();
            ui.on_artwork_action_requested(move |action| observed.borrow_mut().push(action));
            let preferences = Rc::new(RefCell::new(Vec::new()));
            let observed = preferences.clone();
            ui.on_artwork_enabled_requested(move |enabled| observed.borrow_mut().push(enabled));
            ui.show().unwrap();
            let labels = if chinese {
                [
                    "指定 / 替换本目录图片…",
                    "移除本目录封面",
                    "恢复本目录默认",
                    "重新加载本目录封面",
                ]
            } else {
                [
                    "Set folder image…",
                    "Remove folder cover",
                    "Restore folder default",
                    "Reload folder cover",
                ]
            };
            for gate in 0..4 {
                ui.set_artwork_busy(gate == 0);
                ui.set_library_busy(gate == 1);
                ui.set_ds_applying(gate == 2);
                ui.set_closing(gate == 3);
                for label in labels {
                    click_label(&ui, label);
                }
                assert!(ui.get_artwork_enabled());
                assert!(preferences.borrow().is_empty());
                assert!(actions.borrow().is_empty());
            }
            ui.set_closing(false);
            click_label(&ui, labels[1]);
            assert_eq!(&*actions.borrow(), &[3]);
            ui.invoke_close_library_manager();
            ui.invoke_open_global_settings(1);
            // The expanded appearance editor can place this preference below
            // the initial viewport. Exercise it after scrolling into view.
            ui.invoke_scroll_main_to_end();
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
            let toggle = if chinese {
                "显示封面（本地与服务器）"
            } else {
                "Show covers (local and server)"
            };
            for gate in 0..4 {
                ui.set_artwork_busy(gate == 0);
                ui.set_library_busy(gate == 1);
                ui.set_ds_applying(gate == 2);
                ui.set_closing(gate == 3);
                click_label(&ui, toggle);
                assert!(ui.get_artwork_enabled());
                assert!(preferences.borrow().is_empty());
            }
            ui.set_closing(false);
            click_label(&ui, toggle);
            assert!(!ui.get_artwork_enabled());
            assert_eq!(&*preferences.borrow(), &[false]);
            ui.hide().unwrap();
        }
    }
}

#[test]
fn local_cover_cache_actions_live_in_global_settings_in_both_modes() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        for remote in [false, true] {
            let ui = AppWindow::new().unwrap();
            ui.window()
                .set_size(slint::LogicalSize::new(1400.0, 1000.0));
            ui.set_chinese(chinese);
            ui.set_remote_mode(remote);
            let requests = Rc::new(RefCell::new(Vec::new()));
            let observed = requests.clone();
            ui.on_artwork_action_requested(move |action| observed.borrow_mut().push(action));
            ui.show().unwrap();
            ui.invoke_open_global_settings(4);
            let clear = if chinese {
                "清理本机封面缓存…"
            } else {
                "Clear cover thumbnails"
            };
            ui.set_artwork_busy(true);
            click_label(&ui, clear);
            assert!(requests.borrow().is_empty());
            ui.set_artwork_busy(false);
            click_label(&ui, clear);
            assert!(
                requests.borrow().is_empty(),
                "opening cache cleanup confirmation must not clear anything"
            );
            click_label(
                &ui,
                if chinese {
                    "取消清理封面"
                } else {
                    "Cancel cover cleanup"
                },
            );
            assert!(requests.borrow().is_empty());
            click_label(&ui, clear);
            let confirm = if chinese {
                "确认清理封面缓存"
            } else {
                "Clear cover cache"
            };
            ui.set_artwork_busy(true);
            click_label(&ui, confirm);
            assert!(requests.borrow().is_empty());
            ui.set_artwork_busy(false);
            click_label(&ui, confirm);
            assert_eq!(&*requests.borrow(), &[1]);
            assert!(!ui.get_library_visible());
            ui.hide().unwrap();
        }
    }
}

#[test]
fn mirror_folder_action_requires_an_existing_cache_and_remains_available_during_sync() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window()
            .set_size(slint::LogicalSize::new(1400.0, 1000.0));
        ui.set_chinese(chinese);
        ui.set_sm_sources(source_rows(true));
        ui.set_remote_mode(true);
        ui.invoke_open_library(0);
        ui.set_sm_selected(1);
        ui.set_sm_page(2);
        let calls = Rc::new(RefCell::new(0));
        let observed = calls.clone();
        ui.on_sm_open_cache_requested(move || *observed.borrow_mut() += 1);
        ui.show().unwrap();
        let label = if chinese {
            "打开镜像目录"
        } else {
            "Open mirror folder"
        };
        click_label(&ui, label);
        assert_eq!(*calls.borrow(), 0, "a missing cache cannot be opened");
        ui.set_sm_cache_available(true);
        ui.set_ds_syncing(true);
        click_label(&ui, label);
        assert_eq!(*calls.borrow(), 1);
        ui.set_sm_cache_available(false);
        click_label(&ui, label);
        assert_eq!(
            *calls.borrow(),
            1,
            "changing to a missing cache disables the action"
        );
        ui.hide().unwrap();
    }
}

#[test]
fn snapshot_sync_controls_pause_once_and_offer_continue_and_restart_on_both_pages() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        for page in [0, 2] {
            let ui = AppWindow::new().unwrap();
            ui.window()
                .set_size(slint::LogicalSize::new(1400.0, 1000.0));
            ui.set_chinese(chinese);
            ui.set_sm_sources(source_rows(true));
            ui.set_remote_mode(true);
            ui.invoke_open_library(0);
            ui.set_sm_selected(1);
            ui.set_sm_page(page);
            ui.set_ds_syncing(true);
            let calls = Rc::new(RefCell::new(Vec::new()));
            let observed = calls.clone();
            let weak = ui.as_weak();
            ui.on_data_source_sync_pause_requested(move || {
                observed.borrow_mut().push("pause");
                weak.upgrade().unwrap().set_ds_sync_pausing(true);
            });
            let observed = calls.clone();
            ui.on_data_source_sync_requested(move || observed.borrow_mut().push("continue"));
            let observed = calls.clone();
            ui.on_data_source_sync_restart_requested(move || observed.borrow_mut().push("restart"));
            ui.show().unwrap();
            let pause = if chinese {
                "暂停同步"
            } else {
                "Pause sync"
            };
            click_label(&ui, pause);
            assert!(calls.borrow().is_empty(), "publication cannot be paused");
            ui.set_ds_sync_can_pause(true);
            if page == 0 {
                // The first source activation keeps its existing settings gate;
                // cancellation must remain reachable while its provider is pending.
                ui.set_library_busy(true);
                ui.set_ds_applying(true);
            }
            click_label(&ui, pause);
            click_label(
                &ui,
                if chinese {
                    "正在暂停…"
                } else {
                    "Pausing…"
                },
            );
            assert_eq!(&*calls.borrow(), &["pause"]);
            ui.set_library_busy(false);
            ui.set_ds_applying(false);
            ui.set_ds_syncing(false);
            ui.set_ds_sync_pausing(false);
            ui.set_ds_sync_paused(true);
            ui.set_ds_sync_pending(true);
            click_label(
                &ui,
                if chinese {
                    "继续同步"
                } else {
                    "Continue sync"
                },
            );
            click_label(
                &ui,
                if chinese {
                    "重新下载"
                } else {
                    "Restart download"
                },
            );
            assert_eq!(&*calls.borrow(), &["pause", "continue", "restart"]);
            ui.hide().unwrap();
        }
    }
}

#[test]
fn server_cache_page_hides_local_scans_and_shared_audition_preferences() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window()
            .set_size(slint::LogicalSize::new(1400.0, 1000.0));
        ui.set_chinese(chinese);
        ui.set_sm_sources(source_rows(true));
        ui.set_remote_mode(true);
        ui.invoke_open_library(0);
        ui.set_sm_selected(1);
        ui.set_sm_page(2);
        ui.show().unwrap();

        let (add, incr, full, hold, scan_note, audition) = if chinese {
            (
                "添加文件夹…",
                "增量扫描…",
                "全量扫描…",
                "试听开始后 3 秒内暂缓列表波形批量请求",
                "扫描请到「目录与扫描」页。",
                "试听/性能",
            )
        } else {
            (
                "Add folder…",
                "Incremental scan…",
                "Full scan…",
                "Hold list-waveform batch requests during first 3 s after audition start",
                "Scans are on the Roots and scans page.",
                "Audition / performance",
            )
        };
        for label in [add, incr, full] {
            assert!(
                !has_label(&ui, label),
                "remote cache page must hide dead scan control: {label}"
            );
        }
        assert!(
            !has_label(
                &ui,
                if chinese {
                    "扫描与更新"
                } else {
                    "Scan and update"
                }
            ),
            "remote cache page must not keep a fake Scan and update section"
        );
        assert!(
            has_label(&ui, scan_note),
            "missing short scan redirect note"
        );
        assert!(!has_label(&ui, audition));
        assert!(!has_label(&ui, hold));

        // Local settings still expose the scan controls unchanged.
        ui.set_remote_mode(false);
        ui.set_sm_sources(source_rows(false));
        ui.set_sm_selected(0);
        ui.set_sm_page(0);
        for label in [add, incr, full] {
            assert!(
                has_label(&ui, label),
                "local settings must keep scan control: {label}"
            );
        }
        assert!(
            has_label(
                &ui,
                if chinese {
                    "扫描与更新"
                } else {
                    "Scan and update"
                }
            ),
            "local settings must keep Scan and update"
        );
        assert!(
            !has_label(&ui, hold),
            "shared audition preferences do not belong to a local library"
        );
        ui.invoke_close_library_manager();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let observed = changes.clone();
        ui.on_hold_list_waveform_batches_requested(move |hold| observed.borrow_mut().push(hold));
        ui.invoke_open_global_settings(3);
        for remote in [false, true] {
            ui.set_remote_mode(remote);
            click_label(&ui, hold);
            assert_eq!(changes.borrow().len(), if remote { 2 } else { 1 });
        }
        assert_eq!(&*changes.borrow(), &[true, false]);
        ui.hide().unwrap();
    }
}

#[test]
fn keyboard_selection_keeps_compact_result_rows_visible() {
    i_slint_backend_testing::init_no_event_loop();
    for (width, height) in [(1080.0, 700.0), (1440.0, 900.0)] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(width, height));
        ui.set_rows(ModelRc::new(VecModel::from(
            (0..120)
                .map(|index| AudioRow {
                    id: index.to_string().into(),
                    name: format!("Scroll {index}.wav").into(),
                    ..Default::default()
                })
                .collect::<Vec<_>>(),
        )));
        ui.set_selected_row(0);
        let weak = ui.as_weak();
        ui.on_selection_step_requested(move |step| {
            let ui = weak.upgrade().unwrap();
            ui.set_selected_row((ui.get_selected_row() + step).clamp(0, 119));
        });
        ui.show().unwrap();
        // A row spans horizontally scrollable columns, so its midpoint can be clipped
        // behind the inspector. Focus the visible left edge before sending real keys.
        click_at(&ui, result_row_position(&ui, "Scroll 0.wav"));
        for (key, targets) in [
            (
                slint::platform::Key::DownArrow,
                (1..=95).collect::<Vec<_>>(),
            ),
            (slint::platform::Key::UpArrow, (0..95).rev().collect()),
        ] {
            for target in targets {
                send_keys(&ui, &[key.into()]);
                i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
                assert_eq!(ui.get_selected_row(), target);
                let list = ElementHandle::find_by_element_id(&ui, "AppWindow::result-list")
                    .next()
                    .unwrap();
                let row =
                    ElementHandle::find_by_accessible_label(&ui, &format!("Scroll {target}.wav"))
                        .next()
                        .unwrap_or_else(|| {
                            panic!("Selected row {target} is outside the virtualized view")
                        });
                let top = row.absolute_position().y;
                let bottom = top + row.size().height;
                let view_top = list.absolute_position().y;
                let view_bottom = view_top + list.size().height;
                assert!(
                    top >= view_top - 1.0 && bottom <= view_bottom + 1.0,
                    "Selected row {target} spans {top}..{bottom}, outside {view_top}..{view_bottom} at {width}x{height}"
                );
            }
        }
        ui.hide().unwrap();
    }
}

#[test]
fn scan_progress_controls_pause_resume_cancel_and_guard_terminal_phases() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.set_chinese(chinese);
        ui.window().set_size(slint::LogicalSize::new(1100.0, 780.0));
        ui.set_scanning(true);
        ui.set_scan_summary("100000 sounds checked · 99872 unchanged".into());
        ui.set_scan_current_path("N:/Sounds/Large library/aircraft.wav".into());
        let calls = Rc::new(RefCell::new(Vec::new()));
        let observed = calls.clone();
        let weak = ui.as_weak();
        ui.on_scan_pause_requested(move || {
            let ui = weak.upgrade().unwrap();
            observed.borrow_mut().push("toggle");
            ui.set_scan_paused(!ui.get_scan_paused());
        });
        let observed = calls.clone();
        let weak = ui.as_weak();
        ui.on_scan_cancel_requested(move || {
            observed.borrow_mut().push("cancel");
            weak.upgrade().unwrap().set_scan_cancelling(true);
        });
        ui.show().unwrap();
        let pause = if chinese {
            "暂停扫描"
        } else {
            "Pause scan"
        };
        let resume = if chinese {
            "继续扫描"
        } else {
            "Resume scan"
        };
        let cancel = if chinese {
            "取消扫描"
        } else {
            "Cancel scan"
        };
        ui.set_scan_validating(true);
        click_label(&ui, pause);
        assert!(calls.borrow().is_empty());
        ui.set_scan_validating(false);
        click_label(&ui, pause);
        assert!(ui.get_scan_paused());
        click_label(&ui, resume);
        assert!(!ui.get_scan_paused());
        click_scan_item(&ui, pause);
        assert!(ui.get_scan_paused());
        click_label(&ui, cancel);
        click_label(&ui, resume);
        assert_eq!(&*calls.borrow(), &["toggle", "toggle", "toggle", "cancel"]);
        ui.set_scan_cancelling(false);
        ui.set_scan_finalizing(true);
        click_label(&ui, resume);
        click_label(&ui, cancel);
        assert_eq!(
            calls.borrow().len(),
            4,
            "final reconciliation disables control requests"
        );
        ui.set_scanning(false);
        assert!(
            ElementHandle::find_by_accessible_label(&ui, cancel)
                .next()
                .is_none()
        );
        ui.hide().unwrap();
    }
}

#[test]
fn classic_transport_keeps_separate_play_pause_and_shared_transform_state() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_audio_ready(true);
    ui.set_playback_state(2);
    ui.set_pitch_text("7.00".into());
    ui.set_speed_text("0.50".into());
    let actions = Rc::new(RefCell::new(Vec::new()));
    let observed = actions.clone();
    let weak = ui.as_weak();
    ui.on_start_requested(move || {
        observed.borrow_mut().push("play".to_owned());
        let ui = weak.upgrade().unwrap();
        ui.set_playback_state(3);
        ui.set_playing(true);
    });
    let observed = actions.clone();
    let weak = ui.as_weak();
    ui.on_pause_requested(move || {
        observed.borrow_mut().push("pause".to_owned());
        let ui = weak.upgrade().unwrap();
        ui.set_playback_state(4);
        ui.set_playing(false);
    });
    let observed = actions.clone();
    ui.on_transform_requested(move |pitch, rate, mono, repeat| {
        observed
            .borrow_mut()
            .push(format!("{pitch}/{rate}/{mono}/{repeat}"));
    });
    ui.show().unwrap();
    click_label(&ui, "Play");
    click_label(&ui, "Pause");
    click_label(&ui, "Mono monitoring");
    // A round trip through Studio must retain the toggled transform state.
    crate::theme::apply_theme(&ui, audiolib_core::config::STUDIO_THEME);
    crate::theme::apply_theme(&ui, audiolib_core::config::DEFAULT_THEME);
    click_label(&ui, "Repeat sound");
    assert_eq!(
        &*actions.borrow(),
        &[
            "play",
            "pause",
            "7.00/0.50/true/false",
            "7.00/0.50/true/true"
        ]
    );
    ui.hide().unwrap();
}

#[test]
fn studio_workbench_view_menu_reaches_library_and_inspector_without_the_rail() {
    use audiolib_core::config::{DEFAULT_V2_THEME, STUDIO_THEME};

    i_slint_backend_testing::init_no_event_loop();
    for id in [DEFAULT_V2_THEME, STUDIO_THEME] {
        for chinese in [false, true] {
            let ui = AppWindow::new().unwrap();
            ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
            ui.set_chinese(chinese);
            crate::theme::apply_theme(&ui, id);
            ui.set_sidebar_visible(false);
            ui.set_inspector_visible(false);
            ui.show().unwrap();
            let view = if chinese { "视图" } else { "View" };
            click_menu_item(
                &ui,
                view,
                if chinese {
                    "音效库目录"
                } else {
                    "Library sidebar"
                },
            );
            assert!(ui.get_sidebar_visible());
            click_menu_item(
                &ui,
                view,
                if chinese {
                    "切换到筛选"
                } else {
                    "Show filters"
                },
            );
            assert!(ui.get_inspector_visible() && ui.get_filters_visible());
            click_menu_item(
                &ui,
                view,
                if chinese {
                    "切换到声音详情"
                } else {
                    "Show sound details"
                },
            );
            assert!(ui.get_inspector_visible() && !ui.get_filters_visible());
            click_menu_item(
                &ui,
                view,
                if chinese {
                    "右侧面板（筛选 / 详情）"
                } else {
                    "Side panel (filters / details)"
                },
            );
            assert!(!ui.get_inspector_visible());
            ui.hide().unwrap();
        }
    }
}

#[test]
fn audition_buttons_have_distinct_transport_actions_and_submit_transform_settings() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    crate::theme::apply_theme(&ui, audiolib_core::config::STUDIO_THEME);
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_audio_ready(true);
    ui.set_pitch_text("7.00".into());
    ui.set_speed_text("0.50".into());
    let actions = Rc::new(RefCell::new(Vec::new()));
    let copy = actions.clone();
    ui.on_start_requested(move || copy.borrow_mut().push("play".to_string()));
    let copy = actions.clone();
    ui.on_pause_requested(move || copy.borrow_mut().push("pause".to_string()));
    let copy = actions.clone();
    ui.on_transform_requested(move |pitch, rate, mono, repeat| {
        copy.borrow_mut()
            .push(format!("{pitch}/{rate}/{mono}/{repeat}"));
    });
    ui.show().unwrap();
    // Play and Pause share one toggle whose label follows the transport.
    for label in ["Play", "Pause", "Mono monitoring", "Repeat sound"] {
        ui.set_playing(label == "Pause");
        assert_eq!(
            ElementHandle::find_by_accessible_label(&ui, "Pause")
                .next()
                .is_some(),
            label == "Pause",
            "the toggle reads Pause only while playing"
        );
        let item = ElementHandle::find_by_accessible_label(&ui, label)
            .next()
            .expect(label);
        let origin = item.absolute_position();
        let size = item.size();
        let position =
            slint::LogicalPosition::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0);
        ui.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position,
            button: slint::platform::PointerEventButton::Left,
        });
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position,
            button: slint::platform::PointerEventButton::Left,
        });
    }
    assert_eq!(
        &*actions.borrow(),
        &[
            "play",
            "pause",
            "7.00/0.50/true/false",
            "7.00/0.50/true/true"
        ]
    );
    ui.hide().unwrap();
}

#[test]
fn single_click_play_checkbox_is_visible_and_clickable_in_both_languages_and_layouts() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        for (width, height) in [(1080.0, 700.0), (1440.0, 900.0)] {
            let ui = AppWindow::new().unwrap();
            ui.window().set_size(slint::LogicalSize::new(width, height));
            ui.set_chinese(chinese);
            assert!(!ui.get_audition_play_on_single_click());
            let changes = Rc::new(RefCell::new(Vec::new()));
            let observed = changes.clone();
            ui.on_single_click_play_requested(move |enabled| {
                observed.borrow_mut().push(enabled);
            });
            ui.show().unwrap();
            let label = if chinese {
                "单击播放"
            } else {
                "Single-click play"
            };
            let checkbox = ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .unwrap_or_else(|| panic!("Missing checkbox: {label}"));
            let origin = checkbox.absolute_position();
            let size = checkbox.size();
            assert!(size.width > 0.0 && size.height > 0.0, "{label} is hidden");
            assert!(
                origin.x >= 0.0 && origin.x + size.width <= width,
                "{label} is horizontally clipped at {width}x{height}"
            );
            assert!(
                origin.y >= 0.0 && origin.y + size.height <= height,
                "{label} is vertically clipped at {width}x{height}"
            );
            click_label(&ui, label);
            assert!(ui.get_audition_play_on_single_click());
            assert_eq!(&*changes.borrow(), &[true]);
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(500));
            click_label(&ui, label);
            assert!(!ui.get_audition_play_on_single_click());
            assert_eq!(&*changes.borrow(), &[true, false]);
            ui.hide().unwrap();
        }
    }
}

#[test]
fn result_click_preview_mode_preserves_double_click_and_keyboard_selection() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_rows(ModelRc::new(VecModel::from(vec![
        AudioRow {
            id: "42".into(),
            name: "First click.wav".into(),
            ..Default::default()
        },
        AudioRow {
            id: "43".into(),
            name: "Next selection.wav".into(),
            ..Default::default()
        },
    ])));
    let clicks = Rc::new(RefCell::new(Vec::new()));
    let observed = clicks.clone();
    let weak = ui.as_weak();
    ui.on_row_clicked(move |index, toggle, range, play| {
        observed.borrow_mut().push((index, toggle, range, play));
        weak.upgrade().unwrap().set_selected_row(index);
    });
    let auditions = Rc::new(RefCell::new(Vec::new()));
    let observed = auditions.clone();
    ui.on_audition_requested(move |index| observed.borrow_mut().push(index));
    let steps = Rc::new(RefCell::new(Vec::new()));
    let observed = steps.clone();
    let weak = ui.as_weak();
    ui.on_selection_step_requested(move |step| {
        observed.borrow_mut().push(step);
        let ui = weak.upgrade().unwrap();
        ui.set_selected_row((ui.get_selected_row() + step).clamp(0, 1));
    });
    ui.show().unwrap();
    assert!(!ui.get_audition_play_on_single_click());
    let position = result_row_position(&ui, "First click.wav");
    click_at(&ui, position);
    assert_eq!(&*clicks.borrow(), &[(0, false, false, false)]);
    assert!(
        auditions.borrow().is_empty(),
        "One click only selects by default"
    );
    // The second release must occur inside the real double-click interval.
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(100));
    click_at(&ui, position);
    assert_eq!(&*auditions.borrow(), &[0]);
    assert!(clicks.borrow().iter().all(|request| !request.3));

    ui.set_audition_play_on_single_click(true);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(500));
    clicks.borrow_mut().clear();
    auditions.borrow_mut().clear();
    click_at(&ui, position);
    assert_eq!(&*clicks.borrow(), &[(0, false, false, true)]);
    assert!(auditions.borrow().is_empty());
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(100));
    click_at(&ui, position);
    assert!(
        auditions.borrow().is_empty(),
        "Single-click mode must not request extra double-click playback"
    );
    assert!(clicks.borrow().iter().all(|request| request.3));

    clicks.borrow_mut().clear();
    send_keys(&ui, &[slint::platform::Key::DownArrow.into()]);
    assert_eq!(ui.get_selected_row(), 1);
    send_keys(&ui, &[slint::platform::Key::UpArrow.into()]);
    assert_eq!(ui.get_selected_row(), 0);
    assert_eq!(&*steps.borrow(), &[1, -1]);
    assert!(clicks.borrow().is_empty());
    send_keys(
        &ui,
        &[
            slint::platform::Key::Shift.into(),
            slint::platform::Key::DownArrow.into(),
        ],
    );
    assert_eq!(&*clicks.borrow(), &[(1, false, true, false)]);
    assert!(
        auditions.borrow().is_empty(),
        "Keyboard selection remains silent"
    );
    ui.hide().unwrap();
}

#[test]
fn missing_result_rows_never_preview_in_either_click_mode() {
    i_slint_backend_testing::init_no_event_loop();
    for enabled in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
        ui.set_audition_play_on_single_click(enabled);
        ui.set_rows(ModelRc::new(VecModel::from(vec![AudioRow {
            id: "42".into(),
            name: "Missing preview.wav".into(),
            missing: true,
            ..Default::default()
        }])));
        let clicks = Rc::new(RefCell::new(Vec::new()));
        let observed = clicks.clone();
        ui.on_row_clicked(move |index, toggle, range, play| {
            observed.borrow_mut().push((index, toggle, range, play));
        });
        ui.on_audition_requested(|_| panic!("A missing source cannot be auditioned"));
        ui.show().unwrap();
        let position = result_row_position(&ui, "Missing preview.wav");
        click_at(&ui, position);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(100));
        click_at(&ui, position);
        assert!(!clicks.borrow().is_empty());
        assert!(clicks.borrow().iter().all(|request| !request.3));
        ui.hide().unwrap();
    }
}

#[test]
fn result_favorite_cell_never_selects_or_auditions_the_row() {
    i_slint_backend_testing::init_no_event_loop();
    for theme in audiolib_core::config::THEME_IDS {
        for chinese in [false, true] {
            let ui = AppWindow::new().unwrap();
            crate::theme::apply_theme(&ui, theme);
            ui.set_chinese(chinese);
            ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
            ui.set_audition_play_on_single_click(true);
            ui.set_rows(ModelRc::new(VecModel::from(vec![AudioRow {
                id: "42".into(),
                name: "Favorite target.wav".into(),
                ..Default::default()
            }])));
            ui.on_row_clicked(|_, _, _, _| panic!("Favorite must not select or preview a row"));
            ui.on_audition_requested(|_| panic!("Favorite must not audition a row"));
            let favorites = Rc::new(RefCell::new(Vec::new()));
            let observed = favorites.clone();
            ui.on_favorite_set_requested(move |id, value| {
                observed.borrow_mut().push((id.to_string(), value));
            });
            ui.show().unwrap();
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
            let label = if chinese {
                "收藏：Favorite target.wav"
            } else {
                "Favorite: Favorite target.wav"
            };
            click_label(&ui, label);
            assert_eq!(&*favorites.borrow(), &[("42".to_owned(), true)]);
            ui.set_metadata_writes_blocked(true);
            click_label(&ui, label);
            assert_eq!(favorites.borrow().len(), 1, "Blocked writes stay inert");
            ui.hide().unwrap();
        }
    }
}

pub(crate) fn result_row_position(ui: &AppWindow, label: &str) -> slint::LogicalPosition {
    try_result_row_position(ui, label).unwrap()
}

pub(crate) fn try_result_row_position(
    ui: &AppWindow,
    label: &str,
) -> Result<slint::LogicalPosition, String> {
    let find_row = |name: &str| {
        ElementHandle::find_by_accessible_label(ui, name)
            .find(|element| element.accessible_role() == Some(AccessibleRole::ListItem))
    };
    let row = find_row(label)
        .or_else(|| {
            let prefix = if ui.get_chinese() {
                "已播放："
            } else {
                "Played: "
            };
            find_row(&format!("{prefix}{label}"))
        })
        .ok_or_else(|| format!("Missing result row: {label}"))?;
    // The leading cell owns favorites. Use the content target of the displayed row.
    let hit = ["AppWindow::result-hit", "AppWindow::studio-result-hit"]
        .iter()
        .find_map(|id| row.query_descendants().match_id(*id).find_first())
        .ok_or_else(|| format!("Missing result content hit area: {label}"))?;
    let origin = hit.absolute_position();
    Ok(slint::LogicalPosition::new(
        origin.x + 8.0,
        origin.y + hit.size().height / 2.0,
    ))
}

pub(crate) fn click_label(ui: &AppWindow, label: &str) {
    let element = ElementHandle::find_by_accessible_label(ui, label)
        .next()
        .unwrap_or_else(|| panic!("Missing action: {label}"));
    let origin = element.absolute_position();
    let size = element.size();
    let position =
        slint::LogicalPosition::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0);
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: slint::platform::PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: slint::platform::PointerEventButton::Left,
    });
}

pub(super) fn click_at(ui: &AppWindow, position: slint::LogicalPosition) {
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: slint::platform::PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: slint::platform::PointerEventButton::Left,
    });
}

fn software_menu_bar(ui: &AppWindow) -> ElementHandle {
    // The compiler-generated MenuBarImpl wrapper has no debug type metadata;
    // its stock MenuBar child retains this source-qualified element id.
    ElementHandle::find_by_element_id(ui, "MenuBarImpl::base")
        .next()
        .expect("software menu bar")
}

fn menu_bar_entry(ui: &AppWindow, title: &str) -> ElementHandle {
    software_menu_bar(ui)
        .query_descendants()
        .match_type_name("MenuBarItem")
        .match_predicate({
            let title = title.to_owned();
            move |entry| {
                let title = title.clone();
                entry
                    .query_descendants()
                    .match_predicate(move |element| {
                        element
                            .accessible_label()
                            .is_some_and(|label| label == title)
                    })
                    .find_first()
                    .is_some()
            }
        })
        .find_first()
        .unwrap_or_else(|| panic!("Missing menu bar entry: {title}"))
}

fn menu_popup_position(ui: &AppWindow, title: &str) -> slint::LogicalPosition {
    let entry = menu_bar_entry(ui, title);
    let bar = software_menu_bar(ui);
    slint::LogicalPosition::new(
        entry.absolute_position().x,
        bar.absolute_position().y + bar.size().height,
    )
}

pub(crate) fn open_menu(ui: &AppWindow, title: &str) -> slint::LogicalPosition {
    let entry = menu_bar_entry(ui, title);
    let origin = entry.absolute_position();
    let size = entry.size();
    click_at(
        ui,
        slint::LogicalPosition::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0),
    );
    // The stock menu uses the complete bar height, independently of item padding.
    menu_popup_position(ui, title)
}

fn hover_menu(ui: &AppWindow, title: &str) {
    let entry = menu_bar_entry(ui, title);
    let (origin, size) = (entry.absolute_position(), entry.size());
    ui.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(
            origin.x + size.width / 2.0,
            origin.y + size.height / 2.0,
        ),
    });
}

fn open_menu_has_label(ui: &AppWindow, label: &str) -> bool {
    ElementHandle::find_by_element_type_name(ui, "MenuFrame").any(|frame| {
        let label = label.to_owned();
        frame
            .query_descendants()
            .match_predicate(move |element| {
                element
                    .accessible_label()
                    .is_some_and(|value| value == label)
            })
            .find_first()
            .is_some()
    })
}

fn click_menu_item(ui: &AppWindow, title: &str, label: &str) {
    let popup = open_menu(ui, title);
    let item = ElementHandle::find_by_accessible_label(ui, label)
        .next()
        .unwrap_or_else(|| panic!("Missing {title} menu item: {label}"));
    let origin = item.absolute_position();
    let size = item.size();
    click_at(
        ui,
        slint::LogicalPosition::new(
            popup.x + origin.x + size.width / 2.0,
            popup.y + origin.y + size.height / 2.0,
        ),
    );
}

// Fallback submenus open beside their entry; their items report popup-relative positions.
fn click_submenu_item(ui: &AppWindow, title: &str, submenu: &str, label: &str) {
    let popup = open_menu(ui, title);
    let parent_width = ElementHandle::find_by_element_type_name(ui, "MenuFrame")
        .next()
        .expect("open parent menu frame")
        .size()
        .width;
    let entry = ElementHandle::find_by_accessible_label(ui, submenu)
        .next()
        .unwrap_or_else(|| panic!("Missing {title} submenu: {submenu}"));
    let (origin, size) = (entry.absolute_position(), entry.size());
    click_at(
        ui,
        slint::LogicalPosition::new(
            popup.x + origin.x + size.width / 2.0,
            popup.y + origin.y + size.height / 2.0,
        ),
    );
    // The label is content-sized; Slint opens the submenu beside the full frame.
    let nested = slint::LogicalPosition::new(popup.x + parent_width, popup.y + origin.y);
    let item = ElementHandle::find_by_accessible_label(ui, label)
        .find(|item| item.absolute_position().x < origin.x + size.width / 2.0)
        .unwrap_or_else(|| panic!("Missing {submenu} item: {label}"));
    let (item_origin, item_size) = (item.absolute_position(), item.size());
    click_at(
        ui,
        slint::LogicalPosition::new(
            nested.x + item_origin.x + item_size.width / 2.0,
            nested.y + item_origin.y + item_size.height / 2.0,
        ),
    );
}

fn click_scan_item(ui: &AppWindow, label: &str) {
    let (library, scan) = if ui.get_chinese() {
        ("音效库", "扫描与索引")
    } else {
        ("Library", "Scan and index")
    };
    click_submenu_item(ui, library, scan, label);
}

#[test]
fn menu_hover_switches_only_during_an_open_session_in_all_themes() {
    i_slint_backend_testing::init_no_event_loop();
    for theme in audiolib_core::config::THEME_IDS {
        for chinese in [false, true] {
            let ui = AppWindow::new().unwrap();
            ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
            crate::theme::apply_theme(&ui, theme);
            ui.set_chinese(chinese);
            ui.show().unwrap();
            let (file, view, help, create, theme_label, shortcuts) = if chinese {
                (
                    "音效库",
                    "设置",
                    "帮助",
                    "音效库管理…",
                    "主题",
                    "快捷键与基本操作…",
                )
            } else {
                (
                    "Library",
                    "Settings",
                    "Help",
                    "Manage sound library…",
                    "Theme",
                    "Shortcuts and basics…",
                )
            };

            hover_menu(&ui, view);
            assert!(
                ElementHandle::find_by_element_type_name(&ui, "MenuFrame")
                    .next()
                    .is_none(),
                "hovering a closed menu must not open it: {theme}/{chinese}"
            );
            open_menu(&ui, file);
            assert!(open_menu_has_label(&ui, create));
            hover_menu(&ui, view);
            assert!(open_menu_has_label(&ui, theme_label));
            assert!(!open_menu_has_label(&ui, create));
            hover_menu(&ui, help);
            assert!(open_menu_has_label(&ui, shortcuts));
            assert!(!open_menu_has_label(&ui, theme_label));
            close_menu(&ui);

            hover_menu(&ui, file);
            assert!(
                ElementHandle::find_by_element_type_name(&ui, "MenuFrame")
                    .next()
                    .is_none(),
                "Escape ends hover switching"
            );
            open_menu(&ui, file);
            click_at(&ui, slint::LogicalPosition::new(1432.0, 450.0));
            hover_menu(&ui, view);
            assert!(
                ElementHandle::find_by_element_type_name(&ui, "MenuFrame")
                    .next()
                    .is_none(),
                "an outside click ends hover switching"
            );

            click_menu_item(&ui, help, shortcuts);
            assert!(ui.get_help_visible());
            assert!(
                ElementHandle::find_by_element_type_name(&ui, "MenuFrame")
                    .next()
                    .is_none(),
                "activating a command closes its menu"
            );
            send_keys(&ui, &[slint::platform::Key::Escape.into()]);
            assert!(!ui.get_help_visible());
            hover_menu(&ui, file);
            assert!(
                ElementHandle::find_by_element_type_name(&ui, "MenuFrame")
                    .next()
                    .is_none(),
                "a completed command does not leave hover switching armed"
            );
            ui.hide().unwrap();
        }
    }
}

#[test]
fn view_language_menu_dispatches_quick_switches_in_every_theme() {
    i_slint_backend_testing::init_no_event_loop();
    for theme in audiolib_core::config::THEME_IDS {
        for initial_chinese in [false, true] {
            let ui = AppWindow::new().unwrap();
            ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
            crate::theme::apply_theme(&ui, theme);
            ui.set_chinese(initial_chinese);
            let requests = Rc::new(RefCell::new(Vec::new()));
            let observed = requests.clone();
            let weak = ui.as_weak();
            ui.on_language_requested(move |chinese| {
                observed.borrow_mut().push(chinese);
                weak.upgrade().unwrap().set_chinese(chinese);
            });
            ui.show().unwrap();
            for chinese in [!initial_chinese, initial_chinese] {
                let (settings, language) = if ui.get_chinese() {
                    ("设置", "语言")
                } else {
                    ("Settings", "Language")
                };
                click_submenu_item(
                    &ui,
                    settings,
                    language,
                    if chinese { "简体中文" } else { "English" },
                );
                assert_eq!(ui.get_chinese(), chinese);
                assert_eq!(requests.borrow().last(), Some(&chinese));
                assert!(!ui.get_settings_visible());
                assert!(
                    ElementHandle::find_by_element_type_name(&ui, "MenuFrame")
                        .next()
                        .is_none()
                );
            }
            assert_eq!(&*requests.borrow(), &[!initial_chinese, initial_chinese]);
            let mode = Rc::new(RefCell::new(-1));
            let observed = mode.clone();
            ui.on_language_mode_requested(move |index| *observed.borrow_mut() = index);
            let (settings, language, follow) = if ui.get_chinese() {
                ("设置", "语言", "跟随系统")
            } else {
                ("Settings", "Language", "Follow system")
            };
            click_submenu_item(&ui, settings, language, follow);
            assert_eq!(*mode.borrow(), 0);
            ui.hide().unwrap();
        }
    }
}

#[test]
fn view_menu_file_status_and_sort_show_a_footer_reset() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    let searches = Rc::new(RefCell::new(0));
    let observed = searches.clone();
    ui.on_filter_requested(move || *observed.borrow_mut() += 1);
    ui.show().unwrap();
    click_submenu_item(&ui, "Search", "Show files: Present files", "Missing files");
    assert_eq!(ui.get_visibility_index(), 1);
    assert_eq!(*searches.borrow(), 1);
    // The footer keeps the menu-only scope visible and restores it in one click.
    click_label(&ui, "Show present files");
    assert_eq!(ui.get_visibility_index(), 0);
    assert_eq!(*searches.borrow(), 2);
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Show present files")
            .next()
            .is_none()
    );
    // Reselecting the active direction leaves it marked when the menu opens again.
    for (submenu, label, descending) in [
        ("Sort: Default", "○  Modified (newest first)", true),
        ("Sort: Modified ↓", "●  Modified (newest first)", true),
        ("Sort: Modified ↓", "○  Modified (oldest first)", false),
        ("Sort: Modified ↑", "●  Modified (oldest first)", false),
    ] {
        click_submenu_item(&ui, "Search", submenu, label);
        assert_eq!(
            (ui.get_sort_index(), ui.get_sort_descending()),
            (6, descending)
        );
    }
    click_label(&ui, "Restore default order");
    assert_eq!((ui.get_sort_index(), ui.get_sort_descending()), (0, false));
    click_submenu_item(&ui, "Search", "Sort: Default", "○  Modified (oldest first)");
    assert_eq!((ui.get_sort_index(), ui.get_sort_descending()), (6, false));
    assert_eq!(*searches.borrow(), 8);
    ui.hide().unwrap();
}

pub(crate) fn send_keys(ui: &AppWindow, keys: &[slint::SharedString]) {
    for key in keys {
        ui.window()
            .dispatch_event(WindowEvent::KeyPressed { text: key.clone() });
    }
    for key in keys.iter().rev() {
        ui.window()
            .dispatch_event(WindowEvent::KeyReleased { text: key.clone() });
    }
}

fn close_menu(ui: &AppWindow) {
    send_keys(ui, &[slint::platform::Key::Escape.into()]);
}

fn scroll_library_management(ui: &AppWindow, delta_y: f32) {
    let scroll = ElementHandle::find_by_element_id(ui, "AppWindow::library-scroll")
        .next()
        .expect("library management scroll area");
    let origin = scroll.absolute_position();
    let size = scroll.size();
    let position = slint::LogicalPosition::new(origin.x + size.width - 24.0, origin.y + 12.0);
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position,
        delta_x: 0.0,
        delta_y,
    });
}

#[test]
fn menu_bar_library_workflows_hide_technical_actions_in_both_languages() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
    let actions = Rc::new(RefCell::new(Vec::new()));
    let observed = actions.clone();
    ui.on_library_action(move |action| observed.borrow_mut().push(action));
    ui.show().unwrap();
    for (theme, chinese) in audiolib_core::config::THEME_IDS
        .into_iter()
        .flat_map(|theme| [false, true].map(|chinese| (theme, chinese)))
    {
        crate::theme::apply_theme(&ui, theme);
        ui.set_chinese(chinese);
        let titles = if chinese {
            ["音效库", "编辑", "检索", "试听", "视图", "设置", "帮助"]
        } else {
            [
                "Library", "Edit", "Search", "Audition", "View", "Settings", "Help",
            ]
        };
        for title in titles {
            let entry = menu_bar_entry(&ui, title);
            let origin = entry.absolute_position();
            let size = entry.size();
            assert!(origin.x >= 0.0 && origin.x + size.width <= 1080.0);
            assert!(origin.y >= 0.0 && origin.y + size.height <= 700.0);
            open_menu(&ui, title);
            close_menu(&ui);
        }
        let library = titles[0];
        let hidden_library_actions = if chinese {
            [
                "新建数据库…",
                "打开数据库…",
                "导入标注…",
                "JSONL…",
                "CSV…",
                "添加声音文件夹…",
                "数据源与音效库…",
                "数据源设置…",
                "备份当前数据库…",
                "从备份恢复…",
                "校验数据库 / FTS5",
                "优化数据库",
                "重建 FTS5 搜索索引",
            ]
        } else {
            [
                "Add sound folder…",
                "Data sources and library…",
                "Data source settings…",
                "New database…",
                "Open database…",
                "Import annotations…",
                "JSONL…",
                "CSV…",
                "Backup current database…",
                "Restore from backup…",
                "Check database / FTS5",
                "Optimize database",
                "Rebuild FTS5 search index",
            ]
        };
        open_menu(&ui, library);
        for label in hidden_library_actions {
            assert!(
                ElementHandle::find_by_accessible_label(&ui, label)
                    .next()
                    .is_none(),
                "Technical Library action must be hidden: {label}"
            );
        }
        close_menu(&ui);
        actions.borrow_mut().clear();
        click_menu_item(
            &ui,
            library,
            if chinese {
                "音效库管理…"
            } else {
                "Manage sound library…"
            },
        );
        assert_eq!(&*actions.borrow(), &[0]);
        assert!(ui.get_library_visible());
        ui.set_library_visible(false);
        for (label, kind) in if chinese {
            [("扫描历史…", 0), ("最近试听…", 1)]
        } else {
            [("Scan history…", 0), ("Recent auditions…", 1)]
        } {
            actions.borrow_mut().clear();
            if kind == 0 {
                click_scan_item(&ui, label);
            } else {
                click_menu_item(&ui, if chinese { "试听" } else { "Audition" }, label);
            }
            assert_eq!(&*actions.borrow(), &[0]);
            assert_eq!(ui.get_history_kind(), kind);
            assert!(ui.get_library_visible());
            ui.set_library_visible(false);
        }
    }
    ui.hide().unwrap();
}

#[test]
fn library_management_prioritizes_scanning_and_collapses_advanced_maintenance() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
        ui.set_chinese(chinese);
        let actions = Rc::new(RefCell::new(Vec::new()));
        let observed = actions.clone();
        ui.on_library_action(move |action| observed.borrow_mut().push(action));
        ui.show().unwrap();
        let manage = if chinese {
            "管理音效库"
        } else {
            "Manage library"
        };
        click_label(&ui, manage);
        assert!(ui.get_library_visible());
        assert_eq!(&*actions.borrow(), &[0]);
        let advanced = if chinese {
            "高级维护 ▸"
        } else {
            "Advanced maintenance ▸"
        };
        let expanded = if chinese {
            "高级维护 ▾"
        } else {
            "Advanced maintenance ▾"
        };
        let technical_actions = if chinese {
            [
                ("新建库…", 6),
                ("打开库…", 7),
                ("备份…", 1),
                ("恢复…", 2),
                ("校验 / FTS5", 3),
                ("优化", 4),
                ("重建搜索", 5),
                ("导出全库 JSONL…", 8),
                ("导出全库 CSV…", 9),
                ("导入标注…", 10),
            ]
        } else {
            [
                ("New…", 6),
                ("Open…", 7),
                ("Backup…", 1),
                ("Restore…", 2),
                ("Check / FTS5", 3),
                ("Optimize", 4),
                ("Rebuild FTS5", 5),
                ("Export all JSONL…", 8),
                ("Export all CSV…", 9),
                ("Import annotations…", 10),
            ]
        };
        for (label, _) in technical_actions {
            assert!(
                ElementHandle::find_by_accessible_label(&ui, label)
                    .next()
                    .is_none(),
                "Default management view exposes technical action: {label}"
            );
        }
        for label in if chinese {
            ["添加文件夹…", "增量扫描…", "全量扫描…"]
        } else {
            ["Add folder…", "Incremental scan…", "Full scan…"]
        } {
            let element = ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .expect(label);
            let origin = element.absolute_position();
            let size = element.size();
            assert!(
                origin.x >= 0.0 && origin.x + size.width <= 1080.0,
                "{label} is horizontally clipped"
            );
            assert!(
                origin.y >= 0.0 && origin.y + size.height <= 700.0,
                "{label} is vertically clipped"
            );
        }
        let remove_root = if chinese {
            "从库中移除此根目录…"
        } else {
            "Remove root from library…"
        };
        let remove = ElementHandle::find_by_accessible_label(&ui, remove_root)
            .next()
            .expect(remove_root);
        assert_eq!(
            remove.accessible_enabled(),
            Some(false),
            "Remove root stays disabled with an empty selection"
        );
        // Scan-roots list sits above repair; scroll so the maintenance action stays reachable.
        scroll_library_management(&ui, -400.0);
        let repair = if chinese {
            "修复文件引用"
        } else {
            "Repair file references"
        };
        ElementHandle::find_by_accessible_label(&ui, repair)
            .next()
            .expect(repair);
        scroll_library_management(&ui, -5000.0);
        click_label(&ui, advanced);
        scroll_library_management(&ui, -5000.0);
        actions.borrow_mut().clear();
        for (label, action) in technical_actions {
            click_label(&ui, label);
            assert_eq!(actions.borrow().last(), Some(&action), "{label}");
        }
        click_label(&ui, expanded);
        for (label, _) in technical_actions {
            assert!(
                ElementHandle::find_by_accessible_label(&ui, label)
                    .next()
                    .is_none(),
                "Collapsed maintenance retains action: {label}"
            );
        }
        scroll_library_management(&ui, 5000.0);
        for (label, mode) in if chinese {
            [("增量扫描…", 0), ("全量扫描…", 1)]
        } else {
            [("Incremental scan…", 0), ("Full scan…", 1)]
        } {
            click_label(&ui, label);
            assert!(!ui.get_library_visible());
            assert!(ui.get_import_visible());
            assert_eq!(ui.get_scan_mode(), mode);
            click_label(&ui, if chinese { "取消" } else { "Cancel" });
            assert!(!ui.get_import_visible());
            click_label(&ui, manage);
        }
        ui.hide().unwrap();
    }
}

#[test]
fn repair_references_shows_missing_files_across_the_library_in_both_languages() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
        ui.set_chinese(chinese);
        let searches = Rc::new(RefCell::new(Vec::new()));
        let observed = searches.clone();
        let weak = ui.as_weak();
        ui.on_all_library_requested(move || {
            let ui = weak.upgrade().unwrap();
            // The controller clears the folder scope before publishing the search.
            ui.set_selected_folder(-1);
            ui.set_selected_folder_path("".into());
            observed.borrow_mut().push((
                ui.get_query().to_string(),
                ui.get_visibility_index(),
                ui.get_favorites_only(),
            ));
        });
        ui.show().unwrap();
        for from_panel in [false, true] {
            ui.set_query("aircraft".into());
            ui.set_favorites_only(true);
            ui.set_selected_folder(4);
            ui.set_selected_folder_path("D:\\Sounds\\Aircraft".into());
            ui.set_sample_filter(4);
            ui.set_bit_filter(2);
            ui.set_channel_filter(1);
            ui.set_tagged_only(true);
            ui.set_tag_filter("engine".into());
            ui.set_color_filter("#ff0000".into());
            ui.set_duration_min("2".into());
            ui.set_duration_max("4".into());
            ui.set_visibility_index(0);
            ui.set_inspector_visible(false);
            if from_panel {
                click_label(
                    &ui,
                    if chinese {
                        "管理音效库"
                    } else {
                        "Manage library"
                    },
                );
                let repair = if chinese {
                    "修复文件引用"
                } else {
                    "Repair file references"
                };
                // Library settings can exceed a compact window's viewport.
                // Bring the real action into view before exercising its pointer path.
                let scroll = ElementHandle::find_by_element_id(&ui, "AppWindow::library-scroll")
                    .next()
                    .expect("library settings scroll view");
                for _ in 0..8 {
                    if has_label(&ui, repair) {
                        break;
                    }
                    scroll_library_management(&ui, -scroll.size().height * 0.6);
                }
                let action = ElementHandle::find_by_accessible_label(&ui, repair)
                    .next()
                    .expect("repair references action is reachable by scrolling");
                let top = scroll.absolute_position().y + 4.0;
                let bottom = scroll.absolute_position().y + scroll.size().height - 4.0;
                let action_top = action.absolute_position().y;
                let action_bottom = action_top + action.size().height;
                if action_top < top {
                    scroll.scroll(0.0, top - action_top);
                } else if action_bottom > bottom {
                    scroll.scroll(0.0, bottom - action_bottom);
                }
                click_label(&ui, repair);
            } else {
                click_menu_item(
                    &ui,
                    if chinese { "音效库" } else { "Library" },
                    if chinese {
                        "查看缺失文件 / 修复引用"
                    } else {
                        "Missing files / repair references"
                    },
                );
            }
            assert!(!ui.get_library_visible());
            assert!(ui.get_inspector_visible());
            assert!(ui.get_query().is_empty());
            assert!(!ui.get_favorites_only());
            assert_eq!(ui.get_visibility_index(), 1);
            assert_eq!(ui.get_selected_folder(), -1);
            assert!(ui.get_selected_folder_path().is_empty());
            assert_eq!(
                (
                    ui.get_sample_filter(),
                    ui.get_bit_filter(),
                    ui.get_channel_filter()
                ),
                (0, 0, 0)
            );
            assert!(!ui.get_tagged_only());
            assert!(ui.get_tag_filter().is_empty());
            assert!(ui.get_color_filter().is_empty());
            assert!(ui.get_duration_min().is_empty());
            assert!(ui.get_duration_max().is_empty());
            assert_eq!(
                searches.borrow().last(),
                Some(&(String::new(), 1, false)),
                "Search must see the missing-file scope after old filters are cleared"
            );
        }
        assert_eq!(searches.borrow().len(), 2);
        ui.hide().unwrap();
    }
}

#[test]
fn folder_menu_modal_focus_keeps_path_input_and_tabs_out_of_background_metadata() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
        ui.set_chinese(chinese);
        ui.set_has_selection(true);
        ui.set_selected_id("42".into());
        ui.set_edit_tags("original".into());
        let edits = Rc::new(RefCell::new(0));
        let observed = edits.clone();
        ui.on_metadata_edited(move || *observed.borrow_mut() += 1);
        let scans = Rc::new(RefCell::new(Vec::new()));
        let observed = scans.clone();
        ui.on_scan_requested(move |path| observed.borrow_mut().push(path.to_string()));
        ui.show().unwrap();
        let tags = if chinese {
            "标签 · 逗号分隔"
        } else {
            "Tags, comma separated"
        };
        click_label(&ui, tags);
        send_keys(&ui, &["x".into()]);
        let draft = ui.get_edit_tags();
        assert_ne!(draft, "original", "Calibrate the background editor focus");
        assert_eq!(*edits.borrow(), 1);
        ui.set_metadata_dirty(false);
        click_scan_item(
            &ui,
            if chinese {
                "增量扫描文件夹…"
            } else {
                "Incremental folder scan…"
            },
        );
        assert!(ui.get_import_visible());
        // Even before the post-popup focus handoff, the former editor cannot edit.
        send_keys(&ui, &["blocked".into()]);
        assert_eq!(ui.get_edit_tags(), draft);
        assert_eq!(*edits.borrow(), 1);
        assert!(!ui.get_metadata_dirty());
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
        send_keys(&ui, &["N:\\New Sounds\\测试".into()]);
        assert_eq!(ui.get_scan_path(), "N:\\New Sounds\\测试");
        assert_eq!(ui.get_edit_tags(), draft);
        assert_eq!(*edits.borrow(), 1);
        assert!(!ui.get_metadata_dirty());
        send_keys(&ui, &[slint::platform::Key::Return.into()]);
        assert_eq!(&*scans.borrow(), &["N:\\New Sounds\\测试"]);
        // Both directions cycle the six scan controls and return to the path.
        for keys in [
            vec![slint::platform::Key::Tab.into()],
            vec![
                slint::platform::Key::Shift.into(),
                slint::platform::Key::Tab.into(),
            ],
        ] {
            for _ in 0..6 {
                send_keys(&ui, &keys);
            }
            send_keys(&ui, &["z".into()]);
            assert_eq!(ui.get_edit_tags(), draft);
            assert_eq!(*edits.borrow(), 1);
        }
        assert_eq!(ui.get_scan_path(), "N:\\New Sounds\\测试zz");
        send_keys(&ui, &[slint::platform::Key::Escape.into()]);
        assert!(!ui.get_import_visible());
        // With an empty path, reverse traversal must skip disabled Start to Cancel.
        click_scan_item(
            &ui,
            if chinese {
                "增量扫描文件夹…"
            } else {
                "Incremental folder scan…"
            },
        );
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
        send_keys(
            &ui,
            &[
                slint::platform::Key::Shift.into(),
                slint::platform::Key::Tab.into(),
            ],
        );
        send_keys(&ui, &[slint::platform::Key::Return.into()]);
        assert!(
            !ui.get_import_visible(),
            "Reverse Tab reaches Cancel for an empty path"
        );
        assert_eq!(*edits.borrow(), 1);
        ui.hide().unwrap();
    }
}

#[test]
fn library_menu_modal_blocks_background_audition_and_wraps_dynamic_keyboard_controls() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
        ui.set_chinese(chinese);
        ui.set_rows(ModelRc::new(VecModel::from(vec![AudioRow {
            id: "42".into(),
            name: "Modal focus.wav".into(),
            ..Default::default()
        }])));
        ui.set_selected_row(0);
        ui.set_has_selection(true);
        ui.set_selected_id("42".into());
        ui.set_audio_ready(true);
        ui.set_edit_tags("original".into());
        let calls = Rc::new(RefCell::new(Vec::new()));
        let observed = calls.clone();
        ui.on_selection_step_requested(move |step| {
            observed.borrow_mut().push(format!("step {step}"))
        });
        let observed = calls.clone();
        ui.on_audition_requested(move |index| {
            observed.borrow_mut().push(format!("audition {index}"))
        });
        let observed = calls.clone();
        ui.on_play_requested(move || observed.borrow_mut().push("play".into()));
        let observed = calls.clone();
        ui.on_metadata_edited(move || observed.borrow_mut().push("Metadata".into()));
        ui.show().unwrap();
        click_label(&ui, "Modal focus.wav");
        send_keys(&ui, &[slint::platform::Key::DownArrow.into()]);
        assert_eq!(&*calls.borrow(), &["step 1"]);
        calls.borrow_mut().clear();
        let menu = if chinese { "音效库" } else { "Library" };
        let manage = if chinese {
            "音效库管理…"
        } else {
            "Manage sound library…"
        };
        click_menu_item(&ui, menu, manage);
        assert!(ui.get_library_visible());
        send_keys(&ui, &[slint::platform::Key::Return.into()]);
        assert!(
            calls.borrow().is_empty(),
            "Immediate Return cannot audition the background list"
        );
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
        send_keys(&ui, &[slint::platform::Key::Return.into()]);
        assert!(
            !ui.get_library_visible(),
            "Initial modal focus reaches Close"
        );
        assert!(calls.borrow().is_empty());
        click_menu_item(&ui, menu, manage);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
        send_keys(
            &ui,
            &[
                slint::platform::Key::Shift.into(),
                slint::platform::Key::Tab.into(),
            ],
        );
        send_keys(&ui, &[slint::platform::Key::Return.into()]);
        assert!(
            ui.get_advanced_maintenance_visible(),
            "Reverse Tab reaches the last collapsed library control"
        );
        // The expanded maintenance report is the final focusable child; returning
        // forward from there must wrap to Close instead of the background.
        click_label(&ui, if chinese { "关闭" } else { "Close" });
        assert!(!ui.get_library_visible());
        click_menu_item(&ui, menu, manage);
        ui.set_advanced_maintenance_visible(true);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
        send_keys(
            &ui,
            &[
                slint::platform::Key::Shift.into(),
                slint::platform::Key::Tab.into(),
            ],
        );
        send_keys(&ui, &["background must stay unchanged".into()]);
        assert_eq!(ui.get_edit_tags(), "original");
        assert!(calls.borrow().is_empty());
        send_keys(&ui, &[slint::platform::Key::Tab.into()]);
        send_keys(&ui, &[slint::platform::Key::Return.into()]);
        assert!(
            !ui.get_library_visible(),
            "Expanded maintenance reverse/forward traversal wraps to Close"
        );
        assert!(calls.borrow().is_empty());
        click_menu_item(&ui, menu, manage);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
        send_keys(&ui, &[slint::platform::Key::Escape.into()]);
        assert!(!ui.get_library_visible());
        send_keys(&ui, &[slint::platform::Key::Return.into()]);
        assert_eq!(
            &*calls.borrow(),
            &["audition 0"],
            "Closing the modal restores list keyboard control"
        );
        ui.hide().unwrap();
    }
}

#[test]
fn pending_scan_dialog_guards_inputs_and_cancels_with_button_or_escape() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        for escape in [false, true] {
            let ui = AppWindow::new().unwrap();
            ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
            ui.set_chinese(chinese);
            let scans = Rc::new(RefCell::new(0));
            let observed = scans.clone();
            let weak = ui.as_weak();
            ui.on_scan_requested(move |_| {
                *observed.borrow_mut() += 1;
                let ui = weak.upgrade().unwrap();
                ui.set_scanning(true);
                ui.set_scan_validating(true);
            });
            let cancels = Rc::new(RefCell::new(0));
            let observed = cancels.clone();
            ui.on_scan_cancel_requested(move || *observed.borrow_mut() += 1);
            let browses = Rc::new(RefCell::new(0));
            let observed = browses.clone();
            ui.on_scan_browse_requested(move || *observed.borrow_mut() += 1);
            ui.show().unwrap();
            click_scan_item(
                &ui,
                if chinese {
                    "增量扫描文件夹…"
                } else {
                    "Incremental folder scan…"
                },
            );
            ui.set_scan_path("\\\\server\\Sounds".into());
            click_label(
                &ui,
                if chinese {
                    "开始扫描"
                } else {
                    "Start scan"
                },
            );
            assert!(ui.get_scan_validating());
            assert!(ui.get_scanning());
            assert!(ui.get_import_visible());
            click_label(
                &ui,
                if chinese {
                    "正在检查…"
                } else {
                    "Checking…"
                },
            );
            click_label(
                &ui,
                if chinese {
                    "选择文件夹…"
                } else {
                    "Browse folders…"
                },
            );
            click_label(
                &ui,
                if chinese {
                    "全量扫描 · 重新检查"
                } else {
                    "Full scan · recheck folder"
                },
            );
            assert_eq!(*scans.borrow(), 1);
            assert_eq!(*browses.borrow(), 0);
            assert_eq!(ui.get_scan_mode(), 0);
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
            if escape {
                send_keys(&ui, &[slint::platform::Key::Escape.into()]);
            } else {
                send_keys(&ui, &[slint::platform::Key::Return.into()]);
            }
            assert_eq!(*cancels.borrow(), 1);
            assert!(!ui.get_import_visible());
            assert!(
                ui.get_scanning(),
                "UI remains busy until controller drains path validation"
            );
            assert!(ui.get_scan_validating());
            ui.hide().unwrap();
        }
    }
}

#[test]
fn nested_library_confirmation_keeps_cancel_and_continue_keyboard_reachable() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
        ui.set_chinese(chinese);
        let confirmed = Rc::new(RefCell::new(Vec::new()));
        let observed = confirmed.clone();
        let weak = ui.as_weak();
        ui.on_confirmation_requested(move |accepted| {
            observed.borrow_mut().push(accepted);
            weak.upgrade().unwrap().set_confirmation_visible(false);
        });
        ui.show().unwrap();
        click_menu_item(
            &ui,
            if chinese { "音效库" } else { "Library" },
            if chinese {
                "音效库管理…"
            } else {
                "Manage sound library…"
            },
        );
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
        for (keys, expected) in [
            (vec![], false),
            (vec![slint::platform::Key::Tab.into()], true),
            (
                vec![
                    slint::platform::Key::Shift.into(),
                    slint::platform::Key::Tab.into(),
                ],
                true,
            ),
        ] {
            ui.set_confirmation_visible(true);
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
            send_keys(&ui, &keys);
            send_keys(&ui, &[slint::platform::Key::Return.into()]);
            assert_eq!(confirmed.borrow().last(), Some(&expected));
            assert!(!ui.get_confirmation_visible());
            assert!(
                ui.get_library_visible(),
                "Nested confirmation keeps the library panel open"
            );
        }
        ui.set_confirmation_visible(true);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
        send_keys(&ui, &[slint::platform::Key::Escape.into()]);
        assert_eq!(confirmed.borrow().last(), Some(&false));
        assert!(!ui.get_confirmation_visible());
        assert!(ui.get_library_visible());
        ui.hide().unwrap();
    }
}

#[test]
fn folder_scan_dialog_browses_preserves_cancelled_draft_and_guards_submission() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
        ui.set_chinese(chinese);
        let browses = Rc::new(RefCell::new(0));
        let observed = browses.clone();
        ui.on_scan_browse_requested(move || *observed.borrow_mut() += 1);
        let scans = Rc::new(RefCell::new(Vec::new()));
        let observed = scans.clone();
        let weak = ui.as_weak();
        ui.on_scan_requested(move |path| {
            let ui = weak.upgrade().unwrap();
            if path == "D:\\Missing" {
                ui.set_scan_error("Choose an existing folder".into());
                return;
            }
            observed
                .borrow_mut()
                .push((path.to_string(), ui.get_scan_mode()));
            // Successful controller validation closes the scan dialog.
            ui.set_import_visible(false);
        });
        ui.show().unwrap();
        click_scan_item(
            &ui,
            if chinese {
                "增量扫描文件夹…"
            } else {
                "Incremental folder scan…"
            },
        );
        let browse = if chinese {
            "选择文件夹…"
        } else {
            "Browse folders…"
        };
        let start = if chinese {
            "开始扫描"
        } else {
            "Start scan"
        };
        let cancel = if chinese { "取消" } else { "Cancel" };
        let path_input = if chinese {
            "音效文件夹路径"
        } else {
            "Sound folder path"
        };
        click_label(&ui, start);
        assert!(
            scans.borrow().is_empty(),
            "An empty folder must not start a scan"
        );
        assert!(ui.get_import_visible());
        click_label(&ui, path_input);
        send_keys(&ui, &[slint::platform::Key::Return.into()]);
        assert!(
            scans.borrow().is_empty(),
            "Enter must also reject an empty folder"
        );
        click_label(&ui, browse);
        assert_eq!(*browses.borrow(), 1);
        let incremental = if chinese {
            "增量扫描 · 日常更新"
        } else {
            "Incremental · daily update"
        };
        let full = if chinese {
            "全量扫描 · 重新检查"
        } else {
            "Full scan · recheck folder"
        };
        click_label(&ui, full);
        assert_eq!(ui.get_scan_mode(), 1);
        click_label(&ui, incremental);
        assert_eq!(ui.get_scan_mode(), 0);
        click_label(&ui, full);
        ui.set_scan_browse_busy(true);
        click_label(
            &ui,
            if chinese {
                "正在选择…"
            } else {
                "Choosing…"
            },
        );
        assert_eq!(
            *browses.borrow(),
            1,
            "Repeated folder browse must be blocked"
        );
        click_label(&ui, incremental);
        assert_eq!(
            ui.get_scan_mode(),
            1,
            "The mode must not change during folder browsing"
        );
        ui.set_scan_path("D:\\Sounds\\Aircraft".into());
        click_label(&ui, start);
        assert!(
            scans.borrow().is_empty(),
            "Folder browsing must finish before scan submission"
        );
        ui.set_scan_browse_busy(false);
        ui.set_scan_path("D:\\Missing".into());
        click_label(&ui, start);
        assert!(
            ui.get_import_visible(),
            "Rejected folders keep the dialog open for correction"
        );
        assert!(
            ElementHandle::find_by_accessible_label(&ui, "Choose an existing folder")
                .next()
                .is_some()
        );
        ui.set_scan_path("D:\\Sounds\\Aircraft".into());
        click_label(&ui, cancel);
        assert!(!ui.get_import_visible());
        assert_eq!(
            ui.get_scan_path(),
            "D:\\Sounds\\Aircraft",
            "Cancellation preserves the path draft"
        );
        assert!(scans.borrow().is_empty());
        click_scan_item(
            &ui,
            if chinese {
                "全量扫描文件夹…"
            } else {
                "Full folder rescan…"
            },
        );
        ui.set_scan_path("D:\\Sounds\\Aircraft".into());
        click_label(&ui, path_input);
        ui.set_scanning(true);
        send_keys(&ui, &[slint::platform::Key::Return.into()]);
        assert!(
            scans.borrow().is_empty(),
            "Enter must respect an active scan"
        );
        click_label(&ui, start);
        assert!(
            scans.borrow().is_empty(),
            "A scan already in progress blocks another scan"
        );
        ui.set_scanning(false);
        ui.set_scan_error("".into());
        click_label(&ui, start);
        assert_eq!(&*scans.borrow(), &[("D:\\Sounds\\Aircraft".into(), 1)]);
        assert!(!ui.get_import_visible());
        ui.hide().unwrap();
    }
}

#[test]
fn menu_bar_record_actions_use_displayed_id_and_current_folder_path() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_has_selection(true);
    ui.set_selected_id("42".into());
    ui.set_selected_folder_id("45".into());
    ui.set_selected_folder_path("D:\\Sounds\\Aircraft".into());
    // The result page may refresh while the inspector still displays record 42.
    ui.set_rows(ModelRc::new(VecModel::from(vec![AudioRow {
        id: "99".into(),
        name: "New result.wav".into(),
        ..Default::default()
    }])));
    ui.set_selected_row(0);
    let files = Rc::new(RefCell::new(Vec::new()));
    let observed = files.clone();
    ui.on_file_action_requested(move |id, action| {
        observed.borrow_mut().push((id.to_string(), action));
    });
    let folders = Rc::new(RefCell::new(Vec::new()));
    let observed = folders.clone();
    ui.on_folder_action_requested(move |id, path, action| {
        assert_eq!(id.as_str(), "45");
        observed.borrow_mut().push((path.to_string(), action));
    });
    let library = Rc::new(RefCell::new(Vec::new()));
    let observed = library.clone();
    ui.on_library_action(move |action| observed.borrow_mut().push(action));
    ui.show().unwrap();
    for (label, action) in [
        ("Add to favorites", 5),
        ("Reveal in Explorer", 2),
        ("Repair selected file reference…", 20),
    ] {
        click_menu_item(&ui, "Edit", label);
        assert_eq!(files.borrow().last(), Some(&("42".to_owned(), action)));
    }
    click_submenu_item(
        &ui,
        "Edit",
        "Remove from library",
        "Remove selected sound (keep source files)…",
    );
    assert_eq!(files.borrow().last(), Some(&("42".to_owned(), 21)));
    click_submenu_item(
        &ui,
        "Edit",
        "Remove from library",
        "Remove current folder (keep source files)…",
    );
    assert_eq!(&*folders.borrow(), &[("D:\\Sounds\\Aircraft".into(), 1)]);
    ui.set_checked_count(2);
    ui.set_remote_writes_blocked(true);
    click_menu_item(&ui, "Edit", "Batch edit checked (2)…");
    assert!(!ui.get_batch_visible());
    close_menu(&ui);
    ui.set_remote_writes_blocked(false);
    click_menu_item(&ui, "Edit", "Batch edit checked (2)…");
    assert!(ui.get_batch_visible());
    ui.set_batch_visible(false);
    click_submenu_item(
        &ui,
        "Edit",
        "Remove from library",
        "Remove checked (2) (keep source files)…",
    );
    assert_eq!(&*library.borrow(), &[11]);

    ui.set_has_selection(false);
    ui.set_checked_count(0);
    ui.set_selected_folder_path("".into());
    click_menu_item(&ui, "Edit", "Batch edit checked…");
    assert!(!ui.get_batch_visible());
    close_menu(&ui);
    let file_count = files.borrow().len();
    for label in [
        "Remove selected sound (keep source files)…",
        "Remove checked (keep source files)…",
        "Remove current folder (keep source files)…",
    ] {
        click_submenu_item(&ui, "Edit", "Remove from library", label);
        close_menu(&ui);
    }
    assert_eq!(files.borrow().len(), file_count);
    assert_eq!(folders.borrow().len(), 1);
    assert_eq!(&*library.borrow(), &[11]);
    ui.hide().unwrap();
}

#[test]
fn menu_bar_scan_modes_and_active_scan_guards_preserve_current_folder() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_selected_folder_path("D:\\Sounds\\Aircraft".into());
    let scans = Rc::new(RefCell::new(Vec::new()));
    let observed = scans.clone();
    let weak = ui.as_weak();
    ui.on_scan_requested(move |path| {
        let ui = weak.upgrade().unwrap();
        observed
            .borrow_mut()
            .push((path.to_string(), ui.get_scan_mode()));
        ui.set_import_visible(false);
    });
    let cancels = Rc::new(RefCell::new(0));
    let observed = cancels.clone();
    ui.on_scan_cancel_requested(move || *observed.borrow_mut() += 1);
    ui.show().unwrap();
    click_scan_item(&ui, "Full folder rescan…");
    assert!(ui.get_import_visible());
    assert_eq!(ui.get_scan_mode(), 1);
    ui.set_import_visible(false);
    click_scan_item(&ui, "Incremental folder scan…");
    assert!(ui.get_import_visible());
    assert_eq!(ui.get_scan_mode(), 0);
    ui.set_import_visible(false);
    click_scan_item(&ui, "Full rescan of current folder");
    assert!(ui.get_import_visible());
    assert_eq!(ui.get_scan_path(), "D:\\Sounds\\Aircraft");
    assert_eq!(ui.get_scan_mode(), 1);
    assert!(
        scans.borrow().is_empty(),
        "Choosing a folder action must wait for scan confirmation"
    );
    click_label(&ui, "Start scan");
    assert!(!ui.get_import_visible());
    click_scan_item(&ui, "Incremental scan of current folder");
    assert!(ui.get_import_visible());
    assert_eq!(ui.get_scan_path(), "D:\\Sounds\\Aircraft");
    assert_eq!(ui.get_scan_mode(), 0);
    click_label(&ui, "Start scan");
    assert_eq!(
        &*scans.borrow(),
        &[
            ("D:\\Sounds\\Aircraft".into(), 1),
            ("D:\\Sounds\\Aircraft".into(), 0)
        ]
    );
    click_scan_item(&ui, "Cancel current scan");
    assert_eq!(*cancels.borrow(), 0);
    close_menu(&ui);
    ui.set_scanning(true);
    for label in [
        "Incremental folder scan…",
        "Full folder rescan…",
        "Full rescan of current folder",
    ] {
        click_scan_item(&ui, label);
        assert!(!ui.get_import_visible());
        close_menu(&ui);
    }
    assert_eq!(scans.borrow().len(), 2);
    click_scan_item(&ui, "Cancel current scan");
    assert_eq!(*cancels.borrow(), 1);
    ui.hide().unwrap();
}

#[test]
fn menu_bar_playback_view_and_help_preserve_selection_and_modal_guards() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_has_selection(false);
    ui.set_selected_id("42".into());
    ui.set_selected_missing(false);
    // Selecting a missing file clears readiness, while a previous source may still play.
    ui.set_audio_ready(false);
    ui.set_playing(true);
    ui.set_play_duration(20.0);
    let transport = Rc::new(RefCell::new(Vec::new()));
    let observed = transport.clone();
    ui.on_start_requested(move || observed.borrow_mut().push("play"));
    let observed = transport.clone();
    ui.on_pause_requested(move || observed.borrow_mut().push("pause"));
    let observed = transport.clone();
    ui.on_stop_requested(move || observed.borrow_mut().push("stop"));
    let files = Rc::new(RefCell::new(Vec::new()));
    let observed = files.clone();
    ui.on_file_action_requested(move |id, action| {
        observed.borrow_mut().push((id.to_string(), action));
    });
    ui.show().unwrap();
    click_menu_item(&ui, "Audition", "Audition selected sound");
    close_menu(&ui);
    assert!(files.borrow().is_empty());
    ui.set_has_selection(true);
    ui.set_selected_missing(true);
    for label in ["Audition selected sound", "Play"] {
        click_menu_item(&ui, "Audition", label);
        close_menu(&ui);
    }
    assert!(files.borrow().is_empty());
    assert!(transport.borrow().is_empty());
    click_menu_item(&ui, "Audition", "Pause");
    click_menu_item(&ui, "Audition", "Stop");
    assert_eq!(&*transport.borrow(), &["pause", "stop"]);

    ui.set_playing(false);
    ui.set_play_duration(0.0);
    for label in ["Pause", "Stop"] {
        click_menu_item(&ui, "Audition", label);
        close_menu(&ui);
    }
    assert_eq!(&*transport.borrow(), &["pause", "stop"]);
    ui.set_selected_missing(false);
    click_menu_item(&ui, "Audition", "Audition selected sound");
    assert_eq!(&*files.borrow(), &[("42".into(), 0)]);
    ui.set_audio_ready(true);
    click_menu_item(&ui, "Audition", "Play");
    assert_eq!(&*transport.borrow(), &["pause", "stop", "play"]);

    let inspector = ui.get_inspector_visible();
    click_menu_item(&ui, "View", "Side panel (filters / details)");
    assert_eq!(ui.get_inspector_visible(), !inspector);
    click_menu_item(&ui, "View", "Side panel (filters / details)");
    assert_eq!(ui.get_inspector_visible(), inspector);
    // The page items open the sidebar on their page; the side panel item keeps the page.
    ui.set_inspector_visible(false);
    click_menu_item(&ui, "View", "Show filters");
    assert!(ui.get_inspector_visible() && ui.get_filters_visible());
    click_menu_item(&ui, "View", "Side panel (filters / details)");
    click_menu_item(&ui, "View", "Side panel (filters / details)");
    assert!(ui.get_inspector_visible() && ui.get_filters_visible());
    click_menu_item(&ui, "View", "Show sound details");
    assert!(ui.get_inspector_visible() && !ui.get_filters_visible());
    ui.set_inspector_visible(inspector);
    let libraries = Rc::new(RefCell::new(Vec::new()));
    let observed = libraries.clone();
    ui.on_library_action(move |action| observed.borrow_mut().push(action));
    click_menu_item(&ui, "Help", "Shortcuts and basics…");
    assert!(ui.get_help_visible());
    let library_menu = menu_bar_entry(&ui, "Library");
    let (origin, size) = (library_menu.absolute_position(), library_menu.size());
    click_at(
        &ui,
        slint::LogicalPosition::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0),
    );
    assert!(libraries.borrow().is_empty());
    assert!(!ui.get_library_visible());
    assert!(ui.get_help_visible());
    close_menu(&ui);
    ui.set_help_visible(false);
    click_menu_item(&ui, "Help", "About AudioLib Explorer");
    assert!(ui.get_about_visible());
    ui.hide().unwrap();
}

#[test]
fn menu_bar_shortcuts_dispatch_once_and_respect_all_modal_guards() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_has_selection(true);
    ui.set_metadata_dirty(true);
    let actions = Rc::new(RefCell::new(Vec::new()));
    let observed = actions.clone();
    ui.on_library_action(move |action| observed.borrow_mut().push(action));
    let saves = Rc::new(RefCell::new(0));
    let observed = saves.clone();
    ui.on_save_metadata_requested(move || *observed.borrow_mut() += 1);
    let exits = Rc::new(RefCell::new(0));
    let observed = exits.clone();
    ui.on_exit_requested(move || *observed.borrow_mut() += 1);
    let refreshes = Rc::new(RefCell::new(0));
    let observed = refreshes.clone();
    ui.on_refresh_requested(move || *observed.borrow_mut() += 1);
    ui.show().unwrap();
    for key in ["n", "o"] {
        send_keys(&ui, &[slint::platform::Key::Control.into(), key.into()]);
        assert!(actions.borrow().is_empty());
        assert!(!ui.get_library_visible());
    }
    send_keys(&ui, &[slint::platform::Key::Control.into(), "d".into()]);
    assert_eq!(&*actions.borrow(), &[0]);
    assert!(ui.get_library_visible());
    ui.set_library_visible(false);
    ui.set_scan_path("D:\\Old draft".into());
    send_keys(
        &ui,
        &[
            slint::platform::Key::Control.into(),
            slint::platform::Key::Shift.into(),
            "i".into(),
        ],
    );
    assert!(ui.get_import_visible());
    assert!(
        ui.get_scan_path().is_empty(),
        "Add folder shortcut starts a fresh folder choice"
    );
    assert_eq!(ui.get_scan_mode(), 0);
    ui.set_import_visible(false);
    send_keys(&ui, &[slint::platform::Key::Control.into(), "s".into()]);
    assert_eq!(*saves.borrow(), 1);
    let inspector = ui.get_inspector_visible();
    send_keys(&ui, &[slint::platform::Key::Control.into(), "i".into()]);
    assert_eq!(ui.get_inspector_visible(), !inspector);
    send_keys(&ui, &[slint::platform::Key::F5.into()]);
    assert_eq!(*refreshes.borrow(), 1);
    send_keys(&ui, &[slint::platform::Key::Control.into(), "q".into()]);
    assert_eq!(*exits.borrow(), 1);

    let modal_setters: [fn(&AppWindow, bool); 12] = [
        AppWindow::set_library_visible,
        AppWindow::set_confirmation_visible,
        AppWindow::set_batch_visible,
        AppWindow::set_import_visible,
        AppWindow::set_settings_visible,
        AppWindow::set_peaks_visible,
        AppWindow::set_about_visible,
        AppWindow::set_help_visible,
        AppWindow::set_debug_visible,
        AppWindow::set_update_visible,
        AppWindow::set_library_busy,
        AppWindow::set_closing,
    ];
    for (index, set_modal) in modal_setters.into_iter().enumerate() {
        set_modal(&ui, true);
        let settings_were_open = ui.get_settings_visible();
        for key in ["d", "s", "q", "i", ","] {
            send_keys(&ui, &[slint::platform::Key::Control.into(), key.into()]);
        }
        send_keys(&ui, &[slint::platform::Key::F5.into()]);
        assert_eq!(actions.borrow().len(), 1, "Guard {index}");
        assert_eq!(*saves.borrow(), 1, "Guard {index}");
        assert_eq!(*exits.borrow(), 1, "Guard {index}");
        assert_eq!(*refreshes.borrow(), 1, "Guard {index}");
        assert_eq!(ui.get_inspector_visible(), !inspector, "Guard {index}");
        assert_eq!(
            ui.get_settings_visible(),
            settings_were_open,
            "Guard {index}"
        );
        set_modal(&ui, false);
    }
    ui.set_has_selection(false);
    send_keys(&ui, &[slint::platform::Key::Control.into(), "s".into()]);
    assert_eq!(*saves.borrow(), 1);
    ui.hide().unwrap();
}

#[test]
fn help_modal_blocks_result_keys_and_context_menu_in_both_languages() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
        ui.set_chinese(chinese);
        ui.set_rows(ModelRc::new(VecModel::from(vec![AudioRow {
            id: "42".into(),
            name: "Help focus.wav".into(),
            ..Default::default()
        }])));
        ui.set_selected_row(0);
        ui.set_has_selection(true);
        ui.set_selected_id("42".into());
        ui.set_audio_ready(true);
        let actions = Rc::new(RefCell::new(Vec::new()));
        let observed = actions.clone();
        ui.on_selection_step_requested(move |step| {
            observed.borrow_mut().push(format!("step {step}"));
        });
        let observed = actions.clone();
        ui.on_audition_requested(move |index| {
            observed.borrow_mut().push(format!("audition {index}"));
        });
        let observed = actions.clone();
        ui.on_play_requested(move || observed.borrow_mut().push("play".to_string()));
        let observed = actions.clone();
        ui.on_file_action_requested(move |id, action| {
            observed.borrow_mut().push(format!("file {id}/{action}"));
        });
        ui.show().unwrap();
        click_label(&ui, "Help focus.wav");
        send_keys(&ui, &[slint::platform::Key::DownArrow.into()]);
        assert_eq!(&*actions.borrow(), &["step 1"]);
        actions.borrow_mut().clear();
        for keys in [
            vec![slint::platform::Key::DownArrow.into()],
            vec![slint::platform::Key::UpArrow.into()],
            vec![slint::platform::Key::Return.into()],
            vec![" ".into()],
            vec![slint::platform::Key::Menu.into()],
            vec![
                slint::platform::Key::Shift.into(),
                slint::platform::Key::F10.into(),
            ],
        ] {
            // Each case reacquires list focus with a single click, not the
            // double-click audition that frozen test time would otherwise make.
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(500));
            click_label(&ui, "Help focus.wav");
            click_menu_item(
                &ui,
                if chinese { "帮助" } else { "Help" },
                if chinese {
                    "快捷键与基本操作…"
                } else {
                    "Shortcuts and basics…"
                },
            );
            assert!(ui.get_help_visible());
            send_keys(&ui, &keys);
            assert!(
                actions.borrow().is_empty(),
                "Help key {keys:?}: {:?}",
                actions.borrow()
            );
            let context_label = if chinese {
                "复制完整路径"
            } else {
                "Copy full path"
            };
            assert!(
                ElementHandle::find_by_accessible_label(&ui, context_label)
                    .next()
                    .is_none(),
                "Help must not open the background file menu for {keys:?}"
            );
            // Return/Space can activate the focused Close button, but never
            // the list that held focus before Help opened.
            if ui.get_help_visible() {
                send_keys(&ui, &[slint::platform::Key::Escape.into()]);
            }
            assert!(!ui.get_help_visible());
        }
        for tab in [
            vec![slint::platform::Key::Tab.into()],
            vec![
                slint::platform::Key::Shift.into(),
                slint::platform::Key::Tab.into(),
            ],
        ] {
            click_menu_item(
                &ui,
                if chinese { "帮助" } else { "Help" },
                if chinese {
                    "快捷键与基本操作…"
                } else {
                    "Shortcuts and basics…"
                },
            );
            assert!(ui.get_help_visible());
            send_keys(&ui, &tab);
            send_keys(&ui, &[slint::platform::Key::Return.into()]);
            assert!(
                !ui.get_help_visible(),
                "Close remains reachable after {tab:?}"
            );
            assert!(actions.borrow().is_empty(), "Help tab {tab:?}");
        }
        // Closing Help returns keyboard control to the result list.
        for key in [
            slint::platform::Key::DownArrow.into(),
            slint::platform::Key::Return.into(),
            " ".into(),
        ] {
            send_keys(&ui, &[key]);
        }
        assert_eq!(&*actions.borrow(), &["step 1", "audition 0", "play"]);
        ui.hide().unwrap();
    }
}

#[test]
fn help_modal_blocks_background_metadata_input_in_both_languages() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
        ui.set_chinese(chinese);
        ui.set_has_selection(true);
        ui.set_selected_id("42".into());
        ui.set_edit_tags("original".into());
        let edits = Rc::new(RefCell::new(0));
        let observed = edits.clone();
        ui.on_metadata_edited(move || *observed.borrow_mut() += 1);
        ui.show().unwrap();
        click_label(
            &ui,
            if chinese {
                "标签 · 逗号分隔"
            } else {
                "Tags, comma separated"
            },
        );
        send_keys(&ui, &["x".into()]);
        assert_ne!(ui.get_edit_tags(), "original");
        assert_eq!(*edits.borrow(), 1);
        let draft = ui.get_edit_tags();
        ui.set_metadata_dirty(false);
        click_menu_item(
            &ui,
            if chinese { "帮助" } else { "Help" },
            if chinese {
                "快捷键与基本操作…"
            } else {
                "Shortcuts and basics…"
            },
        );
        assert!(ui.get_help_visible());
        for keys in [
            vec!["z".into()],
            vec!["测试".into()],
            vec![slint::platform::Key::Backspace.into()],
            vec![slint::platform::Key::Delete.into()],
            vec![slint::platform::Key::Control.into(), "a".into()],
            vec!["overwrite".into()],
        ] {
            send_keys(&ui, &keys);
            assert_eq!(ui.get_edit_tags(), draft, "Help input {keys:?}");
            assert_eq!(*edits.borrow(), 1, "Help input {keys:?}");
            assert!(!ui.get_metadata_dirty(), "Help input {keys:?}");
        }
        send_keys(&ui, &[slint::platform::Key::Escape.into()]);
        assert!(!ui.get_help_visible());
        for tab in [
            vec![slint::platform::Key::Tab.into()],
            vec![
                slint::platform::Key::Shift.into(),
                slint::platform::Key::Tab.into(),
            ],
        ] {
            click_label(
                &ui,
                if chinese {
                    "标签 · 逗号分隔"
                } else {
                    "Tags, comma separated"
                },
            );
            click_menu_item(
                &ui,
                if chinese { "帮助" } else { "Help" },
                if chinese {
                    "快捷键与基本操作…"
                } else {
                    "Shortcuts and basics…"
                },
            );
            assert!(ui.get_help_visible());
            send_keys(&ui, &tab);
            send_keys(&ui, &[slint::platform::Key::Return.into()]);
            assert!(
                !ui.get_help_visible(),
                "Help can close after opening from an editor: {tab:?}"
            );
            assert_eq!(ui.get_edit_tags(), draft);
            assert_eq!(*edits.borrow(), 1);
        }
        click_label(
            &ui,
            if chinese {
                "标签 · 逗号分隔"
            } else {
                "Tags, comma separated"
            },
        );
        send_keys(&ui, &["y".into()]);
        assert_ne!(ui.get_edit_tags(), draft);
        assert_eq!(*edits.borrow(), 2);
        assert!(ui.get_metadata_dirty());
        ui.hide().unwrap();
    }
}

#[test]
fn database_batch_and_confirmation_actions_are_reachable_in_both_languages() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
    let actions = Rc::new(RefCell::new(Vec::new()));
    let observed = actions.clone();
    ui.on_library_action(move |action| observed.borrow_mut().push(action));
    ui.set_library_visible(true);
    ui.show().unwrap();
    scroll_library_management(&ui, -5000.0);
    click_label(&ui, "Advanced maintenance ▸");
    scroll_library_management(&ui, -5000.0);
    click_label(&ui, "Backup…");
    assert_eq!(&*actions.borrow(), &[1]);
    ui.set_chinese(true);
    click_label(&ui, "重建搜索");
    assert_eq!(&*actions.borrow(), &[1, 5]);
    ui.set_confirmation_text("仅移除库记录；WAV 保留".into());
    ui.set_confirmation_visible(true);
    let confirmed = Rc::new(RefCell::new(None));
    let received = confirmed.clone();
    ui.on_confirmation_requested(move |accepted| *received.borrow_mut() = Some(accepted));
    click_label(&ui, "取消");
    assert_eq!(*confirmed.borrow(), Some(false));
    ui.set_confirmation_visible(false);
    ui.set_library_visible(false);
    ui.set_checked_count(2);
    ui.set_batch_visible(true);
    let applied = Rc::new(RefCell::new(false));
    let received = applied.clone();
    ui.on_batch_requested(move || *received.borrow_mut() = true);
    click_label(&ui, "应用到选择记录");
    assert!(*applied.borrow());
    ui.hide().unwrap();
}

#[test]
fn audition_sliders_keep_bilingual_accessible_names_in_both_themes() {
    use audiolib_core::config::THEME_IDS;

    i_slint_backend_testing::init_no_event_loop();
    for id in THEME_IDS {
        for chinese in [false, true] {
            let ui = AppWindow::new().unwrap();
            crate::theme::apply_theme(&ui, id);
            ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
            ui.set_chinese(chinese);
            ui.set_audio_ready(true);
            ui.set_play_duration(20.0);
            ui.set_view_end(20.0);
            ui.set_wave_zoom(4.0);
            let volumes = Rc::new(RefCell::new(Vec::new()));
            let observed = volumes.clone();
            ui.on_volume_db_requested(move |db| observed.borrow_mut().push(db));
            ui.show().unwrap();
            for (label, minimum, maximum) in [
                (if chinese { "音量" } else { "Volume" }, -60.0, 0.0),
                (
                    if chinese {
                        "波形可视范围"
                    } else {
                        "Visible waveform range"
                    },
                    0.0,
                    1.0,
                ),
            ] {
                let slider = ElementHandle::find_by_accessible_label(&ui, label)
                    .find(|element| element.accessible_role() == Some(AccessibleRole::Slider))
                    .unwrap_or_else(|| panic!("{id}: missing named slider {label}"));
                assert_eq!(slider.accessible_value_minimum(), Some(minimum));
                assert_eq!(slider.accessible_value_maximum(), Some(maximum));
                assert_eq!(slider.accessible_enabled(), Some(true));
                if minimum < 0.0 {
                    slider.set_accessible_value("-6");
                    assert!((ui.get_volume_db() + 6.0).abs() < 0.001);
                    assert_eq!(volumes.borrow().last(), Some(&-6.0));
                }
            }
            ui.hide().unwrap();
        }
    }
}

#[test]
fn classic_waveform_pan_requires_ready_audio_for_pointer_keyboard_and_accessibility() {
    use slint::platform::Key;

    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
        ui.set_chinese(chinese);
        ui.set_audio_ready(true);
        ui.set_play_duration(20.0);
        ui.set_view_end(20.0);
        ui.set_wave_zoom(4.0);
        ui.set_wave_scroll(0.5);
        let pans = Rc::new(RefCell::new(Vec::new()));
        let observed = pans.clone();
        ui.on_waveform_pan_requested(move |value| observed.borrow_mut().push(value));
        ui.show().unwrap();
        let label = if chinese {
            "波形可视范围"
        } else {
            "Visible waveform range"
        };
        let pan = ElementHandle::find_by_accessible_label(&ui, label)
            .find(|element| element.accessible_role() == Some(AccessibleRole::Slider))
            .expect("classic pan has an accessible slider owner");
        pan.set_accessible_value("0.5");
        pan.invoke_accessible_increment_action();
        assert!((ui.get_wave_scroll() - 0.505).abs() < 0.001);
        assert_eq!(pans.borrow().last(), Some(&ui.get_wave_scroll()));
        let origin = pan.absolute_position();
        let size = pan.size();
        click_at(
            &ui,
            slint::LogicalPosition::new(origin.x + size.width * 0.75, origin.y + size.height / 2.0),
        );
        assert!(ui.get_wave_scroll() > 0.7 && ui.get_wave_scroll() < 0.8);
        let before_key = ui.get_wave_scroll();
        send_keys(&ui, &[Key::RightArrow.into()]);
        assert!((ui.get_wave_scroll() - before_key - 0.005).abs() < 0.001);

        for gate in ["not-ready", "missing", "maintenance", "full-range"] {
            // Start each case with the real slider focused, then disable it.
            ui.set_audio_ready(true);
            ui.set_selected_missing(false);
            ui.set_library_busy(false);
            ui.set_wave_zoom(4.0);
            pan.set_accessible_value("0.5");
            click_at(
                &ui,
                slint::LogicalPosition::new(
                    origin.x + size.width / 2.0,
                    origin.y + size.height / 2.0,
                ),
            );
            match gate {
                "not-ready" => ui.set_audio_ready(false),
                "missing" => ui.set_selected_missing(true),
                "maintenance" => ui.set_library_busy(true),
                "full-range" => ui.set_wave_zoom(1.0),
                _ => unreachable!(),
            }
            assert_eq!(pan.accessible_enabled(), Some(false), "{gate}");
            let previous = ui.get_wave_scroll();
            let count = pans.borrow().len();
            click_at(
                &ui,
                slint::LogicalPosition::new(
                    origin.x + size.width * 0.75,
                    origin.y + size.height / 2.0,
                ),
            );
            send_keys(&ui, &[Key::RightArrow.into()]);
            pan.set_accessible_value("0.8");
            pan.invoke_accessible_increment_action();
            pan.invoke_accessible_decrement_action();
            assert_eq!(
                pans.borrow().len(),
                count,
                "{gate}: disabled pan dispatched work"
            );
            assert_eq!(
                ui.get_wave_scroll(),
                previous,
                "{gate}: disabled pan changed the view"
            );
        }
        ui.set_audio_ready(true);
        ui.set_selected_missing(false);
        ui.set_library_busy(false);
        ui.set_wave_zoom(4.0);
        assert_eq!(pan.accessible_enabled(), Some(true));
        pan.set_accessible_value("0.25");
        assert!((ui.get_wave_scroll() - 0.25).abs() < 0.001);
        assert_eq!(pans.borrow().last(), Some(&0.25));
        ui.hide().unwrap();
    }
}

#[test]
fn classic_waveform_ruler_carries_minutes_and_distinguishes_short_ranges() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_audio_ready(true);
    ui.set_play_duration(120.0);
    ui.show().unwrap();
    for (start, end, decimals, precision) in [
        (59.96_f32, 61.96_f32, 1, 0.1_f64),
        (0.99, 1.04, 3, 0.001),
        (59.996, 60.496, 2, 0.01),
    ] {
        ui.set_view_start(start);
        ui.set_view_end(end);
        let ruler = ElementHandle::find_by_accessible_label(&ui, "Waveform time ruler")
            .next()
            .expect("classic Waveform ruler");
        let mut labels = ruler
            .query_descendants()
            .match_inherits("Text")
            .find_all()
            .into_iter()
            .filter_map(|element| {
                let text = element.accessible_label()?;
                let (minutes, seconds) = text.split_once(':')?;
                let minutes = minutes.parse::<u32>().expect("ruler minutes");
                let seconds = seconds.parse::<f64>().expect("ruler seconds");
                let decimals = text
                    .split_once('.')
                    .map_or(0, |(_, fraction)| fraction.len());
                Some((element.absolute_position().x, minutes, seconds, decimals))
            })
            .collect::<Vec<_>>();
        labels.sort_by(|left, right| left.0.total_cmp(&right.0));
        assert_eq!(
            labels.len(),
            11,
            "all visible ruler labels must be readable"
        );
        for (index, (_, minutes, seconds, digits)) in labels.iter().enumerate() {
            assert!(
                (0.0..60.0).contains(seconds),
                "seconds must carry into minutes"
            );
            assert_eq!(*digits, decimals, "precision must follow the visible range");
            let actual = f64::from(*minutes) * 60.0 + seconds;
            let expected = f64::from(start) + f64::from(end - start) * index as f64 / 10.0;
            assert!(
                (actual - expected).abs() <= precision * 0.501,
                "tick {index}: {actual} vs {expected}"
            );
        }
        if start > 59.9 {
            assert_eq!(
                labels[0].1, 1,
                "rounding must carry the first tick into the next minute"
            );
            assert_eq!(labels[0].2, 0.0);
        }
        for pair in labels.windows(2) {
            let left = f64::from(pair[0].1) * 60.0 + pair[0].2;
            let right = f64::from(pair[1].1) * 60.0 + pair[1].2;
            assert!(right > left, "zoomed ruler labels must remain distinct");
        }
    }
    ui.hide().unwrap();
}

#[test]
fn waveform_overview_is_tab_reachable_and_keyboard_pan_preserves_playback() {
    use slint::platform::Key;
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        crate::theme::apply_theme(&ui, audiolib_core::config::STUDIO_THEME);
        ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
        ui.set_chinese(chinese);
        ui.set_audio_ready(true);
        ui.set_play_duration(100.0);
        ui.set_view_end(100.0);
        ui.set_wave_zoom(4.0);
        ui.set_wave_scroll(0.5);
        let pans = Rc::new(RefCell::new(Vec::new()));
        let observed = pans.clone();
        ui.on_waveform_pan_requested(move |scroll| observed.borrow_mut().push(scroll));
        let seeks = Rc::new(RefCell::new(Vec::new()));
        let observed = seeks.clone();
        ui.on_seek_requested(move |seconds| observed.borrow_mut().push(seconds));
        ui.show().unwrap();
        // Start from the preceding slider's real pointer focus, then Tab through
        // the transport. Arrow presses on the Waveform itself seek, not pan.
        click_label(&ui, if chinese { "音量" } else { "Volume" });
        for _ in 0..10 {
            send_keys(&ui, &[Key::Tab.into()]);
            send_keys(&ui, &[Key::RightArrow.into()]);
            if !pans.borrow().is_empty() {
                break;
            }
        }
        assert!(
            !pans.borrow().is_empty(),
            "Tab must reach the zoomed Waveform overview"
        );
        assert!((ui.get_wave_scroll() - 0.55).abs() < 0.001);
        let seek_count = seeks.borrow().len();
        for (key, expected) in [
            (Key::LeftArrow, 0.5),
            (Key::DownArrow, 0.45),
            (Key::UpArrow, 0.5),
            (Key::PageUp, 0.75),
            (Key::PageDown, 0.5),
            (Key::End, 1.0),
            (Key::Home, 0.0),
            (Key::RightArrow, 0.05),
        ] {
            send_keys(&ui, &[key.into()]);
            assert!((ui.get_wave_scroll() - expected).abs() < 0.001);
            assert!((pans.borrow().last().copied().unwrap() - expected).abs() < 0.001);
        }
        assert_eq!(seeks.borrow().len(), seek_count, "overview keys only pan");
        // Tab leaves the slider; reverse Tab returns to its keyboard owner.
        let pan_count = pans.borrow().len();
        send_keys(&ui, &[Key::Tab.into()]);
        send_keys(&ui, &[Key::RightArrow.into()]);
        assert_eq!(pans.borrow().len(), pan_count);
        send_keys(&ui, &[Key::Shift.into(), Key::Tab.into()]);
        send_keys(&ui, &[Key::RightArrow.into()]);
        assert!((ui.get_wave_scroll() - 0.1).abs() < 0.001);
        let overview = ElementHandle::find_by_accessible_label(
            &ui,
            if chinese {
                "波形可视范围"
            } else {
                "Visible waveform range"
            },
        )
        .next()
        .unwrap();
        assert_eq!(overview.accessible_role(), Some(AccessibleRole::Slider));
        // A full-range view cannot pan, including through accessibility actions.
        ui.set_wave_zoom(1.0);
        let pan_count = pans.borrow().len();
        send_keys(&ui, &[Key::RightArrow.into()]);
        overview.invoke_accessible_increment_action();
        assert_eq!(pans.borrow().len(), pan_count);
        assert_eq!(overview.accessible_enabled(), Some(false));
        ui.hide().unwrap();
    }
}

#[test]
fn player_bar_states_offer_recovery_and_mute_restores_the_level() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    crate::theme::apply_theme(&ui, audiolib_core::config::STUDIO_THEME);
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    let actions = Rc::new(RefCell::new(Vec::new()));
    let observed = actions.clone();
    ui.on_file_action_requested(move |id, action| {
        observed.borrow_mut().push(format!("file {id} {action}"));
    });
    let observed = actions.clone();
    ui.on_audition_requested(move |row| observed.borrow_mut().push(format!("audition {row}")));
    let observed = actions.clone();
    ui.on_volume_db_requested(move |db| observed.borrow_mut().push(format!("volume {db}")));
    ui.set_has_selection(true);
    ui.set_selected_id("42".into());
    ui.set_selected_row(3);
    ui.show().unwrap();

    // A missing source explains itself on the timeline and offers the repair.
    ui.set_selected_missing(true);
    click_label(&ui, "Locate the moved WAV and repair");
    // A failed load offers a retry of the selected row.
    ui.set_selected_missing(false);
    ui.set_playback_state(7);
    ui.set_playback_error("Decoder failed".into());
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Locate the moved WAV and repair")
            .next()
            .is_none()
    );
    click_label(&ui, "Reload and audition");
    ui.set_playback_state(2);
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Reload and audition")
            .next()
            .is_none()
    );

    // Mute drops to silence; unmute restores the previous level.
    ui.set_audio_ready(true);
    ui.set_volume_db(-12.0);
    click_label(&ui, "Mute");
    assert_eq!(ui.get_volume_db(), -60.0);
    click_label(&ui, "Unmute");
    assert_eq!(ui.get_volume_db(), -12.0);
    assert_eq!(
        &*actions.borrow(),
        &["file 42 20", "audition 3", "volume -60", "volume -12"]
    );
    ui.hide().unwrap();
}

#[test]
fn missing_records_and_library_freeze_disable_audition_and_batch_apply() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.set_audio_ready(true);
    ui.set_selected_missing(true);
    ui.show().unwrap();
    let play = ElementHandle::find_by_accessible_label(&ui, "Play")
        .next()
        .unwrap();
    assert_eq!(play.accessible_enabled(), Some(false));
    let row = AudioRow {
        id: "42".into(),
        name: "Offline.wav".into(),
        missing: true,
        ..Default::default()
    };
    let menu_position = slint::LogicalPosition::new(380.0, 280.0);
    let popup = menu_position;
    ui.invoke_show_file_menu(row, menu_position);
    let audition = ElementHandle::find_by_accessible_label(&ui, "Audition")
        .next()
        .unwrap();
    let actions = Rc::new(RefCell::new(Vec::new()));
    let observed = actions.clone();
    ui.on_file_action_requested(move |id, action| observed.borrow_mut().push((id, action)));
    let origin = audition.absolute_position();
    let size = audition.size();
    let position = slint::LogicalPosition::new(
        popup.x + origin.x + size.width / 2.0,
        popup.y + origin.y + size.height / 2.0,
    );
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: slint::platform::PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: slint::platform::PointerEventButton::Left,
    });
    assert!(
        actions.borrow().is_empty(),
        "Missing record must not dispatch audition"
    );
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::Escape.into(),
    });
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: slint::platform::Key::Escape.into(),
    });
    ui.set_selected_missing(false);
    ui.set_library_busy(true);
    assert_eq!(play.accessible_enabled(), Some(false));
    ui.set_checked_count(2);
    ui.set_batch_visible(true);
    let batch = ElementHandle::find_by_accessible_label(&ui, "Apply to selected")
        .next()
        .unwrap();
    assert_eq!(batch.accessible_enabled(), Some(false));
    ui.hide().unwrap();
}

#[test]
fn context_menu_keeps_target_after_result_refresh_and_escape_preserves_filters() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    let original = AudioRow {
        id: "42".into(),
        name: "Original.wav".into(),
        ..Default::default()
    };
    ui.set_rows(ModelRc::new(VecModel::from(vec![original.clone()])));
    let actions = Rc::new(RefCell::new(Vec::new()));
    let observed = actions.clone();
    ui.on_file_action_requested(move |id, action| {
        observed.borrow_mut().push((id.to_string(), action))
    });
    ui.show().unwrap();
    let menu_position = slint::LogicalPosition::new(400.0, 300.0);
    let popup = menu_position;
    ui.invoke_show_file_menu(original, menu_position);
    ui.set_rows(ModelRc::new(VecModel::from(vec![AudioRow {
        id: "99".into(),
        name: "Replacement.wav".into(),
        ..Default::default()
    }])));
    let favorite = ElementHandle::find_by_accessible_label(&ui, "Add to favorites")
        .next()
        .expect("favorite menu entry");
    // Popup element coordinates are relative to the popup, not the owner window.
    let item = favorite.absolute_position();
    let size = favorite.size();
    let position = slint::LogicalPosition::new(
        popup.x + item.x + size.width / 2.0,
        popup.y + item.y + size.height / 2.0,
    );
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: slint::platform::PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: slint::platform::PointerEventButton::Left,
    });
    assert_eq!(&*actions.borrow(), &[("42".into(), 5)]);

    ui.set_filters_visible(true);
    ui.set_tag_filter("aircraft".into());
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::Escape.into(),
    });
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: slint::platform::Key::Escape.into(),
    });
    assert!(!ui.get_filters_visible());
    assert_eq!(ui.get_tag_filter(), "aircraft");
    ui.hide().unwrap();
}

#[test]
fn folder_context_menu_uses_window_coordinates_and_retains_its_original_path() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    // The retained native-menu path supplies a nonzero owner offset even though
    // Windows workbenches now render their commands inside the main view.
    ui.set_native_macos(true);
    let original = FolderRow {
        id: "9007199254740993".into(),
        name: "Original folder".into(),
        path: "D:\\Sounds\\Original".into(),
        ..Default::default()
    };
    ui.set_folders(ModelRc::new(VecModel::from(vec![original.clone()])));
    let actions = Rc::new(RefCell::new(Vec::new()));
    let observed = actions.clone();
    ui.on_folder_action_requested(move |id, path, action| {
        assert_eq!(id.as_str(), "9007199254740993");
        observed.borrow_mut().push((path.to_string(), action));
    });
    ui.show().unwrap();
    let owner = ElementHandle::find_by_element_id(&ui, "AppWindow::folder-menu")
        .next()
        .expect("folder context menu owner")
        .absolute_position();
    assert!(owner.y > 0.0, "Menu bar must offset the popup owner");
    let popup = slint::LogicalPosition::new(400.0, 300.0);
    ui.invoke_show_folder_menu(original.clone(), popup);
    ui.set_folders(ModelRc::new(VecModel::from(vec![FolderRow {
        id: "2".into(),
        name: "Replacement folder".into(),
        path: "D:\\Sounds\\original".into(),
        ..Default::default()
    }])));
    let open = ElementHandle::find_by_accessible_label(&ui, "Open in Finder")
        .next()
        .expect("open folder context action");
    let origin = open.absolute_position();
    let size = open.size();
    // Public show-folder-menu takes a window point. Adding the owner's menu-bar
    // offset again would click a different row and fail this routing assertion.
    click_at(
        &ui,
        slint::LogicalPosition::new(
            popup.x + origin.x + size.width / 2.0,
            popup.y + origin.y + size.height / 2.0,
        ),
    );
    assert_eq!(&*actions.borrow(), &[("D:\\Sounds\\Original".into(), 0)]);
    ui.invoke_show_folder_menu(original.clone(), popup);
    let remove = ElementHandle::find_by_accessible_label(&ui, "Remove folder from library…")
        .next()
        .expect("remove folder context action");
    let origin = remove.absolute_position();
    let size = remove.size();
    click_at(
        &ui,
        slint::LogicalPosition::new(
            popup.x + origin.x + size.width / 2.0,
            popup.y + origin.y + size.height / 2.0,
        ),
    );
    assert_eq!(actions.borrow()[1], ("D:\\Sounds\\Original".into(), 1));
    ui.invoke_show_folder_menu(original, popup);
    let rescan = ElementHandle::find_by_accessible_label(&ui, "Full scan this folder…")
        .next()
        .expect("full scan folder context action");
    let origin = rescan.absolute_position();
    let size = rescan.size();
    click_at(
        &ui,
        slint::LogicalPosition::new(
            popup.x + origin.x + size.width / 2.0,
            popup.y + origin.y + size.height / 2.0,
        ),
    );
    assert!(ui.get_import_visible());
    assert_eq!(ui.get_scan_mode(), 1);
    assert_eq!(ui.get_scan_path(), "D:\\Sounds\\Original");
    assert_eq!(
        actions.borrow().len(),
        2,
        "The context scan must wait for confirmation"
    );
    ui.hide().unwrap();
}

#[test]
fn native_status_footer_keeps_messages_and_actions_at_bottom_right() {
    use i_slint_backend_testing::{TestingBackend, TestingBackendOptions};
    slint::platform::set_platform(Box::new(TestingBackend::new(TestingBackendOptions {
        mock_time: true,
        threading: false,
        renderer_name: Some("software".into()),
    })))
    .unwrap();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
    ui.set_remote_mode(true);
    let cancelled = Rc::new(RefCell::new(0));
    let observed = cancelled.clone();
    ui.on_drag_cancel_requested(move || *observed.borrow_mut() += 1);
    let opened = Rc::new(RefCell::new(0));
    let observed = opened.clone();
    ui.on_sm_open_requested(move |_| *observed.borrow_mut() += 1);
    ui.show().unwrap();
    let settle = || {
        i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(20));
    };
    for modern in [false, true] {
        ui.global::<crate::Theme>().set_modern_style(modern);
        for chinese in [false, true] {
            ui.set_chinese(chinese);
            for scale in [1.0, 1.5, 2.0] {
                ui.global::<crate::Theme>().set_ui_scale(scale);
                let status_label = if chinese {
                    "当前状态"
                } else {
                    "Application status"
                };
                let source_text = if chinese {
                    "服务器模式 · 测试资料库 · 已同步"
                } else {
                    "Server mode · Fixture library · Synced"
                };
                let status_text = if chinese {
                    "就绪 · 选择声音查看 Metadata"
                } else {
                    "Ready · Select a sound for Metadata"
                };
                ui.set_data_source_label(source_text.into());
                ui.set_status(status_text.into());
                settle();
                ui.invoke_scroll_main_to_end();
                settle();
                let source = ElementHandle::find_by_accessible_label(&ui, source_text)
                    .next()
                    .unwrap();
                let status = ElementHandle::find_by_accessible_label(&ui, status_label)
                    .next()
                    .unwrap();
                assert_eq!(
                    status.accessible_description().as_deref(),
                    Some(status_text)
                );
                let window_size = ui.window().size().to_logical(ui.window().scale_factor());
                for element in [&source, &status] {
                    let p = element.absolute_position();
                    let s = element.size();
                    assert!(s.width > 0.0 && s.height > 0.0);
                    assert!(p.x >= 0.0 && p.x + s.width <= window_size.width + 1.0);
                    assert!(
                        p.y >= window_size.height - 48.0 * scale
                            && p.y + s.height <= window_size.height + 1.0,
                        "Status must stay in the native bottom lane after workbench scrolling"
                    );
                }
                let right = (source.absolute_position().x + source.size().width)
                    .max(status.absolute_position().x + status.size().width);
                assert!(window_size.width - right <= 32.0 * scale);
                let left = source
                    .absolute_position()
                    .x
                    .min(status.absolute_position().x);
                assert!(
                    (left + right) / 2.0 > window_size.width / 2.0,
                    "Short status messages must be grouped on the right"
                );
                let before = (source.absolute_position(), status.absolute_position());
                let long_source = format!(
                    "{source_text} · {} · Disk waking: owned-NAS-fixture",
                    "fixture-library ".repeat(40)
                );
                let long_status =
                    format!("{status_text} · {}", "fixture error context ".repeat(40));
                ui.set_data_source_label(long_source.clone().into());
                ui.set_status(long_status.clone().into());
                settle();
                let source = ElementHandle::find_by_accessible_label(&ui, &long_source)
                    .next()
                    .unwrap();
                let status = ElementHandle::find_by_accessible_label(&ui, status_label)
                    .next()
                    .unwrap();
                assert_eq!(
                    status.accessible_description().as_deref(),
                    Some(long_status.as_str())
                );
                assert_eq!(source.absolute_position().y, before.0.y);
                assert_eq!(status.absolute_position().y, before.1.y);
                for element in [&source, &status] {
                    assert!(element.size().width > 0.0);
                    assert!(
                        element.absolute_position().x >= 0.0
                            && element.absolute_position().x + element.size().width
                                <= window_size.width + 1.0,
                        "Long status strings must elide inside the native window"
                    );
                }
                assert!(
                    source.absolute_position().x + source.size().width
                        <= status.absolute_position().x
                        || status.absolute_position().x + status.size().width
                            <= source.absolute_position().x,
                    "Source and current status must not overlap"
                );
                let waking = if chinese {
                    "正在唤醒音效库磁盘… 12 秒（fixture_long_remote_audio_filename.wav）"
                } else {
                    "Waking the library disk… 12 s (fixture_long_remote_audio_filename.wav)"
                };
                ui.set_remote_audition_status(waking.into());
                ui.set_wave_selection_active(true);
                ui.set_wave_selection_preparing(true);
                settle();
                let footer = ElementHandle::find_by_accessible_label(&ui, status_label)
                    .next()
                    .unwrap();
                assert!(
                    footer
                        .accessible_description()
                        .unwrap()
                        .contains(if chinese {
                            "首次拖出"
                        } else {
                            "first drag"
                        })
                );
                ui.set_wave_selection_preparing(false);
                ui.set_wave_selection_active(false);
                // Ordinary completion notifications must not hide an active
                // remote first-byte wait, including after workbench scrolling.
                ui.set_status("Background search completed".into());
                settle();
                let status = ElementHandle::find_by_accessible_label(&ui, status_label)
                    .next()
                    .unwrap();
                assert_eq!(status.accessible_description().as_deref(), Some(waking));
                assert!(
                    status.size().width >= 140.0 * scale,
                    "The remote waiting prefix must remain visible beside a long source label"
                );
                assert!(status.absolute_position().x + status.size().width <= window_size.width);
                if let Some(directory) = std::env::var_os("AUDIOLIB_MULTI_SEARCH_SNAPSHOT_DIR") {
                    std::fs::create_dir_all(&directory).unwrap();
                    let pixels = ui.window().take_snapshot().unwrap();
                    image::save_buffer(
                        std::path::Path::new(&directory)
                            .join(format!("remote-wake-footer-{modern}-{chinese}-{scale}.png")),
                        pixels.as_bytes(),
                        pixels.width(),
                        pixels.height(),
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                }
                ui.window().set_size(slint::LogicalSize::new(800.0, 600.0));
                ui.set_scanning(true);
                settle();
                assert_eq!(status.accessible_description().as_deref(), Some(waking));
                assert!(status.size().width >= 140.0 * scale);
                assert!(status.absolute_position().x + status.size().width <= 800.0);
                assert!(source.size().width >= 48.0 * scale);
                assert!(source.absolute_position().x + source.size().width <= 800.0);
                let count = *opened.borrow();
                source.mock_single_click(slint::platform::PointerEventButton::Left);
                assert_eq!(*opened.borrow(), count + 1);
                assert!(ui.get_library_visible());
                ui.set_library_visible(false);
                ui.set_scanning(false);
                ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
                settle();
                ui.set_drag_preparing(true);
                ui.set_drag_progress("Owned slice fixture: preparing".into());
                settle();
                assert_eq!(
                    ElementHandle::find_by_accessible_label(&ui, status_label)
                        .next()
                        .unwrap()
                        .accessible_description()
                        .as_deref(),
                    Some("Owned slice fixture: preparing")
                );
                let count = *cancelled.borrow();
                ElementHandle::find_by_accessible_label(
                    &ui,
                    if chinese {
                        "取消拖出"
                    } else {
                        "Cancel drag"
                    },
                )
                .next()
                .unwrap()
                .mock_single_click(slint::platform::PointerEventButton::Left);
                assert_eq!(*cancelled.borrow(), count + 1);
                ui.set_drag_preparing(false);
                ui.set_drag_progress("".into());
                settle();
                assert_eq!(
                    ElementHandle::find_by_accessible_label(&ui, status_label)
                        .next()
                        .unwrap()
                        .accessible_description()
                        .as_deref(),
                    Some(waking)
                );
                ui.set_remote_audition_status("".into());
                settle();
                assert_eq!(
                    ElementHandle::find_by_accessible_label(&ui, status_label)
                        .next()
                        .unwrap()
                        .accessible_description()
                        .as_deref(),
                    Some("Background search completed")
                );
                ui.set_data_source_label(source_text.into());
                ui.set_status(status_text.into());
                settle();
                if let Some(directory) = std::env::var_os("AUDIOLIB_MULTI_SEARCH_SNAPSHOT_DIR") {
                    std::fs::create_dir_all(&directory).unwrap();
                    let pixels = ui.window().take_snapshot().unwrap();
                    image::save_buffer(
                        std::path::Path::new(&directory)
                            .join(format!("status-footer-{modern}-{chinese}-{scale}.png")),
                        pixels.as_bytes(),
                        pixels.width(),
                        pixels.height(),
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                }
                let count = *opened.borrow();
                ElementHandle::find_by_accessible_label(&ui, source_text)
                    .next()
                    .unwrap()
                    .mock_single_click(slint::platform::PointerEventButton::Left);
                assert_eq!(*opened.borrow(), count + 1);
                assert!(ui.get_library_visible());
                ui.set_library_visible(false);
                settle();
            }
        }
    }
    ui.global::<crate::Theme>().set_modern_style(false);
    ui.global::<crate::Theme>().set_ui_scale(1.0);
    ui.set_chinese(true);
    ui.window()
        .set_size(slint::LogicalSize::new(1920.0, 1080.0));
    ui.set_data_source_label("服务器模式 · 测试资料库 · 同步完成".into());
    ui.set_status("就绪 · 选择声音查看 Metadata".into());
    settle();
    if let Some(directory) = std::env::var_os("AUDIOLIB_MULTI_SEARCH_SNAPSHOT_DIR") {
        std::fs::create_dir_all(&directory).unwrap();
        let pixels = ui.window().take_snapshot().unwrap();
        image::save_buffer(
            std::path::Path::new(&directory).join("status-footer-wide.png"),
            pixels.as_bytes(),
            pixels.width(),
            pixels.height(),
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
    ui.hide().unwrap();
}

#[test]
fn compressed_player_aligns_filename_and_preserves_selection_actions() {
    use crate::waveform_view::{WaveView, render_waveform};
    use audiolib_audio::{WaveformData, WaveformPeak};
    use i_slint_backend_testing::{TestingBackend, TestingBackendOptions};

    slint::platform::set_platform(Box::new(TestingBackend::new(TestingBackendOptions {
        mock_time: true,
        threading: false,
        renderer_name: Some("software".into()),
    })))
    .unwrap();
    let waveform = WaveformData {
        sample_rate: 48_000,
        channels: 2,
        frames: 2_880_000,
        samples_per_pixel: 6_000,
        peaks: (0..2)
            .map(|channel| {
                (0..480)
                    .map(|index| {
                        let amplitude =
                            0.1 + (index as f32 * 0.07 + channel as f32).sin().abs() * 0.6;
                        WaveformPeak {
                            min: -amplitude,
                            max: amplitude,
                            rms: amplitude * 0.5,
                            ..Default::default()
                        }
                    })
                    .collect()
            })
            .collect(),
    };
    let pixels = render_waveform(
        &waveform,
        960,
        80,
        WaveView {
            spectral: false,
            ..Default::default()
        },
    );
    let waveform_image = slint::Image::from_rgba8(
        slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&pixels, 960, 80),
    );
    let settle = || {
        i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(20));
    };
    let ui = AppWindow::new().unwrap();
    ui.set_audio_ready(true);
    ui.set_playback_state(3);
    ui.set_playing(true);
    ui.set_waveform_ready(true);
    ui.set_waveform_image(waveform_image);
    ui.set_wave_selection_identity("owned-player-fixture".into());
    ui.set_playback_name("forest_day_ambience_01_60_loop.wav".into());
    ui.set_play_duration(60.0);
    ui.set_play_position(5.05);
    ui.set_view_start(0.0);
    ui.set_view_end(60.0);
    ui.set_play_time("00:05.050".into());
    ui.set_play_end("01:00.000".into());
    let cancelled = Rc::new(RefCell::new(0));
    let observed = cancelled.clone();
    ui.on_wave_selection_cancel_requested(move || *observed.borrow_mut() += 1);
    ui.show().unwrap();
    for modern in [false, true] {
        ui.global::<crate::Theme>().set_modern_style(modern);
        ui.global::<crate::Theme>().set_modern_player(false);
        for chinese in [false, true] {
            ui.set_chinese(chinese);
            for compact in [false, true] {
                ui.window().set_size(if compact {
                    slint::LogicalSize::new(1080.0, 700.0)
                } else {
                    slint::LogicalSize::new(1920.0, 1080.0)
                });
                settle();
                let filename = ElementHandle::find_by_accessible_label(
                    &ui,
                    if chinese {
                        "当前试听文件"
                    } else {
                        "Audition filename"
                    },
                )
                .next()
                .unwrap();
                let time = ElementHandle::find_by_accessible_label(
                    &ui,
                    if chinese {
                        "试听时间"
                    } else {
                        "Audition time"
                    },
                )
                .next()
                .unwrap();
                let phase = ElementHandle::find_by_accessible_label(
                    &ui,
                    if chinese {
                        "播放状态"
                    } else {
                        "Playback status"
                    },
                )
                .next()
                .unwrap();
                let center = |element: &ElementHandle| {
                    element.absolute_position().y + element.size().height / 2.0
                };
                assert!(
                    (center(&filename) - center(&time)).abs() < 1.0,
                    "Filename and time must share their row center"
                );
                assert!(
                    (center(&filename) - center(&phase)).abs() < 1.0,
                    "Filename and playback state must align"
                );
                assert!(
                    filename.absolute_position().y + filename.size().height
                        <= ui
                            .window()
                            .size()
                            .to_logical(ui.window().scale_factor())
                            .height
                );
                let feedback_label = if chinese {
                    "波形选区操作"
                } else {
                    "Waveform selection controls"
                };
                assert!(
                    ElementHandle::find_by_accessible_label(&ui, feedback_label)
                        .next()
                        .is_none(),
                    "Idle player has no instructional row"
                );
                if let Some(directory) = std::env::var_os("AUDIOLIB_MULTI_SEARCH_SNAPSHOT_DIR") {
                    let directory = std::path::Path::new(&directory);
                    std::fs::create_dir_all(directory).unwrap();
                    let pixels = ui.window().take_snapshot().unwrap();
                    image::save_buffer(
                        directory.join(format!(
                            "player-compressed-{modern}-{chinese}-{compact}.png"
                        )),
                        pixels.as_bytes(),
                        pixels.width(),
                        pixels.height(),
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                }
                ui.set_wave_selection_start(1.238);
                ui.set_wave_selection_end(2.475);
                ui.set_wave_selection_active(true);
                ui.set_wave_selection_export_state(2);
                settle();
                let duration = ElementHandle::find_by_accessible_label(
                    &ui,
                    if chinese {
                        "选区时长"
                    } else {
                        "Selection duration"
                    },
                )
                .next()
                .unwrap();
                assert_eq!(
                    duration.accessible_description().unwrap().as_str(),
                    "1.24 s"
                );
                let feedback = ElementHandle::find_by_accessible_label(&ui, feedback_label)
                    .next()
                    .unwrap();
                assert!(
                    filename.absolute_position().x + filename.size().width
                        <= feedback.absolute_position().x
                );
                assert!(filename.size().width > feedback.size().width);
                ui.set_wave_selection_export_state(0);
                ui.set_wave_selection_active(false);
                ui.set_wave_selection_preparing(true);
                settle();
                let count = *cancelled.borrow();
                ElementHandle::find_by_accessible_label(
                    &ui,
                    if chinese {
                        "取消切片准备"
                    } else {
                        "Cancel slice preparation"
                    },
                )
                .next()
                .unwrap()
                .mock_single_click(slint::platform::PointerEventButton::Left);
                assert_eq!(*cancelled.borrow(), count + 1);
                ui.set_wave_selection_preparing(false);
                settle();
            }
        }
    }
    ui.hide().unwrap();
}

#[test]
fn compact_window_keeps_audition_controls_and_time_inside_viewport() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
    ui.set_filters_visible(true);
    ui.set_rows(ModelRc::new(VecModel::from(vec![AudioRow {
        name: "Compact.wav".into(),
        ..Default::default()
    }])));
    ui.show().unwrap();
    for has_rows in [true, false] {
        if !has_rows {
            ui.set_rows(ModelRc::new(VecModel::default()));
        }
        for label in ["Play", "Fit entire sound", "Audition time"] {
            let element = ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .expect(label);
            let origin = element.absolute_position();
            let size = element.size();
            assert!(
                origin.y >= 0.0 && origin.y + size.height <= 700.0,
                "{label} clipped at y={} height={} with rows={has_rows}",
                origin.y,
                size.height
            );
        }
    }
    ui.hide().unwrap();
}

fn timeline_position(ui: &AppWindow, label: &str, fraction: f32) -> slint::LogicalPosition {
    let element = ElementHandle::find_by_accessible_label(ui, label)
        .next()
        .unwrap_or_else(|| panic!("Missing timeline: {label}"));
    let origin = element.absolute_position();
    let size = element.size();
    slint::LogicalPosition::new(
        origin.x + size.width * fraction,
        origin.y + size.height / 2.0,
    )
}

fn scroll_timeline(ui: &AppWindow, label: &str, fraction: f32, delta_y: f32) {
    let position = timeline_position(ui, label, fraction);
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position,
        delta_x: 0.0,
        delta_y,
    });
}

#[test]
fn waveform_and_ruler_wheel_zoom_keep_pointer_anchor_and_precision_deltas() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_audio_ready(true);
    ui.set_play_duration(20.0);
    ui.set_view_start(5.0);
    ui.set_view_end(15.0);
    let requests = Rc::new(RefCell::new(Vec::new()));
    let observed = requests.clone();
    ui.on_waveform_wheel_zoom_requested(move |factor, fraction| {
        observed.borrow_mut().push((factor, fraction));
    });
    let seeks = Rc::new(RefCell::new(Vec::new()));
    let observed = seeks.clone();
    ui.on_seek_play_requested(move |seconds| observed.borrow_mut().push(seconds));
    ui.on_seek_requested(|_| panic!("Timeline clicks must seek and play, not only seek"));
    ui.show().unwrap();

    scroll_timeline(&ui, "Waveform timeline", 0.25, 120.0);
    scroll_timeline(&ui, "Waveform timeline", 0.75, -120.0);
    for fraction in [0.1, 0.9] {
        scroll_timeline(&ui, "Waveform time ruler", fraction, 1.0);
    }
    let expected = [
        (2.0, 0.25),
        (0.5, 0.75),
        (2.0_f32.powf(1.0 / 120.0), 0.1),
        (2.0_f32.powf(1.0 / 120.0), 0.9),
    ];
    assert_eq!(requests.borrow().len(), expected.len());
    for ((factor, fraction), (expected_factor, expected_fraction)) in
        requests.borrow().iter().zip(expected)
    {
        assert!((factor - expected_factor).abs() < 0.0001);
        assert!((fraction - expected_fraction).abs() < 0.001);
    }
    assert!(requests.borrow()[2].0 > 1.0 && requests.borrow()[2].0 < 1.01);
    assert!(
        seeks.borrow().is_empty(),
        "Wheel zoom must preserve playback position"
    );

    let request_count = requests.borrow().len();
    for label in ["Waveform timeline", "Waveform time ruler"] {
        scroll_timeline(&ui, label, 0.5, 0.0);
        ui.set_audio_ready(false);
        scroll_timeline(&ui, label, 0.5, 120.0);
        ui.set_audio_ready(true);
        ui.set_selected_missing(true);
        scroll_timeline(&ui, label, 0.5, 120.0);
        ui.set_selected_missing(false);
        ui.set_library_busy(true);
        scroll_timeline(&ui, label, 0.5, 120.0);
        ui.set_library_busy(false);
        ui.set_play_duration(0.0);
        scroll_timeline(&ui, label, 0.5, 120.0);
        ui.set_play_duration(20.0);
    }
    assert_eq!(requests.borrow().len(), request_count);

    for (label, fraction) in [("Waveform timeline", 0.25), ("Waveform time ruler", 0.8)] {
        let position = timeline_position(&ui, label, fraction);
        ui.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position,
            button: slint::platform::PointerEventButton::Left,
        });
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position,
            button: slint::platform::PointerEventButton::Left,
        });
    }
    assert_eq!(seeks.borrow().len(), 2);
    assert!((seeks.borrow()[0] - 7.5).abs() < 0.001);
    assert!((seeks.borrow()[1] - 13.0).abs() < 0.001);
    for label in ["Waveform timeline", "Waveform time ruler"] {
        ui.set_audio_ready(false);
        click_at(&ui, timeline_position(&ui, label, 0.5));
        ui.set_audio_ready(true);
        ui.set_selected_missing(true);
        click_at(&ui, timeline_position(&ui, label, 0.5));
        ui.set_selected_missing(false);
        ui.set_library_busy(true);
        click_at(&ui, timeline_position(&ui, label, 0.5));
        ui.set_library_busy(false);
    }
    assert_eq!(seeks.borrow().len(), 2);
    ui.hide().unwrap();
}

#[test]
fn full_width_rows_forward_ctrl_shift_selection_without_accidental_audition() {
    use slint::platform::Key;
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_audition_play_on_single_click(true);
    ui.set_rows(ModelRc::new(VecModel::from(vec![AudioRow {
        id: "42".into(),
        name: "Selection.wav".into(),
        ..Default::default()
    }])));
    let requests = Rc::new(RefCell::new(Vec::new()));
    let observed = requests.clone();
    ui.on_row_clicked(move |index, toggle, range, play| {
        observed.borrow_mut().push((index, toggle, range, play));
    });
    ui.on_audition_requested(|_| panic!("Modifier clicks must not audition"));
    ui.show().unwrap();
    // Settle the native window's responsive layout before caching pointer coordinates.
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
    let position = result_row_position(&ui, "Selection.wav");
    for (keys, toggle, range) in [
        (vec![], false, false),
        (vec![Key::Control], true, false),
        (vec![Key::Shift], false, true),
        (vec![Key::Control, Key::Shift], true, true),
    ] {
        for key in &keys {
            ui.window().dispatch_event(WindowEvent::KeyPressed {
                text: (*key).into(),
            });
        }
        click_at(&ui, position);
        assert_eq!(
            requests.borrow().last(),
            Some(&(0, toggle, range, !toggle && !range))
        );
        for key in keys.into_iter().rev() {
            ui.window()
                .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
        }
    }
    assert_eq!(requests.borrow().len(), 4);
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: slint::platform::PointerEventButton::Right,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: slint::platform::PointerEventButton::Right,
    });
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Add to favorites")
            .next()
            .is_some()
    );
    assert_eq!(requests.borrow().len(), 4);
    ui.hide().unwrap();
}

fn played_fraction(ui: &AppWindow) -> f32 {
    // Slint changed handlers run at the event-loop boundary, including at zero elapsed time.
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    let waveform = ElementHandle::find_by_accessible_label(ui, "Waveform timeline")
        .next()
        .expect("Waveform timeline");
    let played = ElementHandle::find_by_accessible_label(ui, "Played waveform region")
        .next()
        .expect("Played waveform region");
    assert!(
        (played.absolute_position().x - waveform.absolute_position().x).abs() < 0.001,
        "Played region must fill from the timeline's left edge"
    );
    assert!(
        (played.absolute_position().y - waveform.absolute_position().y).abs() < 0.001
            && (played.size().height - waveform.size().height).abs() < 0.001,
        "Played region must cover the Waveform lanes"
    );
    played.size().width / waveform.size().width
}

#[test]
fn pending_waveform_zoom_uses_the_image_still_visible_under_the_pointer() {
    use crate::{controller::zoom_waveform_at_pointer, waveform_view::WaveView};
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_audio_ready(true);
    ui.set_play_duration(100.0);
    ui.set_view_start(0.0);
    ui.set_view_end(100.0);
    let view = Rc::new(RefCell::new(WaveView::default()));
    let requested_view = view.clone();
    let weak = ui.as_weak();
    ui.on_waveform_wheel_zoom_requested(move |factor, fraction| {
        let ui = weak.upgrade().unwrap();
        zoom_waveform_at_pointer(
            &ui,
            &mut requested_view.borrow_mut(),
            factor,
            fraction,
            f64::from(ui.get_play_duration()),
        );
    });
    ui.show().unwrap();
    scroll_timeline(&ui, "Waveform timeline", 0.25, 120.0);
    let first = view.borrow().range(100.0);
    assert!((first.0 - 12.5).abs() < 0.001 && (first.1 - 62.5).abs() < 0.001);
    // The first render has not completed and no target is published: the image
    // and ruler still show 0..100.
    scroll_timeline(&ui, "Waveform time ruler", 0.75, 120.0);
    let second = view.borrow().range(100.0);
    assert!((second.0 - 56.25).abs() < 0.001 && (second.1 - 81.25).abs() < 0.001);
    assert_eq!(view.borrow().zoom, 4.0);
    // Publish the completed image's range, then anchor subsequent events to it.
    ui.set_view_start(second.0 as f32);
    ui.set_view_end(second.1 as f32);
    scroll_timeline(&ui, "Waveform timeline", 0.5, -120.0);
    let third = view.borrow().range(100.0);
    assert!((third.0 - 43.75).abs() < 0.001 && (third.1 - 93.75).abs() < 0.001);
    // A published target is what the panel draws (the old image stretched into
    // it), so the next step anchors to the target even before its render lands.
    crate::controller::publish_wave_target(&ui, *view.borrow(), 100.0);
    scroll_timeline(&ui, "Waveform timeline", 0.25, 120.0);
    let fourth = view.borrow().range(100.0);
    let anchor = third.0 + (third.1 - third.0) * 0.25;
    assert!((fourth.0 + (fourth.1 - fourth.0) * 0.25 - anchor).abs() < 0.001);
    assert!((fourth.1 - fourth.0 - 25.0).abs() < 0.001);
    ui.hide().unwrap();
}

#[test]
fn confirmed_small_seek_and_loop_reset_progress_through_controller_publication() {
    use crate::controller::{PlaybackProgress, publish_playback_progress};
    use audiolib_audio::{PlaybackState, PlaybackStatus};
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_audio_ready(true);
    ui.set_view_start(10.0);
    ui.set_view_end(10.2);
    ui.show().unwrap();
    let mut progress = PlaybackProgress::default();
    let mut status = PlaybackStatus {
        generation: 7,
        transport_revision: 3,
        play_session_id: 1,
        state: PlaybackState::Playing,
        duration: 20.0,
        position: 10.0,
        ..Default::default()
    };
    for _ in 0..2 {
        let continuous = progress.observe(&status);
        publish_playback_progress(&ui, &status, continuous);
        assert!(played_fraction(&ui).abs() < 0.001);
    }
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(65));
    assert!((played_fraction(&ui) - 0.325).abs() < 0.001);
    // Same source/session and a small forward step must still snap after Seek.
    status.position = 10.15;
    status.transport_revision += 1;
    let continuous = progress.observe(&status);
    assert!(!continuous);
    publish_playback_progress(&ui, &status, continuous);
    assert!((played_fraction(&ui) - 0.75).abs() < 0.001);
    assert!(!ui.get_playback_smooth());
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(16));
    assert!((played_fraction(&ui) - 0.75).abs() < 0.001);
    status.position += 0.016;
    let continuous = progress.observe(&status);
    assert!(continuous);
    publish_playback_progress(&ui, &status, continuous);
    assert!(ui.get_playback_smooth());
    assert!((played_fraction(&ui) - 0.83).abs() < 0.001);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(16));
    assert!(played_fraction(&ui) > 0.83);
    // A loop can finish and restart entirely between two status polls. Its next
    // position can be a small positive step, but the revision still resets it.
    status.position += 0.001;
    status.transport_revision += 1;
    let continuous = progress.observe(&status);
    assert!(!continuous);
    publish_playback_progress(&ui, &status, continuous);
    assert!((played_fraction(&ui) - 0.835).abs() < 0.001);
    ui.hide().unwrap();
}

#[test]
fn queued_playing_snapshots_do_not_merge_away_a_confirmed_seek_reset() {
    use crate::controller::{PlaybackProgress, publish_playback_progress};
    use audiolib_audio::{PlaybackState, PlaybackStatus};
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_audio_ready(true);
    ui.set_view_start(10.0);
    ui.set_view_end(10.2);
    ui.show().unwrap();
    let mut progress = PlaybackProgress::default();
    let mut status = PlaybackStatus {
        generation: 7,
        transport_revision: 3,
        state: PlaybackState::Playing,
        duration: 20.0,
        position: 10.0,
        ..Default::default()
    };
    for _ in 0..2 {
        let continuous = progress.observe(&status);
        publish_playback_progress(&ui, &status, continuous);
        assert!(played_fraction(&ui).abs() < 0.001);
    }
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(150));
    assert!((played_fraction(&ui) - 0.5).abs() < 0.001);
    // A busy UI processes the Seek confirmation and the following 65ms poll
    // together, before Slint's deferred changed handlers get to run.
    status.transport_revision += 1;
    status.position = 10.08;
    let continuous = progress.observe(&status);
    assert!(!continuous);
    publish_playback_progress(&ui, &status, continuous);
    status.position = 10.145;
    let continuous = progress.observe(&status);
    assert!(continuous);
    publish_playback_progress(&ui, &status, continuous);
    assert!(ui.get_playback_smooth());
    assert!((played_fraction(&ui) - 0.725).abs() < 0.001);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(16));
    assert!(played_fraction(&ui) > 0.725);
    ui.hide().unwrap();
}

#[test]
fn played_waveform_region_clamps_to_viewport_and_tracks_source_position() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_audio_ready(true);
    ui.set_play_duration(20.0);
    ui.set_view_start(5.0);
    ui.set_view_end(15.0);
    ui.set_playback_smooth(true);
    ui.show().unwrap();
    for (seconds, fraction) in [
        (0.0, 0.0),
        (5.0, 0.0),
        (10.0, 0.5),
        (15.0, 1.0),
        (20.0, 1.0),
    ] {
        ui.set_play_position(seconds);
        assert!((played_fraction(&ui) - fraction).abs() < 0.001);
        let played = ElementHandle::find_by_accessible_label(&ui, "Played waveform region")
            .next()
            .unwrap();
        assert_eq!(
            played.accessible_role(),
            Some(AccessibleRole::ProgressIndicator)
        );
        assert_eq!(played.accessible_value_minimum(), Some(0.0));
        assert_eq!(played.accessible_value_maximum(), Some(20.0));
        let accessible_position = played.accessible_value().unwrap().parse::<f32>().unwrap();
        assert_eq!(accessible_position, seconds);
    }
    // Pause and Stop must update immediately even when forward-play smoothing is allowed.
    ui.set_play_position(12.0);
    assert!((played_fraction(&ui) - 0.7).abs() < 0.001);
    ui.set_play_position(0.0);
    assert!(played_fraction(&ui).abs() < 0.001);
    ui.set_play_duration(0.0);
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Played waveform region")
            .next()
            .is_none()
    );
    ui.set_play_duration(20.0);
    ui.set_audio_ready(false);
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Played waveform region")
            .next()
            .is_none()
    );
    ui.hide().unwrap();
}

#[test]
fn playback_progress_moves_each_frame_and_corrects_engine_snapshots_continuously() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_audio_ready(true);
    ui.set_play_duration(20.0);
    ui.set_view_start(5.0);
    ui.set_view_end(15.0);
    ui.set_play_position(6.0);
    ui.show().unwrap();
    assert!((played_fraction(&ui) - 0.1).abs() < 0.001);
    ui.set_playing(true);
    ui.set_playback_smooth(true);
    let mut previous = played_fraction(&ui);
    for elapsed_ms in [16, 32, 48, 64] {
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(16));
        let fraction = played_fraction(&ui);
        assert!(fraction > previous, "Playback should move on every frame");
        assert!((fraction - (0.1 + elapsed_ms as f32 / 10_000.0)).abs() < 0.0001);
        previous = fraction;
    }
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
    let before_snapshot = played_fraction(&ui);
    // A slightly delayed engine snapshot must preserve the displayed position.
    ui.set_play_position(6.06);
    assert!((played_fraction(&ui) - before_snapshot).abs() < 0.0001);
    let played = ElementHandle::find_by_accessible_label(&ui, "Played waveform region")
        .next()
        .unwrap();
    assert_eq!(
        played.accessible_value().unwrap().parse::<f32>().unwrap(),
        6.06
    );
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(16));
    let after_snapshot = played_fraction(&ui);
    assert!(after_snapshot > before_snapshot);
    assert!((after_snapshot - 0.10802).abs() < 0.0001);

    // Identical snapshots must not restart prediction when output has stalled.
    ui.set_playback_smooth(false);
    ui.set_play_position(8.0);
    ui.set_playback_smooth(true);
    assert!((played_fraction(&ui) - 0.3).abs() < 0.0001);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(80));
    assert!((played_fraction(&ui) - 0.308).abs() < 0.0001);
    ui.set_play_position(8.0);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(50));
    assert!((played_fraction(&ui) - 0.31).abs() < 0.0001);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(200));
    assert!((played_fraction(&ui) - 0.31).abs() < 0.0001);
    ui.hide().unwrap();
}

#[test]
fn playback_prediction_uses_confirmed_rate_and_transport_jumps_are_immediate() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_audio_ready(true);
    ui.set_play_duration(20.0);
    ui.set_view_start(5.0);
    ui.set_view_end(15.0);
    ui.set_playing(true);
    ui.show().unwrap();
    for rate in [0.25, 4.0] {
        ui.set_playback_smooth(false);
        ui.set_play_position(6.0);
        ui.set_confirmed_playback_rate(rate);
        ui.set_playback_smooth(true);
        assert!((played_fraction(&ui) - 0.1).abs() < 0.0001);
        for elapsed_ms in [16, 32, 48] {
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(16));
            let expected = 0.1 + elapsed_ms as f32 / 10_000.0 * rate;
            assert!((played_fraction(&ui) - expected).abs() < 0.0001);
        }
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(52));
        let bounded = 0.1 + 0.01 * rate;
        assert!((played_fraction(&ui) - bounded).abs() < 0.0001);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(50));
        assert!((played_fraction(&ui) - bounded).abs() < 0.0001);
    }

    ui.set_playback_smooth(false);
    ui.set_play_position(14.0);
    assert!((played_fraction(&ui) - 0.9).abs() < 0.0001);
    ui.set_playback_smooth(true);
    assert!((played_fraction(&ui) - 0.9).abs() < 0.0001);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(16));
    assert!(played_fraction(&ui) > 0.9);
    ui.set_playing(false);
    assert!((played_fraction(&ui) - 0.9).abs() < 0.0001);
    ui.set_play_position(7.0);
    assert!((played_fraction(&ui) - 0.2).abs() < 0.0001);
    ui.set_playing(true);
    assert!((played_fraction(&ui) - 0.2).abs() < 0.0001);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(16));
    assert!(played_fraction(&ui) > 0.2);
    // Loop-back and Stop are discontinuities and must not retain extrapolation.
    ui.set_play_position(6.0);
    assert!((played_fraction(&ui) - 0.1).abs() < 0.0001);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(16));
    assert!(played_fraction(&ui) > 0.1);
    ui.set_playing(false);
    ui.set_play_position(0.0);
    assert!(played_fraction(&ui).abs() < 0.0001);
    ui.set_playback_smooth(false);
    ui.set_playing(false);
    ui.set_play_position(0.0);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(200));
    assert!(played_fraction(&ui).abs() < 0.0001);
    ui.hide().unwrap();
}

#[test]
fn server_mode_edits_annotations_but_keeps_structural_writes_disabled() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_has_selection(true);
    ui.set_inspector_visible(true);
    ui.set_remote_mode(true);
    ui.show().unwrap();
    let enabled = |label: &str| {
        // Skip plain caption texts that share the control's label.
        ElementHandle::find_by_accessible_label(&ui, label)
            .find(|element| element.accessible_role() != Some(AccessibleRole::Text))
            .unwrap_or_else(|| panic!("missing {label}"))
            .accessible_enabled()
    };
    let inspector = ["Add to favorites", "Tags, comma separated"];
    // Annotations are saved to the server, so the inspector stays editable.
    for label in inspector {
        assert_eq!(enabled(label), Some(true), "{label}");
    }
    assert!(!ui.get_notes_visible());
    for label in ["Annotation color", "Notes"] {
        assert!(
            ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .is_none()
        );
    }
    assert!(!ui.get_source_metadata_visible());
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Source Metadata")
            .next()
            .is_none()
    );
    for label in ["+  Source Metadata / SMED", "File path"] {
        assert!(
            ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .is_some()
        );
    }
    click_label(&ui, "Add to favorites");
    assert!(ui.get_edit_favorite());
    assert!(!ui.get_metadata_dirty());
    click_label(&ui, "Remove from favorites");
    assert!(!ui.get_edit_favorite());
    let inspector_scroll = ElementHandle::find_by_element_id(&ui, "AppWindow::inspector-scroll")
        .next()
        .unwrap();
    let origin = inspector_scroll.absolute_position();
    let size = inspector_scroll.size();
    let inspector_position =
        slint::LogicalPosition::new(origin.x + size.width - 2.0, origin.y + 8.0);
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: inspector_position,
        delta_x: 0.0,
        delta_y: -5000.0,
    });
    click_label(&ui, "+  Notes");
    assert!(ui.get_notes_visible());
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: inspector_position,
        delta_x: 0.0,
        delta_y: -5000.0,
    });
    assert_eq!(enabled("Notes"), Some(true));
    ui.set_selected_id("42".into());
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
    assert!(!ui.get_notes_visible());
    let row = AudioRow {
        id: "42".into(),
        name: "Remote.wav".into(),
        ..Default::default()
    };
    let popup = slint::LogicalPosition::new(380.0, 280.0);
    ui.invoke_show_file_menu(row.clone(), popup);
    let actions = Rc::new(RefCell::new(Vec::new()));
    let observed = actions.clone();
    ui.on_file_action_requested(move |id, action| observed.borrow_mut().push((id, action)));
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Add to favorites (read-only in server mode)")
            .next()
            .is_none()
    );
    for label in [
        "Add to favorites",
        "Repair file reference… (read-only in server mode)",
        "Remove from library… (read-only in server mode)",
    ] {
        assert!(
            ElementHandle::find_by_accessible_label(&ui, label)
                .next()
                .is_some(),
            "{label}"
        );
    }
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Remove from library…")
            .next()
            .is_none()
    );
    let remove = ElementHandle::find_by_accessible_label(
        &ui,
        "Remove from library… (read-only in server mode)",
    )
    .next()
    .unwrap();
    let origin = remove.absolute_position();
    let size = remove.size();
    let position = slint::LogicalPosition::new(
        popup.x + origin.x + size.width / 2.0,
        popup.y + origin.y + size.height / 2.0,
    );
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: slint::platform::PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: slint::platform::PointerEventButton::Left,
    });
    assert!(
        actions.borrow().is_empty(),
        "disabled server-mode items must not dispatch"
    );
    let escape = || {
        ui.window().dispatch_event(WindowEvent::KeyPressed {
            text: slint::platform::Key::Escape.into(),
        });
        ui.window().dispatch_event(WindowEvent::KeyReleased {
            text: slint::platform::Key::Escape.into(),
        });
    };
    escape();
    // A server that does not let this PC manage: still greyed, with the server's reason.
    let refused = "Remove from library… (management is off on the server: manage_mode = off)";
    ui.set_server_manage_note("management is off on the server: manage_mode = off".into());
    ui.invoke_show_file_menu(row.clone(), popup);
    let click_item = |label: &str| {
        let item = ElementHandle::find_by_accessible_label(&ui, label)
            .next()
            .unwrap_or_else(|| panic!("missing {label}"));
        let origin = item.absolute_position();
        let size = item.size();
        let position = slint::LogicalPosition::new(
            popup.x + origin.x + size.width / 2.0,
            popup.y + origin.y + size.height / 2.0,
        );
        ui.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position,
            button: slint::platform::PointerEventButton::Left,
        });
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position,
            button: slint::platform::PointerEventButton::Left,
        });
    };
    click_item(refused);
    assert!(
        actions.borrow().is_empty(),
        "still greyed without can_manage"
    );
    escape();
    // The active server lets this PC manage: the removal is offered and dispatched.
    ui.set_server_can_manage(true);
    ui.set_server_manage_note("".into());
    ui.invoke_show_file_menu(row, popup);
    click_item("Remove from library…");
    {
        let actions = actions.borrow();
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!((actions[0].0.as_str(), actions[0].1), ("42", 21));
    }
    ui.set_server_can_manage(false);
    ui.set_remote_mode(false);
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: inspector_position,
        delta_x: 0.0,
        delta_y: 5000.0,
    });
    for label in inspector {
        assert_eq!(enabled(label), Some(true), "{label}");
    }
    ui.hide().unwrap();
}

#[test]
fn dragging_a_result_row_requests_drag_out_once_and_progress_can_be_cancelled() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_rows(ModelRc::new(VecModel::from(vec![AudioRow {
        id: "42".into(),
        name: "Drag me.wav".into(),
        ..Default::default()
    }])));
    ui.set_audition_play_on_single_click(true);
    let plays = Rc::new(RefCell::new(Vec::new()));
    let observed = plays.clone();
    ui.on_row_clicked(move |_, _, _, play| observed.borrow_mut().push(play));
    ui.on_audition_requested(|_| panic!("Dragging must not audition a result"));
    ui.show().unwrap();
    let requests = Rc::new(RefCell::new(Vec::new()));
    let observed = requests.clone();
    ui.on_drag_out_requested(move |id| observed.borrow_mut().push(id.to_string()));
    let start = result_row_position(&ui, "Drag me.wav");
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position: start });
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: start,
        button: slint::platform::PointerEventButton::Left,
    });
    // Below the threshold: still a click, no drag.
    ui.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(start.x + 3.0, start.y),
    });
    assert!(requests.borrow().is_empty());
    for step in 1..4 {
        ui.window().dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(start.x + 10.0 * step as f32, start.y + 2.0),
        });
    }
    assert_eq!(
        *requests.borrow(),
        vec!["42".to_string()],
        "one request per press"
    );
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position: start,
        button: slint::platform::PointerEventButton::Left,
    });
    assert!(
        plays.borrow().iter().all(|play| !play),
        "Dragging must not play"
    );

    let cancelled = Rc::new(RefCell::new(0));
    let counter = cancelled.clone();
    ui.on_drag_cancel_requested(move || *counter.borrow_mut() += 1);
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Cancel drag")
            .next()
            .is_none()
    );
    ui.set_drag_progress("Preparing drag 1/2: Drag me.wav 40%".into());
    ui.set_drag_preparing(true);
    assert_eq!(
        ElementHandle::find_by_accessible_label(&ui, "Application status")
            .next()
            .expect("the native status footer")
            .accessible_description()
            .as_deref(),
        Some("Preparing drag 1/2: Drag me.wav 40%")
    );
    ElementHandle::find_by_accessible_label(&ui, "Cancel drag")
        .next()
        .expect("cancel button")
        .invoke_accessible_default_action();
    assert_eq!(*cancelled.borrow(), 1);
    ui.hide().unwrap();
}

fn source_rows(server_active: bool) -> ModelRc<SourceRow> {
    ModelRc::new(VecModel::from(vec![
        SourceRow {
            id: "local".into(),
            name: "Local library".into(),
            subtitle: "D:/AudioLib/library.db".into(),
            kind: 0,
            active: !server_active,
            status: "".into(),
            status_kind: 0,
        },
        SourceRow {
            id: "home".into(),
            name: "Home Mac".into(),
            subtitle: "http://server.example.lan:8799".into(),
            kind: 1,
            active: server_active,
            status: "not tested".into(),
            status_kind: 0,
        },
    ]))
}

fn has_label(ui: &AppWindow, label: &str) -> bool {
    ElementHandle::find_by_accessible_label(ui, label)
        .next()
        .is_some()
}

#[cfg(windows)]
#[test]
#[ignore = "requires an interactive Windows desktop and the real Slint backend"]
fn real_windows_connection_editor_accepts_pointer_and_keyboard() {
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1440.0, 900.0));
    ui.set_sm_sources(source_rows(false));
    ui.show().unwrap();
    let opening_timer = slint::Timer::default();
    let opening_ui = ui.as_weak();
    opening_timer.start(
        slint::TimerMode::SingleShot,
        Duration::from_millis(500),
        move || {
            let ui = opening_ui.upgrade().unwrap();
            ui.invoke_open_data_source();
            ui.invoke_sm_select_row(-1);
        },
    );
    let pointer_ui = ui.as_weak();
    let pointer_timer = slint::Timer::default();
    pointer_timer.start(
        slint::TimerMode::SingleShot,
        Duration::from_millis(1000),
        move || {
            let ui = pointer_ui.upgrade().unwrap();
            click_connection_field(&ui, "Server profile name");
        },
    );
    // Real mouse and keyboard events arrive on separate event-loop turns.
    // Sending both in one callback hides a timer that repeatedly steals focus.
    let typing_ui = ui.as_weak();
    let typing_timer = slint::Timer::default();
    typing_timer.start(
        slint::TimerMode::SingleShot,
        Duration::from_millis(1100),
        move || {
            let ui = typing_ui.upgrade().unwrap();
            send_keys(&ui, &["Windows input".into()]);
        },
    );
    let closing_ui = ui.as_weak();
    let closing_timer = slint::Timer::default();
    closing_timer.start(
        slint::TimerMode::SingleShot,
        Duration::from_millis(1200),
        move || {
            let ui = closing_ui.upgrade().unwrap();
            ui.hide().unwrap();
            slint::quit_event_loop().unwrap();
        },
    );
    slint::run_event_loop().unwrap();
    assert_eq!(ui.get_ds_name(), "Windows input");
}

#[test]
fn source_connection_fields_accept_pointer_focus_and_keyboard_edits() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        for (width, height) in [(1080.0, 700.0), (1440.0, 900.0)] {
            let ui = AppWindow::new().unwrap();
            ui.window().set_size(slint::LogicalSize::new(width, height));
            ui.set_chinese(chinese);
            ui.set_sm_sources(source_rows(false));
            ui.set_query("Background query".into());
            ui.set_edit_tags("Background tags".into());
            let saves = Rc::new(RefCell::new(0));
            let observed = saves.clone();
            ui.on_sm_save_requested(move || *observed.borrow_mut() += 1);
            ui.show().unwrap();
            click_menu_item(
                &ui,
                if chinese { "音效库" } else { "Library" },
                if chinese {
                    "音效库管理…"
                } else {
                    "Manage sound library…"
                },
            );
            ui.invoke_sm_select_row(-1);
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
            click_connection_field(
                &ui,
                if chinese {
                    "服务器配置名称"
                } else {
                    "Server profile name"
                },
            );
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(100));
            send_keys(&ui, &["Home server".into()]);
            assert_eq!(ui.get_ds_name(), "Home server");
            assert!(ui.get_ds_dirty());
            click_connection_field(
                &ui,
                if chinese {
                    "服务器地址"
                } else {
                    "Server URL"
                },
            );
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(100));
            send_keys(&ui, &["http://127.0.0.1:18790".into()]);
            assert_eq!(ui.get_ds_server_url(), "http://127.0.0.1:18790");
            click_label(
                &ui,
                if chinese {
                    "域名 + 端口"
                } else {
                    "Domain + port"
                },
            );
            for (cn, en, text) in [
                ("服务器域名或 IP", "Server domain or IP", "127.0.0.1"),
                ("端口", "Port", "18790"),
                ("路径前缀（可选）", "Path prefix (optional)", "/sounds"),
                ("访问令牌", "Access token", "isolated-test-token"),
            ] {
                click_connection_field(&ui, if chinese { cn } else { en });
                i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(100));
                send_keys(&ui, &[text.into()]);
            }
            assert_eq!(ui.get_ds_host(), "127.0.0.1");
            assert_eq!(ui.get_ds_port(), "18790");
            assert_eq!(ui.get_ds_prefix(), "/sounds");
            assert_eq!(ui.get_ds_token(), "isolated-test-token");
            ui.set_ds_applying(true);
            send_keys(&ui, &["ignored".into()]);
            assert_eq!(ui.get_ds_token(), "isolated-test-token");
            ui.set_ds_applying(false);
            click_label(
                &ui,
                if chinese {
                    "保存为新服务器"
                } else {
                    "Save new server"
                },
            );
            assert_eq!(*saves.borrow(), 1);
            ui.set_ds_dirty(false);
            ui.invoke_close_library_manager();
            ui.invoke_open_global_settings(3);
            ui.invoke_focus_settings_first();
            send_keys(&ui, &[slint::platform::Key::Control.into(), "a".into()]);
            send_keys(&ui, &["90".into()]);
            assert_eq!(ui.get_ds_poll_interval(), "90");
            assert!(ui.get_shared_sync_dirty());
            assert!(!ui.get_ds_dirty());
            ui.set_shared_sync_busy(true);
            send_keys(&ui, &["ignored".into()]);
            assert_eq!(ui.get_ds_poll_interval(), "90");
            ui.set_shared_sync_busy(false);
            assert_eq!(ui.get_query(), "Background query");
            assert_eq!(ui.get_edit_tags(), "Background tags");
            ui.hide().unwrap();
        }
    }
}

/// Scroll the connection field into view and click its visible center.
pub(crate) fn click_connection_field(ui: &AppWindow, label: &str) {
    let wrapper = ElementHandle::find_by_element_type_name(ui, "ThemedLineEdit")
        .find(|element| {
            let label = label.to_owned();
            element
                .query_descendants()
                .match_predicate(move |child| {
                    child.accessible_label().is_some_and(|value| value == label)
                })
                .find_first()
                .is_some()
        })
        .unwrap_or_else(|| panic!("Missing input wrapper: {label}"));
    let scroll = ElementHandle::find_by_element_id(ui, "AppWindow::connection-scroll")
        .next()
        .unwrap();
    let top = scroll.absolute_position().y + 4.0;
    let bottom = scroll.absolute_position().y + scroll.size().height - 4.0;
    let field_top = wrapper.absolute_position().y;
    let field_bottom = field_top + wrapper.size().height;
    if field_top < top {
        scroll.scroll(0.0, top - field_top);
    } else if field_bottom > bottom {
        scroll.scroll(0.0, bottom - field_bottom);
    }
    let origin = wrapper.absolute_position();
    let size = wrapper.size();
    click_at(
        ui,
        slint::LogicalPosition::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0),
    );
}

#[test]
fn unified_source_window_database_controls_follow_the_selected_server() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: false,
            renderer_name: Some("software".into()),
        },
    )))
    .unwrap();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
    ui.set_remote_mode(true);
    ui.set_sm_sources(source_rows(true));
    ui.invoke_open_library(0);
    ui.set_sm_selected(1);
    ui.show().unwrap();
    ui.set_sm_wave_supported(true);
    ui.set_sm_wave_can_change(true);
    ui.set_vendor_import_available(true);
    let changes = Rc::new(RefCell::new(Vec::new()));
    let observed = changes.clone();
    ui.on_sm_legacy_setting(move |value| observed.borrow_mut().push(value));
    for chinese in [false, true] {
        ui.set_chinese(chinese);
        let (tab, legacy, migration) = if chinese {
            ("数据库与后台", "为旧客户端提供兼容快照", "数据库迁移…")
        } else {
            (
                "Database & jobs",
                "Serve snapshots to older clients",
                "Database migration…",
            )
        };
        ui.set_sm_page(0);
        click_label(&ui, tab);
        assert_eq!(ui.get_sm_page(), 3);
        assert!(has_label(&ui, migration));
        ui.set_sm_db_legacy_supported(false);
        assert!(!has_label(&ui, legacy));
        ui.set_sm_db_legacy_supported(true);
        ui.set_sm_db_stat_supported(true);
        ui.set_sm_db_legacy(false);
        ui.set_sm_db_can_change(false);
        changes.borrow_mut().clear();
        click_label(&ui, legacy);
        assert!(changes.borrow().is_empty());
        ui.set_sm_db_can_change(true);
        click_label(&ui, legacy);
        assert_eq!(*changes.borrow(), [1]);
        if let Some(directory) = std::env::var_os("AUDIOLIB_SERVER_SETTINGS_SNAPSHOTS") {
            let pixels = ui.window().take_snapshot().unwrap();
            image::save_buffer(
                std::path::Path::new(&directory).join(format!("database-{chinese}.png")),
                pixels.as_bytes(),
                pixels.width(),
                pixels.height(),
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
        ui.set_sm_sources(source_rows(false));
        assert!(!has_label(&ui, legacy));
        assert!(!has_label(&ui, migration));
        ui.set_sm_sources(source_rows(true));
    }
}

#[test]
fn unified_source_window_lists_sources_and_shows_server_pages_in_both_languages() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
    let calls = Rc::new(RefCell::new(Vec::<String>::new()));
    let observed = calls.clone();
    ui.on_sm_open_requested(move |focus| observed.borrow_mut().push(format!("open {focus}")));
    let observed = calls.clone();
    ui.on_sm_source_selected(move |index| observed.borrow_mut().push(format!("select {index}")));
    let observed = calls.clone();
    ui.on_sm_page_selected(move |page| observed.borrow_mut().push(format!("page {page}")));
    let observed = calls.clone();
    ui.on_sm_switch_requested(move || observed.borrow_mut().push("switch".into()));
    let observed = calls.clone();
    ui.on_sm_delete_requested(move || observed.borrow_mut().push("delete".into()));
    let observed = calls.clone();
    ui.on_sm_add_requested(move || observed.borrow_mut().push("add".into()));
    ui.show().unwrap();
    for chinese in [false, true] {
        ui.set_chinese(chinese);
        ui.set_sm_sources(source_rows(false));
        ui.set_sm_selected(0);
        ui.set_sm_page(0);
        ui.set_ds_dirty(false);
        calls.borrow_mut().clear();
        let (file, item) = if chinese {
            ("音效库", "音效库管理…")
        } else {
            ("Library", "Manage sound library…")
        };
        click_menu_item(&ui, file, item);
        assert!(ui.get_library_visible());
        assert_eq!(&*calls.borrow(), &["open 1"]);
        // Local mode: the library management content shows for the local row.
        assert!(has_label(
            &ui,
            if chinese {
                "添加文件夹…"
            } else {
                "Add folder…"
            }
        ));
        assert!(!has_label(
            &ui,
            if chinese {
                "测试连接"
            } else {
                "Test connection"
            }
        ));
        // Server settings open the first saved profile without unimplemented WebDAV controls.
        click_label(
            &ui,
            if chinese {
                "服务器设置"
            } else {
                "Server settings"
            },
        );
        assert_eq!(ui.get_sm_selected(), 1);
        assert_eq!(ui.get_sm_page(), 0);
        assert!(has_label(
            &ui,
            if chinese {
                "测试连接"
            } else {
                "Test connection"
            }
        ));
        let webdav_user = if chinese {
            "WebDAV 用户名"
        } else {
            "WebDAV user"
        };
        assert!(!has_label(&ui, webdav_user));
        let placeholder = if chinese {
            "WebDAV 设置（功能未开发）"
        } else {
            "WebDAV settings (not developed)"
        };
        assert!(!has_label(&ui, placeholder));
        assert!(!ui.get_ds_dirty());
        // Not active: the switch action is offered; unsaved edits turn it into save + switch.
        click_label(
            &ui,
            if chinese {
                "切换到此数据源"
            } else {
                "Switch to this source"
            },
        );
        ui.set_ds_dirty(true);
        assert!(has_label(
            &ui,
            if chinese {
                "保存并切换"
            } else {
                "Save and switch"
            }
        ));
        ui.set_ds_dirty(false);
        // 服务器音效库 (management controls are covered by the gating test).
        click_label(
            &ui,
            if chinese {
                "目录与扫描"
            } else {
                "Roots and scans"
            },
        );
        assert_eq!(ui.get_sm_page(), 1);
        assert!(has_label(
            &ui,
            if chinese {
                "开始扫描…"
            } else {
                "Start a scan…"
            }
        ));
        assert!(has_label(
            &ui,
            if chinese {
                "扫描历史（最近 20 次）"
            } else {
                "Scan history (latest 20)"
            }
        ));
        // Deleting asks inline first.
        click_label(
            &ui,
            if chinese {
                "删除此服务器配置…"
            } else {
                "Delete this server profile…"
            },
        );
        assert!(ui.get_sm_confirm_delete());
        click_label(
            &ui,
            if chinese {
                "确认移除"
            } else {
                "Confirm removal"
            },
        );
        assert!(!ui.get_sm_confirm_delete());
        click_label(
            &ui,
            if chinese {
                "＋ 添加源"
            } else {
                "+ Add source"
            },
        );
        click_label(
            &ui,
            if chinese {
                "服务器音效库…"
            } else {
                "Server library…"
            },
        );
        assert_eq!(ui.get_sm_selected(), -1);
        assert!(has_label(
            &ui,
            if chinese {
                "保存为新服务器"
            } else {
                "Save new server"
            }
        ));
        assert_eq!(
            &*calls.borrow(),
            &["open 1", "select 1", "switch", "page 1", "delete", "add"]
        );
        // The active profile cannot be deleted and offers no switch.
        ui.set_sm_sources(source_rows(true));
        ui.set_sm_selected(1);
        ui.set_sm_page(0);
        assert!(!has_label(
            &ui,
            if chinese {
                "切换到此数据源"
            } else {
                "Switch to this source"
            }
        ));
        click_label(
            &ui,
            if chinese {
                "删除此服务器配置…"
            } else {
                "Delete this server profile…"
            },
        );
        assert!(!ui.get_sm_confirm_delete(), "the active profile stays");
        send_keys(&ui, &[slint::platform::Key::Escape.into()]);
        assert!(!ui.get_library_visible());
    }
    ui.hide().unwrap();
}

#[test]
fn local_source_chooser_and_multiple_local_rows_keep_their_own_controls() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
        ui.set_chinese(chinese);
        let mut sources = source_rows(false).iter().collect::<Vec<_>>();
        sources.insert(
            1,
            SourceRow {
                id: "local-foley".into(),
                name: "Foley".into(),
                subtitle: "D:/Sounds/Foley.db".into(),
                kind: 0,
                ..Default::default()
            },
        );
        ui.set_sm_sources(ModelRc::new(VecModel::from(sources)));
        ui.set_sm_local_count(2);
        let local_adds = Rc::new(RefCell::new(0));
        let observed = local_adds.clone();
        let weak = ui.as_weak();
        ui.on_sm_local_add_requested(move || {
            *observed.borrow_mut() += 1;
            let ui = weak.upgrade().unwrap();
            ui.set_sm_local_form(true);
            ui.set_sm_local_editing(false);
            ui.set_sm_local_pregenerate(true);
        });
        let weak = ui.as_weak();
        ui.on_sm_source_selected(move |index| {
            weak.upgrade().unwrap().set_sm_local_default(index == 0);
        });
        let deletions = Rc::new(RefCell::new(0));
        let observed = deletions.clone();
        ui.on_sm_delete_requested(move || *observed.borrow_mut() += 1);
        ui.show().unwrap();
        ui.invoke_open_library(0);
        let add = if chinese {
            "＋ 添加源"
        } else {
            "+ Add source"
        };
        let local = if chinese {
            "本地音效库路径…"
        } else {
            "Local library path…"
        };
        click_label(&ui, add);
        click_label(&ui, local);
        assert_eq!(*local_adds.borrow(), 1);
        assert!(ui.get_sm_local_form() && ui.get_sm_local_pregenerate());
        assert_eq!(
            ui.get_sm_selected(),
            0,
            "a draft keeps its real source selection"
        );
        assert!(!ui.get_sm_add_choice());
        click_label(&ui, if chinese { "取消" } else { "Cancel" });
        assert!(!ui.get_sm_local_form());

        ui.invoke_sm_select_row(1);
        assert!(!has_label(
            &ui,
            if chinese {
                "测试连接"
            } else {
                "Test connection"
            }
        ));
        assert!(has_label(
            &ui,
            if chinese {
                "编辑音效库…"
            } else {
                "Edit library…"
            }
        ));
        let remove = if chinese {
            "移除此本地音效库…"
        } else {
            "Remove this local library…"
        };
        click_label(&ui, remove);
        assert!(ui.get_sm_confirm_delete());
        click_label(&ui, if chinese { "取消" } else { "Keep" });
        ui.invoke_sm_select_row(0);
        assert!(!has_label(&ui, remove), "default has no removal action");
        assert_eq!(*deletions.borrow(), 0);

        click_label(
            &ui,
            if chinese {
                "服务器设置"
            } else {
                "Server settings"
            },
        );
        assert_eq!(ui.get_sm_selected(), 2, "server tab skips every local row");
        assert!(has_label(
            &ui,
            if chinese {
                "测试连接"
            } else {
                "Test connection"
            }
        ));
        ui.set_ds_dirty(true);
        click_label(&ui, add);
        click_label(&ui, local);
        assert_eq!(ui.get_sm_pending_select(), -4);
        assert_eq!(
            *local_adds.borrow(),
            1,
            "dirty connection prompts before local creation"
        );
        click_label(&ui, if chinese { "放弃修改" } else { "Discard" });
        assert_eq!(*local_adds.borrow(), 2);
        assert!(ui.get_sm_local_form() && !ui.get_ds_dirty());
        assert_eq!(ui.get_sm_selected(), 2);
        ui.hide().unwrap();
    }
}

#[test]
fn local_source_switch_remains_clickable_during_server_sync_in_both_languages() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
        ui.set_chinese(chinese);
        ui.set_sm_sources(source_rows(true));
        ui.set_sm_selected(1);
        ui.set_remote_mode(true);
        ui.set_ds_syncing(true);
        let switches = Rc::new(RefCell::new(0));
        let observed = switches.clone();
        ui.on_sm_switch_requested(move || *observed.borrow_mut() += 1);
        ui.show().unwrap();
        ui.invoke_open_library(0);
        click_label(
            &ui,
            if chinese {
                "本地设置"
            } else {
                "Local settings"
            },
        );
        assert_eq!(ui.get_sm_selected(), 0);
        let label = if chinese {
            "切换到此数据源"
        } else {
            "Switch to this source"
        };
        let action = ElementHandle::find_by_accessible_label(&ui, label)
            .next()
            .unwrap();
        assert_eq!(action.accessible_enabled(), Some(true));
        click_label(&ui, label);
        assert_eq!(*switches.borrow(), 1);
        // Other library operations and a settings write still own their gate.
        ui.set_library_busy(true);
        click_label(&ui, label);
        ui.set_library_busy(false);
        ui.set_ds_applying(true);
        click_label(&ui, label);
        assert_eq!(*switches.borrow(), 1);
        // A saved server activation can be abandoned before its provider opens.
        ui.set_library_busy(true);
        ui.set_ds_source_syncing(true);
        ui.set_sm_selected(1);
        click_label(
            &ui,
            if chinese {
                "本地设置"
            } else {
                "Local settings"
            },
        );
        assert_eq!(ui.get_sm_selected(), 0);
        click_label(&ui, label);
        assert_eq!(*switches.borrow(), 2);
        ui.hide().unwrap();
    }
}

#[test]
fn keyboard_can_escape_a_pending_server_activation_past_other_profiles() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        let ui = AppWindow::new().unwrap();
        ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
        ui.set_chinese(chinese);
        ui.set_remote_mode(true);
        let existing = source_rows(true);
        let mut sources = (0..existing.row_count())
            .map(|index| existing.row_data(index).unwrap())
            .collect::<Vec<_>>();
        sources[1].active = false;
        sources.push(SourceRow {
            id: "other".into(),
            name: "Other server".into(),
            kind: 1,
            active: true,
            ..Default::default()
        });
        ui.set_sm_sources(ModelRc::new(VecModel::from(sources)));
        ui.set_sm_selected(2);
        let switches = Rc::new(RefCell::new(0));
        let observed = switches.clone();
        ui.on_sm_switch_requested(move || *observed.borrow_mut() += 1);
        ui.show().unwrap();
        ui.invoke_open_library(0);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
        click_label(&ui, "● Other server");
        ui.set_ds_syncing(true);
        ui.set_ds_applying(true);
        ui.set_library_busy(true);
        ui.set_ds_source_syncing(true);
        send_keys(&ui, &[slint::platform::Key::UpArrow.into()]);
        assert_eq!(ui.get_sm_selected(), 0, "skip unavailable server profiles");
        send_keys(&ui, &[slint::platform::Key::DownArrow.into()]);
        assert_eq!(ui.get_sm_selected(), 0);
        send_keys(&ui, &[slint::platform::Key::Tab.into()]);
        send_keys(&ui, &[slint::platform::Key::Return.into()]);
        assert_eq!(*switches.borrow(), 1, "keyboard activates local recovery");
        // Provider opening and settings persistence still block keyboard actions.
        ui.set_ds_source_syncing(false);
        send_keys(&ui, &[slint::platform::Key::Return.into()]);
        assert_eq!(*switches.borrow(), 1);
        ui.hide().unwrap();
    }
}

#[test]
fn library_manager_close_and_escape_preserve_unsaved_server_settings() {
    i_slint_backend_testing::init_no_event_loop();
    for chinese in [false, true] {
        for escape in [false, true] {
            let ui = AppWindow::new().unwrap();
            ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
            ui.set_chinese(chinese);
            ui.set_sm_sources(source_rows(false));
            ui.show().unwrap();
            ui.invoke_open_library(0);
            ui.set_sm_selected(1);
            ui.set_sm_page(0);
            ui.set_ds_name("Unsaved server".into());
            ui.set_ds_dirty(true);
            let saves = Rc::new(RefCell::new(Vec::new()));
            let observed = saves.clone();
            ui.on_sm_pending_save_requested(move |target| observed.borrow_mut().push(target));
            if escape {
                send_keys(&ui, &[slint::platform::Key::Escape.into()]);
            } else {
                click_label(&ui, if chinese { "关闭" } else { "Close" });
            }
            assert!(ui.get_library_visible());
            assert_eq!(ui.get_sm_pending_select(), -3);
            // Escape cancels the question, retaining the draft and its owner.
            send_keys(&ui, &[slint::platform::Key::Escape.into()]);
            assert_eq!(ui.get_sm_pending_select(), -2);
            assert!(ui.get_library_visible() && ui.get_ds_dirty());
            assert_eq!(ui.get_ds_name(), "Unsaved server");
            assert_eq!(ui.get_sm_selected(), 1);
            ui.invoke_close_library_manager();
            click_label(&ui, if chinese { "取消" } else { "Cancel" });
            assert_eq!(ui.get_sm_pending_select(), -2);
            assert!(ui.get_library_visible() && ui.get_ds_dirty());
            ui.invoke_close_library_manager();
            click_label(&ui, if chinese { "保存" } else { "Save" });
            assert_eq!(&*saves.borrow(), &[-3]);
            assert!(ui.get_library_visible(), "wait for the controller save");
            ui.set_ds_applying(true);
            click_label(&ui, if chinese { "放弃修改" } else { "Discard" });
            send_keys(&ui, &[slint::platform::Key::Escape.into()]);
            assert!(ui.get_library_visible() && ui.get_ds_dirty());
            ui.set_ds_applying(false);
            click_label(&ui, if chinese { "放弃修改" } else { "Discard" });
            assert!(!ui.get_library_visible());
            assert!(!ui.get_ds_dirty());
            assert_eq!(ui.get_sm_pending_select(), -2);
            assert_eq!(ui.get_sm_selected(), 1, "discard must not add a server");
            ui.hide().unwrap();
        }
    }
}

#[test]
fn unified_source_window_keeps_keyboard_focus_out_of_hidden_local_content() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
    ui.show().unwrap();
    // Server mode, active server on 服务器音效库: the local content is hidden.
    ui.set_remote_mode(true);
    ui.set_sm_sources(source_rows(true));
    ui.invoke_open_library(0);
    ui.set_sm_selected(1);
    ui.set_sm_page(1);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
    send_keys(
        &ui,
        &[
            slint::platform::Key::Shift.into(),
            slint::platform::Key::Tab.into(),
        ],
    );
    send_keys(&ui, &[slint::platform::Key::Return.into()]);
    assert!(
        !ui.get_advanced_maintenance_visible(),
        "reverse Tab must not reach the hidden maintenance toggle"
    );
    ui.hide().unwrap();
}

#[test]
fn unified_source_window_prompts_for_unsaved_edits_and_moves_with_arrow_keys() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
    let calls = Rc::new(RefCell::new(Vec::<String>::new()));
    let observed = calls.clone();
    ui.on_sm_source_selected(move |index| observed.borrow_mut().push(format!("select {index}")));
    let observed = calls.clone();
    ui.on_sm_add_requested(move || observed.borrow_mut().push("add".into()));
    let observed = calls.clone();
    ui.on_sm_save_requested(move || observed.borrow_mut().push("save".into()));
    let observed = calls.clone();
    ui.on_sm_pending_save_requested(move |index| {
        observed.borrow_mut().push(format!("pending-save {index}"))
    });
    ui.show().unwrap();
    for chinese in [false, true] {
        ui.set_chinese(chinese);
        ui.set_remote_mode(false);
        ui.set_sm_sources(source_rows(false));
        ui.invoke_open_library(0);
        ui.set_sm_selected(1);
        ui.set_sm_page(0);
        ui.set_ds_dirty(false);
        calls.borrow_mut().clear();
        // Switching settings with unsaved connection edits asks first and stays put.
        ui.set_ds_dirty(true);
        click_label(
            &ui,
            if chinese {
                "本地设置"
            } else {
                "Local settings"
            },
        );
        assert_eq!(ui.get_sm_pending_select(), 0);
        assert_eq!(ui.get_sm_selected(), 1);
        assert!(has_label(
            &ui,
            if chinese {
                "连接页有未保存的修改。"
            } else {
                "The connection page has unsaved changes."
            }
        ));
        // [放弃修改] drops the edits and opens the row.
        click_label(&ui, if chinese { "放弃修改" } else { "Discard" });
        assert!(!ui.get_ds_dirty());
        assert_eq!(ui.get_sm_pending_select(), -2);
        assert_eq!(ui.get_sm_selected(), 0);
        // Without edits a row opens at once.
        ui.invoke_sm_select_row(1);
        assert_eq!(ui.get_sm_selected(), 1);
        // Up with edits asks too; [取消] keeps the edits and the row.
        ui.set_ds_dirty(true);
        ui.invoke_sm_step(false);
        assert_eq!(ui.get_sm_pending_select(), 0);
        click_label(&ui, if chinese { "取消" } else { "Cancel" });
        assert_eq!(ui.get_sm_pending_select(), -2);
        assert_eq!(ui.get_sm_selected(), 1);
        assert!(ui.get_ds_dirty());
        // 添加服务器 with edits; [保存] saves first, then opens the new server.
        ui.invoke_sm_select_row(-1);
        assert_eq!(ui.get_sm_pending_select(), -1);
        click_label(&ui, if chinese { "保存" } else { "Save" });
        ui.set_ds_dirty(false);
        ui.set_sm_pending_select(-2);
        assert_eq!(
            &*calls.borrow(),
            &["select 0", "select 1", "pending-save -1"]
        );
        // Up/Down move through the rows once the list has focus.
        calls.borrow_mut().clear();
        click_label(&ui, "○ Home Mac");
        send_keys(&ui, &[slint::platform::Key::UpArrow.into()]);
        assert_eq!(ui.get_sm_selected(), 0);
        send_keys(&ui, &[slint::platform::Key::UpArrow.into()]);
        assert_eq!(ui.get_sm_selected(), 0, "the first row stays");
        send_keys(&ui, &[slint::platform::Key::DownArrow.into()]);
        assert_eq!(ui.get_sm_selected(), 1);
        send_keys(&ui, &[slint::platform::Key::DownArrow.into()]);
        assert_eq!(ui.get_sm_selected(), 1, "the last row stays");
        assert_eq!(&*calls.borrow(), &["select 0", "select 1"]);
        send_keys(&ui, &[slint::platform::Key::Escape.into()]);
        assert!(!ui.get_library_visible());
    }
    ui.hide().unwrap();
}

#[test]
fn unified_source_window_gates_server_scans_and_removals_on_the_active_managed_server() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1080.0, 760.0));
    let calls = Rc::new(RefCell::new(Vec::<String>::new()));
    let observed = calls.clone();
    ui.on_sm_scan_control_requested(move |action| {
        observed.borrow_mut().push(format!("control {action}"))
    });
    let observed = calls.clone();
    ui.on_sm_scan_start_requested(move || observed.borrow_mut().push("start".into()));
    let observed = calls.clone();
    ui.on_sm_remove_records_requested(move || observed.borrow_mut().push("remove".into()));
    let observed = calls.clone();
    ui.on_sm_remove_folder_requested(move || observed.borrow_mut().push("folder".into()));
    ui.show().unwrap();
    for chinese in [false, true] {
        ui.set_chinese(chinese);
        ui.set_remote_mode(true);
        ui.set_sm_sources(source_rows(true));
        ui.set_sm_root_names(ModelRc::new(VecModel::from(vec![
            slint::SharedString::from("SFX"),
        ])));
        ui.set_checked_count(2);
        ui.set_selected_folder_path("/V/SFX/Doors".into());
        ui.set_sm_scan_active(false);
        ui.set_sm_scan_paused(false);
        ui.set_sm_scan_form(false);
        ui.set_sm_confirm(0);
        calls.borrow_mut().clear();
        let start = if chinese {
            "开始扫描…"
        } else {
            "Start a scan…"
        };
        let remove = if chinese {
            "移除已勾选的 2 项…"
        } else {
            "Remove 2 checked records…"
        };
        let folder = if chinese {
            "删除目录记录…"
        } else {
            "Remove folder records…"
        };
        // The server does not allow management from here: grey, with the server's mode.
        ui.set_sm_can_manage(false);
        ui.set_sm_capabilities("manage_mode = lan".into());
        ui.invoke_open_library(0);
        ui.set_sm_selected(1);
        ui.set_sm_page(1);
        assert!(has_label(
            &ui,
            &format!(
                "{} manage_mode = lan",
                if chinese {
                    "服务器不允许本机管理，只能查看。"
                } else {
                    "The server does not allow management from this PC; view only."
                }
            )
        ));
        click_label(&ui, start);
        click_label(&ui, remove);
        assert!(!ui.get_sm_scan_form() && ui.get_sm_confirm() == 0);
        // Allowed: the start form and the inline removal confirmations open.
        ui.set_sm_page(0);
        ui.set_sm_can_manage(true);
        ui.set_sm_page(1);
        click_label(&ui, start);
        assert!(ui.get_sm_scan_form());
        ui.set_sm_scan_form(false);
        click_label(&ui, remove);
        assert_eq!(ui.get_sm_confirm(), 1);
        ui.set_sm_confirm(0);
        click_label(&ui, folder);
        assert_eq!(ui.get_sm_confirm(), 2);
        ui.set_sm_confirm(0);
        // The removal text says only records go and WAV files stay.
        assert!(has_label(
            &ui,
            if chinese {
                "只删除服务器音效库里的记录（含标签、备注等标注），服务器上的 WAV 文件不会改动；重新扫描会以新的 id 把它们加回。扫描进行中不能移除。"
            } else {
                "Only removes records (with their tags and notes) from the server library; WAV files on the server are untouched, and a rescan adds them back with new ids. Not possible while a scan runs."
            }
        ));
        // A running scan: pause / resume / cancel; no new scan or removal.
        ui.set_sm_page(0);
        ui.set_sm_scan_active(true);
        ui.set_sm_page(1);
        click_label(&ui, start);
        click_label(&ui, remove);
        assert!(!ui.get_sm_scan_form() && ui.get_sm_confirm() == 0);
        // 「暂停」/"Pause" is also the player's transport label behind the modal, so the
        // first match is not this button: pause goes through the callback it invokes.
        ui.invoke_sm_scan_control_requested(0);
        ui.set_sm_scan_paused(true);
        click_label(&ui, if chinese { "继续" } else { "Resume" });
        click_label(
            &ui,
            if chinese {
                "取消扫描"
            } else {
                "Cancel scan"
            },
        );
        assert_eq!(&*calls.borrow(), &["control 0", "control 1", "control 2"]);
        // Another (inactive) profile: viewable, managed only after switching to it.
        ui.set_sm_page(0);
        ui.set_sm_scan_active(false);
        ui.set_sm_scan_paused(false);
        ui.set_sm_sources(source_rows(false));
        ui.set_sm_page(1);
        assert!(has_label(
            &ui,
            if chinese {
                "只有当前数据源可以管理；请先切换到此数据源。"
            } else {
                "Only the active source can be managed; switch to this source first."
            }
        ));
        click_label(&ui, start);
        assert!(!ui.get_sm_scan_form());
        send_keys(&ui, &[slint::platform::Key::Escape.into()]);
        assert!(!ui.get_library_visible());
    }
    ui.hide().unwrap();
}

#[test]
fn settings_menu_opens_one_global_dialog_with_the_requested_page() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1080.0, 700.0));
    ui.show().unwrap();
    for chinese in [false, true] {
        ui.set_chinese(chinese);
        let (view, settings, global, search, audio, sync) = if chinese {
            (
                "视图",
                "设置",
                "全局设置…",
                "搜索与任务…",
                "播放与音频…",
                "服务器与同步…",
            )
        } else {
            (
                "View",
                "Settings",
                "Global settings…",
                "Search and tasks…",
                "Audio and playback…",
                "Server and sync…",
            )
        };
        open_menu(&ui, view);
        assert!(
            ElementHandle::find_by_accessible_label(&ui, global)
                .next()
                .is_none(),
            "application preferences are reached through Settings"
        );
        close_menu(&ui);
        for (label, page) in [(global, 1), (search, 2), (audio, 0), (sync, 3)] {
            click_menu_item(&ui, settings, label);
            assert!(ui.get_settings_visible());
            assert_eq!(ui.get_settings_page(), page);
            ui.invoke_request_close_settings();
            assert!(!ui.get_settings_visible());
        }
        send_keys(&ui, &[slint::platform::Key::Control.into(), ",".into()]);
        assert!(ui.get_settings_visible());
        assert_eq!(ui.get_settings_page(), 1);
        ui.invoke_request_close_settings();
    }
    ui.hide().unwrap();
}
