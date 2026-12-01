// app/audiolib-desktop/src/result_rows.rs
//! Present search records and update the displayed Slint rows by library identity.
use super::*;

impl Controller {
    /// Install result order and its lookup for incremental row updates.
    pub(super) fn replace_result_records(&self, records: Vec<AudioFile>) {
        *self.result_row_indices.lock().unwrap() = records
            .iter()
            .enumerate()
            .map(|(index, file)| (file.id, index))
            .collect();
        *self.records.lock().unwrap() = records;
    }

    pub(super) fn result_row_index(&self, id: i64) -> Option<usize> {
        self.result_row_indices.lock().unwrap().get(&id).copied()
    }

    pub(super) fn present_result_rows(
        &self,
        ui: &AppWindow,
        records: &[AudioFile],
    ) -> Vec<AudioRow> {
        let checked = self.multi_selection.lock().unwrap();
        let mut rows: Vec<_> = records
            .iter()
            .map(|file| {
                let mut row = audio_row(file);
                row.checked = checked.contains(&file.id);
                row
            })
            .collect();
        drop(checked);
        if let Some(scope) = self.cached_history_scope() {
            let played = self.played_this_session.lock().unwrap();
            if !played.is_empty() {
                for (row, file) in rows.iter_mut().zip(records) {
                    row.played = played.contains(&(scope.clone(), file.id, file.file_path.clone()));
                }
            }
        }
        let scale = ui.window().scale_factor();
        for (row, file) in rows.iter_mut().zip(records) {
            if let Some(cell) = self.list_waveforms.cached(file.id) {
                apply_list_waveform(row, &cell, scale);
            }
        }
        rows
    }

    /// Search and task restoration share one publication path. A forward window join
    /// retains its visible records, including any newer checkbox or thumbnail state.
    pub(super) fn publish_result_records(
        &self,
        ui: &AppWindow,
        records: Vec<AudioFile>,
        append: bool,
    ) {
        let existing = ui.get_rows();
        let prefix = existing.row_count();
        let retained = existing
            .as_any()
            .downcast_ref::<VecModel<AudioRow>>()
            .filter(|_| {
                append
                    && prefix > 0
                    && prefix == self.records.lock().unwrap().len()
                    && prefix <= records.len()
            });
        let start = if retained.is_some() { prefix } else { 0 };
        let rows = self.present_result_rows(ui, &records[start..]);
        self.replace_result_records(records);
        if let Some(model) = retained {
            if !rows.is_empty() {
                model.extend(rows);
            }
        } else {
            publish_audio_rows(ui, rows);
        }
        let selected = ui
            .get_selected_id()
            .parse()
            .ok()
            .and_then(|id| self.result_row_index(id));
        ui.set_selected_row(selected.map_or(-1, |index| index as i32));
        ui.set_checked_count(self.multi_selection.lock().unwrap().len() as i32);
    }

    /// Submit only the visible checkboxes whose state changed, including when
    /// clearing a selection that spans several pages.
    pub(super) fn change_checked<T>(
        &self,
        ui: &AppWindow,
        change: impl FnOnce(&mut HashSet<i64>) -> T,
    ) -> T {
        let mut checked = self.multi_selection.lock().unwrap();
        let before = checked.clone();
        let result = change(&mut checked);
        let count = checked.len();
        let changed = before
            .symmetric_difference(&checked)
            .map(|&id| (id, checked.contains(&id)))
            .collect::<Vec<_>>();
        drop(checked);
        let rows = ui.get_rows();
        for (id, checked) in changed {
            if let Some(index) = self.result_row_index(id) {
                update_result_row(&rows, index, id, |row| row.checked = checked);
            }
        }
        ui.set_checked_count(count as i32);
        result
    }

    pub(super) fn publish_favorite_row(&self, ui: &AppWindow, id: i64, favorite: bool) {
        let Some(index) = self.result_row_index(id) else {
            return;
        };
        {
            let mut records = self.records.lock().unwrap();
            let Some(file) = records.get_mut(index).filter(|file| file.id == id) else {
                return;
            };
            if file.favorite != favorite {
                file.favorite = favorite;
            }
        }
        update_result_row(&ui.get_rows(), index, id, |row| row.favorite = favorite);
    }

