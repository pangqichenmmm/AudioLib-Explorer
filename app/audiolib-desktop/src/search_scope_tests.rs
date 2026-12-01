// app/audiolib-desktop/src/search_scope_tests.rs
//! Activate the real Library menu and inspect its selection after reopening it.
use super::*;
use crate::ui_scale_tests::{init_software_backend, save_snapshot};
use crate::ui_tests::{open_menu, send_keys};
use i_slint_backend_testing::ElementHandle;
use slint::platform::Key;
use std::{cell::Cell, rc::Rc};

#[test]
fn search_scope_menu_tracks_the_active_task_and_reselection() {
    init_software_backend();
    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::LogicalSize::new(1280.0, 800.0));
    let changes = Rc::new(Cell::new(0));
    ui.on_search_scope_changed({
        let changes = changes.clone();
        move || changes.set(changes.get() + 1)
    });
    ui.set_path_search_available(true);
    ui.set_path_index_ready(true);
    ui.show().unwrap();
    let scopes = [
        SearchScope::All,
        SearchScope::Main,
        SearchScope::Filename,
        SearchScope::Path,
    ];
    for chinese in [false, true] {
        ui.set_chinese(chinese);
        ui.set_search_scope_index(search_scope_index(SearchScope::All));
        let labels = if chinese {
            [
                "全部（主字段和目录路径）",
                "主字段（文件名、标签、备注、描述、场景、镜次）",
                "仅文件名",
                "仅目录路径",
            ]
        } else {
            [
                "All (main fields and folder path)",
                "Main fields (filename, tags, notes, description, scene, take)",
                "Filename only",
                "Folder path only",
            ]
        };
        for next in [1, 1, 2, 3, 0] {
            open_menu(&ui, if chinese { "检索" } else { "Search" });
            for key in [Key::DownArrow, Key::DownArrow, Key::RightArrow] {
                send_keys(&ui, &[key.into()]);
            }
            let active = search_scope_from_index(ui.get_search_scope_index());
            for (label, scope) in labels.iter().zip(scopes) {
                let marker = if scope == active { "●" } else { "○" };
                let title = format!("{marker}  {label}");
                assert!(
                    ElementHandle::find_by_accessible_label(&ui, &title)
                        .next()
                        .is_some(),
                    "{title}"
                );
            }
            if chinese && active == SearchScope::Main && next == 1 {
                save_snapshot(&ui, "library-search-scope-cn.png");
            }
            let before = changes.get();
            for _ in 0..=next {
                send_keys(&ui, &[Key::DownArrow.into()]);
            }
            send_keys(&ui, &[Key::Return.into()]);
            assert_eq!(
                search_scope_from_index(ui.get_search_scope_index()),
                scopes[next]
            );
            assert_eq!(changes.get(), before + usize::from(active != scopes[next]));
        }
    }
    ui.hide().unwrap();
}