    pub(super) fn publish_saved_row(&self, ui: &AppWindow, saved: &AudioFile) {
        let Some(index) = self.result_row_index(saved.id) else {
            return;
        };
        {
            let mut records = self.records.lock().unwrap();
            let Some(file) = records.get_mut(index).filter(|file| file.id == saved.id) else {
                return;
            };
            *file = saved.clone();
        }
        update_result_row(&ui.get_rows(), index, saved.id, |row| {
            let mut updated = audio_row(saved);
            updated.checked = row.checked;
            if updated.file_path == row.file_path {
                updated.played = row.played;
                updated.wave = row.wave.clone();
                updated.wave_state = row.wave_state;
            }
            retain_tag_preview(row, &mut updated);
            *row = updated;
        });
    }
}

/// A delayed update can arrive after a reorder. Verify the row still represents
/// the intended ID before notifying Slint.
pub(super) fn update_result_row(
    rows: &ModelRc<AudioRow>,
    index: usize,
    id: i64,
    update: impl FnOnce(&mut AudioRow),
) {
    if let Some(current) = rows.row_data(index)
        && current.id.parse::<i64>() == Ok(id)
    {
        let mut updated = current.clone();
        update(&mut updated);
        if updated != current {
            rows.set_row_data(index, updated);
        }
    }
}

/// Refresh or append a retained row prefix in place, preserving native gestures,
/// scrolling animations and the viewport. Reorders and removals replace delegates.
pub(super) fn publish_audio_rows(ui: &AppWindow, rows: Vec<AudioRow>) {
    let has_page_rows = !rows.is_empty();
    if ui.get_menu_has_page_rows() != has_page_rows {
        ui.set_menu_has_page_rows(has_page_rows);
    }
    let existing = ui.get_rows();
    if let Some(model) = existing.as_any().downcast_ref::<VecModel<AudioRow>>()
        && model.row_count() <= rows.len()
        && (model.row_count() > 0 || rows.is_empty())
        && (0..model.row_count()).all(|index| {
            model
                .row_data(index)
                .is_some_and(|current| current.id == rows[index].id)
        })
    {
        let previous_count = model.row_count();
        let mut rows = rows.into_iter();
        for (index, mut row) in rows.by_ref().take(previous_count).enumerate() {
            if let Some(current) = model.row_data(index) {
                retain_tag_preview(&current, &mut row);
                if row != current {
                    model.set_row_data(index, row);
                }
            }
        }
        if rows.len() > 0 {
            model.extend(rows);
        }
        return;
    }
    ui.set_rows(ModelRc::new(VecModel::from(rows)));
}

fn retain_tag_preview(current: &AudioRow, next: &mut AudioRow) {
    if next.tag_preview != current.tag_preview
        && next.tag_preview.iter().eq(current.tag_preview.iter())
    {
        next.tag_preview = current.tag_preview.clone();
    }
}

fn audio_row(file: &AudioFile) -> AudioRow {
    let tag_labels = crate::detail_presentation::labels(file);
    let tag_extra = tag_labels.len().saturating_sub(3).min(i32::MAX as usize) as i32;
    let marker = file
        .color
        .as_deref()
        .and_then(parse_color)
        .unwrap_or(slint::Color::from_rgb_u8(51, 58, 69));
    AudioRow {
        id: file.id.to_string().into(),
        file_path: file.file_path.clone().into(),
        name: file.filename.clone().into(),
        folder: Path::new(&file.file_path)
            .parent()
            .map_or(String::new(), |path| path.to_string_lossy().into_owned())
            .into(),
        duration: format!("{:.2}s", file.duration).into(),
        duration_clock: format_time(file.duration).into(),
        format: if file.bit_depth == 0 {
            format!("{:.1}k / —", file.sample_rate as f64 / 1000.0)
        } else {
            format!(
                "{:.1}k / {}b",
                file.sample_rate as f64 / 1000.0,
                file.bit_depth
            )
        }
        .into(),
        channels: file.channels.to_string().into(),
        tags: audiolib_core::display_tags(&file.tags, &file.attributes).into(),
        tag_preview: ModelRc::new(VecModel::from(
            tag_labels.into_iter().take(3).collect::<Vec<_>>(),
        )),
        tag_extra,
        album: file.album.clone().into(),
        favorite: file.favorite,
        missing: file.missing,
        checked: false,
        marker,
        ..Default::default()
    }
}
