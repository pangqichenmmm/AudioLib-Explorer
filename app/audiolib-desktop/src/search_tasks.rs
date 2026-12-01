// app/audiolib-desktop/src/search_tasks.rs
//! Client-local search workspaces. Only the event loop captures or restores a view;
//! blocking identity checks and ordered durable writes run on workers.
use super::*;
use audiolib_core::search_workspace::{
    SavedSearchTask, SearchAudioRef, SearchFolderRef, SearchTask, SearchTaskDefinition,
    SearchTaskView, SearchWorkspace, SearchWorkspaceTarget,
};
use std::collections::BTreeMap;

fn paging_policy_key(preferences: &AudioTablePreferences) -> String {
    if preferences.pagination_enabled {
        format!(
            "page:{}",
            preferences
                .page_size
                .clamp(1, audiolib_core::config::MAX_SEARCH_PAGE_SIZE)
        )
    } else {
        "continuous:200".into()
    }
}

fn reset_paging_view(view: &mut SearchTaskView, preferences: &AudioTablePreferences) {
    view.offset = 0;
    view.list_scroll_y = 0.0;
    view.list_scroll_x = 0.0;
    view.list_top_row = 0;
    view.list_row_offset = 0.0;
    view.result_paging_policy = Some(paging_policy_key(preferences));
}

fn reconcile_paging_view(view: &mut SearchTaskView, preferences: &AudioTablePreferences) -> bool {
    let expected = paging_policy_key(preferences);
    let saved = view
        .result_paging_policy
        .as_deref()
        .unwrap_or("continuous:200");
    if saved == expected {
        false
    } else {
        reset_paging_view(view, preferences);
        true
    }
}

// All retains its saved preference while an unavailable directory index admits
// Main. Other scope changes are not interchangeable cache identities.
fn task_scope_matches_execution(requested: SearchScope, executed: SearchScope) -> bool {
    requested == executed || (requested == SearchScope::All && executed == SearchScope::Main)
}

#[cfg(test)]
#[path = "search_task_tests.rs"]
mod tests;

#[path = "search_task_presentation.rs"]
mod presentation;

#[path = "search_task_history.rs"]
mod history;
use history::SearchHistory;

#[path = "search_task_album_bindings.rs"]
mod album_bindings;
use album_bindings::{album_filter_unavailable, reconcile_workspace_albums, resolve_album_filter};

#[derive(Clone)]
struct TaskCache {
    provider: Weak<SqliteProvider>,
    revision: u64,
    /// The admitted scope which produced these rows, including All -> Main fallback.
    /// This is runtime cache identity, never a persisted task preference.
    executed_scope: SearchScope,
    tree: TreeState,
    records: Vec<AudioFile>,
    /// Raw positions and continuations belonging to exactly these visible records.
    /// Kept in memory only; a cold restore rebuilds them with bounded queries.
    window_coverage: Option<result_window::WindowCoverage>,
    /// Visible row budget; gaps in the original SQL span do not enlarge it.
    limit: usize,
    summary: String,
    page: String,
    previous: bool,
    next: bool,
}

/// Mutable workspace state is never held across provider or filesystem calls.
pub(super) struct TaskWorkspaceState {
    pub(super) workspace: SearchWorkspace,
    target: Option<SearchWorkspaceTarget>,
    caches: HashMap<String, TaskCache>,
    histories: HashMap<String, SearchHistory>,
    pub(super) pending_history: Option<bool>,
    page_revision: Option<u64>,
    folders_revision: Option<u64>,
    page_complete: bool,
    epoch: u64,
    loading: bool,
    restoring: bool,
    deferred_search: Option<(bool, bool)>,
    restore_failed: bool,
    resume_after_close: Option<WorkspaceResume>,
    pending_view: Option<SearchTaskView>,
    unavailable_folder: Option<SearchFolderRef>,
    unavailable_album: Option<i64>,
    album_bindings: HashMap<i64, audiolib_core::search_workspace::AlbumFilterBinding>,
    protected: bool,
}

impl Default for TaskWorkspaceState {
    fn default() -> Self {
        Self {
            workspace: SearchWorkspace::for_scope(""),
            target: None,
            caches: HashMap::new(),
            histories: HashMap::new(),
            pending_history: None,
            page_revision: None,
            folders_revision: None,
            page_complete: false,
            epoch: 0,
            loading: false,
            restoring: false,
            deferred_search: None,
            restore_failed: false,
            resume_after_close: None,
            pending_view: None,
            unavailable_folder: None,
            unavailable_album: None,
            album_bindings: HashMap::new(),
            protected: false,
        }
    }
}

struct SaveJob {
    provider: Arc<SqliteProvider>,
    target: SearchWorkspaceTarget,
    workspace: SearchWorkspace,
}

enum WorkspaceResume {
    Load,
    Task(String),
}

#[derive(Default)]
pub(super) struct WorkspaceWrites {
    jobs: VecDeque<SaveJob>,
    in_flight: bool,
    errors: Vec<(SearchWorkspaceTarget, String)>,
}

fn unique_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!(
        "{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

fn audio_ref(file: &AudioFile) -> SearchAudioRef {
    SearchAudioRef {
        id: file.id,
        file_path: file.file_path.clone(),
    }
}

fn folder_ref(folder: &Folder) -> SearchFolderRef {
    SearchFolderRef {
        id: folder.id,
        path: folder.path.clone(),
    }
}

fn fresh_task(
    order_by: SortOrder,
    descending: bool,
    scope: SearchScope,
    chinese: bool,
) -> SearchTask {
    SearchTask {
        id: unique_id(),
        title: if chinese { "默认搜索" } else { "default" }.into(),
        title_is_custom: false,
        definition: SearchTaskDefinition {
            order_by,
            descending,
            scope,
            ..Default::default()
        },
        view: SearchTaskView::default(),
        saved_search_id: None,
    }
}

// Exact stored paths survive snapshot-assigned ID changes. Syntax aliases only
// compare equal while the ID agrees: separate indexed alias rows can have
// different contents and must not be silently merged by a task switch.
fn same_search_definition(left: &SearchTaskDefinition, right: &SearchTaskDefinition) -> bool {
    left.query == right.query
        && left.scope == right.scope
        && left.include_subfolders == right.include_subfolders
        && left.filters == right.filters
        && match (&left.album_binding, &right.album_binding) {
            (None, None) => true,
            (Some(left), Some(right)) => {
                left.kind == right.kind
                    && left.metadata_key == right.metadata_key
                    && match (&left.folder_path, &right.folder_path) {
                        (None, None) => true,
                        (Some(left), Some(right)) => audiolib_db::indexed_paths_equal(left, right),
                        _ => false,
                    }
            }
            _ => false,
        }
        && left.order_by == right.order_by
        && left.descending == right.descending
        && match (&left.folder, &right.folder) {
            (None, None) => true,
            (Some(left), Some(right)) => {
                audiolib_db::indexed_paths_equal(&left.path, &right.path)
                    && (left.id == right.id || left.path == right.path)
            }
            _ => false,
        }
}

impl Controller {
    /// Only successfully published searches enter this task's session history.
    pub(super) fn commit_search_history(&self, ui: &AppWindow) {
        {
            let mut state = self.task_workspace.lock().unwrap();
            let Some(coalesce) = state.pending_history.take() else {
                return;
            };
            let Some(task) = state
                .workspace
                .session
                .tasks
                .iter()
                .find(|task| Some(&task.id) == state.workspace.session.active_task_id.as_ref())
                .cloned()
            else {
                return;
            };
            state
                .histories
                .entry(task.id.clone())
                .or_insert_with(|| SearchHistory::new(&task))
                .record(&task, coalesce);
        }
        self.publish_search_tasks(ui);
    }

    fn navigate_search_history(self: &Arc<Self>, delta: i32) {
        if !self.available() || !matches!(delta, -1 | 1) {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        if ui.get_background_blocked()
            || ui.get_search_workspace_loading()
            || ui.get_task_restoring()
        {
            return;
        }
        if let Err(error) = self.enqueue_current_metadata(&ui) {
            ui.set_status(error.into());
            return;
        }
        self.capture_search_task(&ui);
        let id =
            {
                let mut state = self.task_workspace.lock().unwrap();
                let Some(id) = state.workspace.session.active_task_id.clone() else {
                    return;
                };
                let definition = state
                    .workspace
                    .session
                    .tasks
                    .iter()
                    .find(|task| task.id == id)
                    .map(|task| task.definition.clone());
                let Some(history) = state.histories.get_mut(&id) else {
                    return;
                };
                // A pending or failed new query has no history entry yet. Back
                // returns to the last successful query before stepping further.
                let unrecorded = history.current().zip(definition.as_ref()).is_some_and(
                    |(entry, definition)| !same_search_definition(&entry.definition, definition),
                );
                let entry = if delta < 0 && unrecorded {
                    history.finish_typing();
                    history.current().cloned()
                } else {
                    history.step(delta)
                };
                let Some(entry) = entry else {
                    return;
                };
                let Some(task) = state
                    .workspace
                    .session
                    .tasks
                    .iter_mut()
                    .find(|task| task.id == id)
                else {
                    return;
                };
                task.definition = entry.definition;
                task.view = entry.view;
                state.caches.remove(&id);
                state.pending_history = None;
                id
            };
        // Use the ordinary identity checks, cancellation and generation barriers.
        // Restoring a selection does not load or start the shared audio engine.
        self.restore_search_task(&id);
    }

    /// Change only the global browsing policy. Definitions, Metadata drafts,
    /// checked/selected record identities and the audition source remain owned
    /// by their existing task/provider; only range state becomes invalid.
    pub(super) fn apply_paging_policy(self: &Arc<Self>, ui: &AppWindow, enabled: bool, size: i32) {
        let previous = self.audio_table.lock().unwrap().clone();
        let blocked = {
            let state = self.task_workspace.lock().unwrap();
            state.loading || state.restoring || state.restore_failed || state.protected
        };
        if !self.available()
            || self.search_v2_ux.lock().unwrap().declined
            || (ui.get_background_blocked() && !ui.get_settings_visible())
            || ui.get_paging_policy_settings_blocked()
            || ui.get_task_restoring()
            || blocked
        {
            ui.set_pagination_enabled(previous.pagination_enabled);
            ui.set_result_page_size(previous.page_size as i32);
            return;
        }
        let mut next = previous.clone();
        next.pagination_enabled = enabled;
        next.page_size = size.clamp(1, audiolib_core::config::MAX_SEARCH_PAGE_SIZE as i32) as u32;
        ui.set_pagination_enabled(next.pagination_enabled);
        ui.set_result_page_size(next.page_size as i32);
        if next.pagination_enabled == previous.pagination_enabled
            && next.page_size == previous.page_size
        {
            return;
        }
        let changed = paging_policy_key(&previous) != paging_policy_key(&next);
        if changed {
            self.persist_search_task(ui);
        }
        *self.audio_table.lock().unwrap() = next.clone();
        if changed {
            {
                let mut state = self.task_workspace.lock().unwrap();
                for task in &mut state.workspace.session.tasks {
                    reset_paging_view(&mut task.view, &next);
                }
                state.caches.clear();
                state.page_revision = None;
                state.folders_revision = None;
                state.page_complete = false;
                state.pending_view = None;
                state.deferred_search = None;
                state.epoch += 1;
            }
            self.result_pages.lock().unwrap().clear();
            self.window_coverage.lock().unwrap().take();
            {
                let mut request = self.request.lock().unwrap();
                request.offset = 0;
                request.limit = self.result_page_size();
                request.cursor = None;
                request.page = None;
            }
            ui.invoke_reset_result_list_scroll();
            ui.set_can_previous(false);
            ui.set_can_next(false);
            ui.set_page_label("1".into());
            // Facets did not change, but the ordinary query path cancels and
            // generations out every queued/in-flight range publication.
            self.request_navigation_search(ui, true, true);
        }
        *self.single_click_play_pending.lock().unwrap() = true;
        self.single_click_play_wake.notify_one();
    }

    pub(super) fn begin_task_search(&self, reset: bool) {
        let mut state = self.task_workspace.lock().unwrap();
        state.restore_failed = false;
        state.page_revision = None;
        state.folders_revision = None;
        state.page_complete = false;
        if reset {
            state.pending_view = None;
        }
    }

    pub(super) fn clear_task_index_errors(&self) {
        let mut state = self.task_workspace.lock().unwrap();
        state.unavailable_folder = None;
        state.unavailable_album = None;
    }

    pub(super) fn cancel_deferred_task_search(&self) {
        self.task_workspace.lock().unwrap().deferred_search = None;
    }

    pub(super) fn task_blocks_search(
        &self,
        ui: &AppWindow,
        request: &SearchRequest,
        immediate: bool,
        reset: bool,
    ) -> bool {
        let folder_id = request.folder_id;
        let mut state = self.task_workspace.lock().unwrap();
        if state.loading || state.restoring {
            if state.loading && !state.restoring {
                state.deferred_search = Some((immediate, reset));
            }
            return true;
        }
        if state.restore_failed {
            ui.set_status(self.localized(
                "任务恢复失败，原条件已保留；按 F5 重试后再修改检索",
                "Task restore failed; original conditions are retained. Press F5 to retry before changing the search",
            ));
            return true;
        }
        let album_missing = state.unavailable_album.is_some_and(|id| {
            request.filters.album_id == Some(id)
                && ui.get_album_filter_id().parse::<i64>().ok() == Some(id)
        });
        let folder_missing = state
            .unavailable_folder
            .as_ref()
            .is_some_and(|folder| Some(folder.id) == folder_id);
        if !album_missing {
            state.unavailable_album = None;
        }
        if !folder_missing {
            state.unavailable_folder = None;
        }
        drop(state);
        if album_missing || folder_missing {
            self.show_unavailable_index(ui, request, album_missing);
        }
        album_missing || folder_missing
    }

    fn show_unavailable_index(&self, ui: &AppWindow, request: &SearchRequest, album_missing: bool) {
        ui.set_selected_folder_id("".into());
        ui.set_selected_folder_path("".into());
        ui.set_status(if album_missing {
            self.localized(
                "任务音效库已失效，请选择文件夹或音效库，或重置筛选条件",
                "Task album is unavailable; choose a folder or library, or reset filters",
            )
        } else {
            self.localized(
                "任务目录已失效，请选择文件夹或音效库",
                "Task folder is unavailable; choose a folder or library",
            )
        });
        self.queue_task_facets(request.clone(), FacetMode::UnavailableIndex);
    }

    fn queue_task_facets(&self, request: SearchRequest, mode: FacetMode) {
        let cancel = Arc::new(AtomicBool::new(false));
        std::mem::replace(&mut *self.search_cancel.lock().unwrap(), cancel.clone())
            .store(true, Ordering::Release);
        *self.facet_job.lock().unwrap() = Some(FacetJob {
            search: SearchJob {
                window: None,
                backward_before: None,
                path_probe: None,
                request,
                generation: self.search_generation.load(Ordering::Acquire),
                not_before: Instant::now(),
                cancel,
                facet_revision: self.facet_revision.load(Ordering::Acquire),
                provider: self.provider(),
            },
            mode,
        });
        self.facet_wake.notify_one();
    }

    pub(super) fn freeze_search_workspace(&self) {
        let mut state = self.task_workspace.lock().unwrap();
        state.loading = true;
        state.restoring = false;
        state.deferred_search = None;
        state.restore_failed = false;
        state.pending_view = None;
        state.resume_after_close = None;
        state.epoch += 1;
        drop(state);
        if let Some(ui) = self.ui.upgrade() {
            ui.set_search_workspace_loading(false);
            ui.set_task_restoring(false);
        }
    }

    pub(super) fn thaw_search_workspace(self: &Arc<Self>) {
        let id = {
            let mut state = self.task_workspace.lock().unwrap();
            state.loading = false;
            state.workspace.session.active_task_id.clone()
        };
        if let Some(id) = id {
            self.restore_search_task(&id);
        }
    }

    pub(super) fn bind_search_tasks(self: &Arc<Self>, ui: &AppWindow) {
        let c = self.clone();
        ui.on_search_task_created(move || c.create_search_task());
        let c = self.clone();
        ui.on_search_task_selected(move |id| c.switch_search_task(&id));
        let c = self.clone();
        ui.on_search_task_closed(move |id| c.close_search_task(&id));
        let c = self.clone();
        ui.on_search_history_requested(move |delta| c.navigate_search_history(delta));
        let c = self.clone();
        ui.on_search_task_favorite_toggled(move |id| c.toggle_search_task_favorite(&id));
        let c = self.clone();
        ui.on_search_task_renamed(move |id, name| c.rename_search_task(&id, &name, false));
        let c = self.clone();
        ui.on_saved_search_opened(move |id| c.open_saved_search(&id));
        let c = self.clone();
        ui.on_saved_search_renamed(move |id, name| c.rename_search_task(&id, &name, true));
        let c = self.clone();
        ui.on_saved_search_updated(move |id| c.update_saved_search(&id));
        let c = self.clone();
        ui.on_saved_search_deleted(move |id| c.delete_saved_search(&id));
        let c = self.clone();
        ui.on_max_search_tasks_requested(move |limit| c.set_search_task_limit(limit));
        ui.set_max_search_tasks(self.max_search_tasks.load(Ordering::Acquire) as i32);
    }

    fn workspace_mutations_allowed(&self, ui: &AppWindow) -> bool {
        if self.task_workspace.lock().unwrap().protected {
            ui.set_status(self.localized(
                "搜索工作区为只读临时模式；请修复工作区文件后重新打开，当前条件不会在重启后恢复",
                "Search workspace is temporary and read-only; repair it and reopen. Current conditions will not be restored after restart",
            ));
            false
        } else {
            true
        }
    }

    /// F5 retries a failed identity read without recapturing a partial view.
    pub(super) fn retry_failed_search_task(self: &Arc<Self>, _ui: &AppWindow) -> bool {
        let id = {
            let state = self.task_workspace.lock().unwrap();
            if !state.restore_failed || state.loading || state.restoring {
                return false;
            }
            state.workspace.session.active_task_id.clone()
        };
        if let Some(id) = id {
            self.restore_search_task(&id);
            true
        } else {
            false
        }
    }

    /// Native close may arrive while task or workspace reads are running. Retain
    /// the owned target and invalidate its callback before beginning the drain.
    pub(super) fn cancel_pending_task_restore_for_close(&self, ui: &AppWindow) {
        let mut state = self.task_workspace.lock().unwrap();
        let resume = if state.loading {
            Some(WorkspaceResume::Load)
        } else if state.restoring {
            state
                .workspace
                .session
                .active_task_id
                .clone()
                .map(WorkspaceResume::Task)
        } else {
            None
        };
        if let Some(resume) = resume {
            state.epoch += 1;
            state.loading = false;
            state.restoring = false;
            state.restore_failed = true;
            state.pending_view = None;
            state.resume_after_close = Some(resume);
            ui.set_search_workspace_loading(false);
            ui.set_task_restoring(false);
        }
    }

    /// A failed close restores the interrupted target; an ignored old callback
    /// must never leave the surviving window permanently blocked.
    pub(super) fn resume_search_task_after_failed_close(self: &Arc<Self>, _ui: &AppWindow) -> bool {
        let resume = self
            .task_workspace
            .lock()
            .unwrap()
            .resume_after_close
            .take();
        match resume {
            Some(WorkspaceResume::Load) => {
                self.init_search_workspace();
                true
            }
            Some(WorkspaceResume::Task(id)) => {
                self.restore_search_task(&id);
                true
            }
            None => false,
        }
    }

    pub(super) fn start_workspace_worker(self: &Arc<Self>) {
        struct WorkspaceInFlightGuard<'a> {
            controller: &'a Controller,
            target: Option<SearchWorkspaceTarget>,
            completed: bool,
        }
        impl Drop for WorkspaceInFlightGuard<'_> {
            fn drop(&mut self) {
                if !self.completed {
                    let mut writes = self
                        .controller
                        .workspace_writes
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    writes.in_flight = false;
                    if let Some(target) = self.target.take() {
                        let error = internal_error(
                            self.controller.chinese.load(Ordering::Acquire),
                            "保存搜索工作区",
                            "Saving search workspace",
                        );
                        writes.errors.retain(|(existing, _)| existing != &target);
                        writes.errors.push((target, error));
                    }
                    self.controller.workspace_wake.notify_all();
                }
            }
        }
        let c = self.clone();
        self.register_worker(
            std::thread::Builder::new()
                .name("audiolib-search-workspace".into())
                .spawn(move || {
                    loop {
                        let mut writes = c.workspace_writes.lock().unwrap();
                        while writes.jobs.is_empty() && !c.shutdown.load(Ordering::Acquire) {
                            writes = c.workspace_wake.wait(writes).unwrap();
                        }
                        let Some(job) = writes.jobs.pop_front() else {
                            return;
                        };
                        writes.in_flight = true;
                        drop(writes);
                        let mut in_flight = WorkspaceInFlightGuard {
                            controller: &c,
                            target: Some(job.target.clone()),
                            completed: false,
                        };
                        let chinese = c.chinese.load(Ordering::Acquire);
                        let result = survive_panic(
                            || {
                                job.provider
                                    .save_search_workspace(&job.target, &job.workspace)
                                    .map_err(|error| error.to_string())
                            },
                            || internal_error(chinese, "保存搜索工作区", "Saving search workspace"),
                        );
                        let target = job.target.clone();
                        let mut writes = c.workspace_writes.lock().unwrap();
                        writes.in_flight = false;
                        // A failed write is retained as an error until a later explicit save
                        // succeeds; the latest state remains in the event-loop workspace.
                        writes.errors.retain(|(target, _)| target != &job.target);
                        let error = result.err();
                        if let Some(error) = &error {
                            writes.errors.push((job.target, error.clone()));
                        }
                        in_flight.completed = true;
                        c.workspace_wake.notify_all();
                        drop(writes);
                        let c2 = c.clone();
                        post(c.ui.clone(), move |ui| {
                            let state = c2.task_workspace.lock().unwrap();
                            if state.target.as_ref() != Some(&target)
                                || state.protected
                                || state.restore_failed
                            {
                                return;
                            }
                            let error = c2
                                .workspace_writes
                                .lock()
                                .unwrap()
                                .errors
                                .iter()
                                .find(|(failed, _)| failed == &target)
                                .map(|(_, error)| error.clone());
                            ui.set_search_workspace_error(
                                error
                                    .map_or_else(String::new, |error| {
                                        format!("Search workspace could not be saved: {error}")
                                    })
                                    .into(),
                            );
                        });
                    }
                })
                .expect("spawn workspace worker"),
        );
    }

    pub(super) fn wait_workspace_writes(&self) -> Result<(), String> {
        let mut writes = self.workspace_writes.lock().unwrap();
        while !writes.jobs.is_empty() || writes.in_flight {
            writes = self.workspace_wake.wait(writes).unwrap();
        }
        writes
            .errors
            .first()
            .map_or(Ok(()), |(_, error)| Err(error.clone()))
    }

    fn queue_workspace_save(&self) {
        let job = {
            let state = self.task_workspace.lock().unwrap();
            if state.loading || state.protected {
                return;
            }
            state.target.as_ref().map(|target| SaveJob {
                provider: self.provider(),
                target: target.clone(),
                workspace: state.workspace.clone(),
            })
        };
        if let Some(job) = job {
            let mut writes = self.workspace_writes.lock().unwrap();
            // Coalesce only an unstarted snapshot for this scope. A pending old
            // library can never be retargeted when another source becomes active.
            writes.jobs.retain(|queued| queued.target != job.target);
            writes.jobs.push_back(job);
            self.workspace_wake.notify_one();
        }
    }

    pub(super) fn init_search_workspace(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let epoch = {
            let mut state = self.task_workspace.lock().unwrap();
            state.epoch += 1;
            state.loading = true;
            state.deferred_search = None;
            state.caches.clear();
            state.histories.clear();
            state.pending_history = None;
            state.page_revision = None;
            state.folders_revision = None;
            state.page_complete = false;
            state.pending_view = None;
            state.resume_after_close = None;
            state.epoch
        };
        ui.set_search_workspace_loading(true);
        ui.set_task_restoring(false);
        ui.set_search_workspace_error("".into());
        let provider = self.provider();
        let data_root = self.config.lock().unwrap().data_root();
        let server_scope = if self.remote_read_only() {
            self.remote
                .lock()
                .unwrap()
                .state
                .as_ref()
                .map(|state| format!("server-{}", state.library_id))
        } else {
            None
        };
        let is_remote = self.remote_read_only();
        let c = self.clone();
        std::thread::spawn(move || {
            let result = (|| -> audiolib_core::Result<_> {
                c.wait_workspace_writes()
                    .map_err(audiolib_core::Error::Validation)?;
                let scope = if is_remote {
                    server_scope.ok_or_else(|| {
                        audiolib_core::Error::Validation(
                            "Sync a server library before restoring search tasks".into(),
                        )
                    })?
                } else {
                    audiolib_db::local_play_history::local_library_id(provider.database_path())?
                };
                let target = SearchWorkspaceTarget::new(data_root, scope);
                let workspace =
                    provider
                        .load_search_workspace(&target)
                        .and_then(|mut workspace| {
                            reconcile_workspace_albums(&provider, &mut workspace)
                                .map_err(audiolib_core::Error::Validation)?;
                            Ok(workspace)
                        });
                Ok((target, workspace))
            })();
            let c2 = c.clone();
            post(c.ui.clone(), move |ui| {
                if c2.shutdown.load(Ordering::Acquire)
                    || c2.task_workspace.lock().unwrap().epoch != epoch
                {
                    return;
                }
                let mut state = c2.task_workspace.lock().unwrap();
                state.loading = false;
                state.restoring = false;
                state.restore_failed = false;
                state.protected = false;
                match result {
                    Ok((target, Ok(workspace))) => {
                        state.target = Some(target);
                        state.workspace = workspace;
                    }
                    Ok((target, Err(error))) => {
                        state.workspace = SearchWorkspace::for_scope(target.library_scope.clone());
                        state.target = Some(target);
                        state.protected = true;
                        ui.set_search_workspace_error(
                            format!("Temporary read-only search workspace; current conditions will not be restored after restart. Original file preserved: {error}")
                                .into(),
                        );
                        ui.set_status(
                            format!(
                                "Search workspace preserved and cannot be overwritten: {error}"
                            )
                            .into(),
                        );
                    }
                    Err(error) => {
                        state.target = None;
                        state.workspace = SearchWorkspace::for_scope("");
                        state.protected = true;
                        ui.set_search_workspace_error(format!("Temporary read-only search workspace; current conditions will not be restored after restart: {error}").into());
                        ui.set_status(error.to_string().into());
                    }
                }
                let fresh_workspace = state.workspace.session.tasks.is_empty();
                ui.set_search_workspace_read_only(state.protected);
                if fresh_workspace {
                    let preferences = c2.audio_table.lock().unwrap();
                    let task = fresh_task(
                        preferences.order_by,
                        preferences.descending,
                        search_scope_from_index(ui.get_search_scope_index()),
                        c2.chinese.load(Ordering::Acquire),
                    );
                    state.workspace.session.active_task_id = Some(task.id.clone());
                    state.workspace.session.tasks.push(task);
                }
                let count = state.workspace.session.tasks.len() as u32;
                if c2.max_search_tasks.load(Ordering::Acquire) < count {
                    c2.max_search_tasks.store(count, Ordering::Release);
                    ui.set_max_search_tasks(count as i32);
                    *c2.single_click_play_pending.lock().unwrap() = true;
                    c2.single_click_play_wake.notify_one();
                }
                let id = state
                    .workspace
                    .session
                    .active_task_id
                    .clone()
                    .filter(|id| {
                        state
                            .workspace
                            .session
                            .tasks
                            .iter()
                            .any(|task| &task.id == id)
                    })
                    .unwrap_or_else(|| state.workspace.session.tasks[0].id.clone());
                state.workspace.session.active_task_id = Some(id.clone());
                let deferred_search = state.deferred_search.take();
                drop(state);
                ui.set_search_workspace_loading(false);
                if fresh_workspace {
                    // First-use workspaces adopt the already running initial view.
                    // Do not cancel a selection or query requested while startup
                    // completed merely to restore an identical blank task.
                    c2.persist_search_task(&ui);
                    if c2.request.lock().unwrap().filters.album_id.is_some() {
                        // Resolve retained IDs even when a short query cancelled
                        // the deferred search. Identity validation must complete
                        // before a later valid query can dispatch this task.
                        c2.restore_search_task(&id);
                    } else if let Some((immediate, reset)) = deferred_search {
                        c2.request_navigation_search(&ui, immediate, reset);
                    }
                } else {
                    c2.restore_search_task(&id);
                }
            });
        });
    }

    /// Capture raw controls as well as the last valid request. Invalid drafts are
    /// session state, never a replacement for the saved executable definition.
    pub(super) fn capture_search_task(&self, ui: &AppWindow) {
        let previous = {
            let state = self.task_workspace.lock().unwrap();
            if state.loading || state.restoring || state.restore_failed {
                return;
            }
            state
                .workspace
                .session
                .tasks
                .iter()
                .find(|task| Some(&task.id) == state.workspace.session.active_task_id.as_ref())
                .cloned()
        };
        let request = self.request.lock().unwrap().clone();
        let tree = self.tree.lock().unwrap().clone();
        let (records, window_coverage) = {
            let records = self.records.lock().unwrap();
            let coverage = self.window_coverage.lock().unwrap();
            (records.clone(), coverage.clone())
        };
        let selected = self.selected.lock().unwrap().as_ref().map(audio_ref);
        let checked = self.multi_selection.lock().unwrap().clone();
        let anchor = *self.selection_anchor.lock().unwrap();
        let mut raw = BTreeMap::new();
        for (key, value) in [
            ("query", ui.get_query()),
            ("tag_filter", ui.get_tag_filter()),
            ("tag_draft", ui.get_tag_draft()),
            ("color_filter", ui.get_color_filter()),
            ("duration_min", ui.get_duration_min()),
            ("duration_max", ui.get_duration_max()),
        ] {
            raw.insert(key.to_owned(), value.to_string());
        }
        raw.insert("favorites_only".into(), ui.get_favorites_only().to_string());
        raw.insert("tagged_only".into(), ui.get_tagged_only().to_string());
        if !self.result_scroll_belongs_to_workspace() {
            // A server viewport must not be written into the local library's task,
            // and a local viewport must not be written into a server workspace.
            return;
        }
        let row_height = ui.get_task_result_row_height().max(1.0);
        let scroll_y = ui.get_task_result_scroll_y();
        let view = SearchTaskView {
            result_paging_policy: Some(paging_policy_key(&self.audio_table.lock().unwrap())),
            offset: request.offset,
            raw_inputs: raw,
            expanded_folders: {
                // A cold restore keeps validated expansion IDs before its facets
                // hydrate `known`. Retain those owned path references until then.
                let mut refs = previous
                    .as_ref()
                    .map_or_else(Vec::new, |task| task.view.expanded_folders.clone());
                refs.retain(|reference| tree.expanded.contains(&reference.id));
                for id in &tree.expanded {
                    if let Some(folder) = tree.known.get(id) {
                        refs.retain(|reference| reference.id != *id);
                        refs.push(folder_ref(folder));
                    }
                }
                refs
            },
            folder_scroll_y: ui.get_task_folder_scroll_y(),
            list_scroll_y: scroll_y,
            list_scroll_x: ui.get_task_result_scroll_x(),
            list_top_row: (-scroll_y / row_height).max(0.0).floor() as usize,
            list_row_offset: (-scroll_y).max(0.0) % row_height / row_height,
            selected_audio: selected,
            checked_audio: {
                let mut refs = previous
                    .as_ref()
                    .map_or_else(Vec::new, |task| task.view.checked_audio.clone());
                refs.retain(|reference| checked.contains(&reference.id));
                for file in records.iter().filter(|file| checked.contains(&file.id)) {
                    refs.retain(|reference| reference.id != file.id);
                    refs.push(audio_ref(file));
                }
                refs
            },
            selection_anchor: records
                .iter()
                .find(|file| Some(file.id) == anchor)
                .map(audio_ref)
                .or_else(|| {
                    previous
                        .as_ref()
                        .and_then(|task| task.view.selection_anchor.clone())
                        .filter(|reference| Some(reference.id) == anchor)
                }),
            sample_filter: ui.get_sample_filter(),
            bit_filter: ui.get_bit_filter(),
            channel_filter: ui.get_channel_filter(),
            visibility_index: ui.get_visibility_index(),
            sidebar_page: ui.get_library_sidebar_page(),
            favorites_category: ui.get_favorites_category(),
            filters_visible: ui.get_filters_visible(),
            filter_scroll_y: ui.get_task_filter_scroll_y(),
            inspector_scroll_y: ui.get_task_inspector_scroll_y(),
        };
        let album_binding = self.capture_task_album_binding(&request, previous.as_ref(), &records);
        let displayed_range = self
            .result_pages
            .lock()
            .unwrap()
            .matches_current_request(&request);
        let definition = SearchTaskDefinition {
            query: request.query,
            scope: search_scope_from_index(ui.get_search_scope_index()),
            folder: tree
                .selected
                .and_then(|id| tree.known.get(&id).map(folder_ref))
                .or_else(|| {
                    previous
                        .as_ref()
                        .and_then(|task| task.definition.folder.clone())
                        .filter(|folder| request.folder_id == Some(folder.id))
                }),
            include_subfolders: request.include_subfolders,
            filters: request.filters,
            album_binding,
            order_by: table_sort_order(ui.get_sort_index()),
            descending: ui.get_sort_descending(),
        };
        let mut state = self.task_workspace.lock().unwrap();
        if state.loading {
            return;
        }
        let Some(id) = state.workspace.session.active_task_id.clone() else {
            return;
        };
        if let Some(task) = state
            .workspace
            .session
            .tasks
            .iter_mut()
            .find(|task| task.id == id)
        {
            task.definition = definition;
            task.view = view;
        }
        if let Some(task) = state
            .workspace
            .session
            .tasks
            .iter()
            .find(|task| task.id == id)
            .cloned()
            .filter(task_inputs_valid)
        {
            // Navigation controls can already describe the next search while
            // the request still describes the displayed results.
            state
                .histories
                .entry(id.clone())
                .or_insert_with(|| SearchHistory::new(&task))
                .capture(&task);
        } else if let Some(previous) = previous.as_ref().filter(|task| task_inputs_valid(task)) {
            // The first capture may contain a new draft. Seed from the prior
            // valid task without replacing an existing history entry's view.
            state
                .histories
                .entry(id.clone())
                .or_insert_with(|| SearchHistory::new(previous));
        }
        if let Some(revision) = state.page_revision.filter(|revision| {
            state.page_complete
                && state.folders_revision == Some(*revision)
                && !ui.get_searching()
                && displayed_range
                && task_scope_matches_execution(
                    search_scope_from_index(ui.get_search_scope_index()),
                    request.scope,
                )
        }) {
            state.caches.insert(
                id,
                TaskCache {
                    provider: Arc::downgrade(&self.provider()),
                    revision,
                    executed_scope: request.scope,
                    tree,
                    records,
                    window_coverage,
                    limit: request.limit,
                    summary: ui.get_result_summary().to_string(),
                    page: ui.get_page_label().to_string(),
                    previous: ui.get_can_previous(),
                    next: ui.get_can_next(),
                },
            );
        } else {
            state.caches.remove(&id);
        }
    }

    pub(super) fn persist_search_task(&self, ui: &AppWindow) {
        self.capture_search_task(ui);
        self.invalidate_ai_suggestions_for_conditions(ui);
        self.publish_search_tasks(ui);
        self.queue_workspace_save();
    }

    pub(super) fn publish_search_tasks(&self, ui: &AppWindow) {
        let state = self.task_workspace.lock().unwrap();
        let history = state
            .workspace
            .session
            .active_task_id
            .as_ref()
            .and_then(|id| state.histories.get(id));
        let unrecorded =
            history
                .and_then(SearchHistory::current)
                .zip(
                    state.workspace.session.tasks.iter().find(|task| {
                        Some(&task.id) == state.workspace.session.active_task_id.as_ref()
                    }),
                )
                .is_some_and(|(entry, task)| {
                    !same_search_definition(&entry.definition, &task.definition)
                });
        ui.set_search_history_can_back(unrecorded || history.is_some_and(SearchHistory::can_back));
        ui.set_search_history_can_forward(history.is_some_and(SearchHistory::can_forward));
        let chinese = self.chinese.load(Ordering::Acquire);
        let rows = state
            .workspace
            .session
            .tasks
            .iter()
            .map(|task| {
                let saved = task.saved_search_id.as_ref().and_then(|id| {
                    state
                        .workspace
                        .favorites
                        .iter()
                        .find(|saved| &saved.id == id)
                });
                let display = presentation::task_presentation(task, chinese);
                crate::SearchTaskRow {
                    id: task.id.as_str().into(),
                    name: display.name.into(),
                    keywords: display.keywords.join(" · ").into(),
                    index_name: display.index_name.into(),
                    library_index: display.library_index,
                    summary: display.summary.into(),
                    searched: display.searched,
                    favorite: saved.is_some(),
                    modified: saved.is_some_and(|saved| {
                        !same_search_definition(&saved.definition, &task.definition)
                            || !task_inputs_valid(task)
                    }),
                    active: state.workspace.session.active_task_id.as_ref() == Some(&task.id),
                }
            })
            .collect::<Vec<_>>();
        ui.set_active_search_task_index(rows.iter().position(|row| row.active).unwrap_or(0) as i32);
        ui.set_search_tasks(ModelRc::new(VecModel::from(rows)));
        ui.set_saved_search_tasks(ModelRc::new(VecModel::from(
            state
                .workspace
                .favorites
                .iter()
                .map(|saved| crate::SavedSearchTaskRow {
                    id: saved.id.as_str().into(),
                    name: saved.title.as_str().into(),
                    summary: saved.definition.query.as_str().into(),
                })
                .collect::<Vec<_>>(),
        )));
    }

    pub(super) fn set_search_task_limit(&self, limit: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        let limit = audiolib_core::config::normalize_max_search_tasks(limit.max(1) as u32);
        let count = self
            .task_workspace
            .lock()
            .unwrap()
            .workspace
            .session
            .tasks
            .len();
        if limit < count as u32 {
            ui.set_max_search_tasks(self.max_search_tasks.load(Ordering::Acquire) as i32);
            ui.set_status(self.localized(
                "请先关闭多余搜索任务，再降低上限",
                "Close extra search tasks before reducing the limit",
            ));
            return;
        }
        self.max_search_tasks.store(limit, Ordering::Release);
        ui.set_max_search_tasks(limit as i32);
        *self.single_click_play_pending.lock().unwrap() = true;
        self.single_click_play_wake.notify_one();
    }

    pub(super) fn create_search_task(self: &Arc<Self>) {
        if !self.available() {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.workspace_mutations_allowed(&ui) {
            return;
        }
        if self.task_workspace.lock().unwrap().loading {
            return;
        }
        if let Err(error) = self.enqueue_current_metadata(&ui) {
            ui.set_status(error.into());
            return;
        }
        self.capture_search_task(&ui);
        let mut state = self.task_workspace.lock().unwrap();
        if state.workspace.session.tasks.len()
            >= self.max_search_tasks.load(Ordering::Acquire) as usize
        {
            ui.set_status(self.localized(
                "搜索任务已达上限，请先关闭一个任务",
                "Search task limit reached; close a task first",
            ));
            return;
        }
        let prefs = self.audio_table.lock().unwrap();
        let task = fresh_task(
            prefs.order_by,
            prefs.descending,
            search_scope_from_index(ui.get_search_scope_index()),
            self.chinese.load(Ordering::Acquire),
        );
        let id = task.id.clone();
        state.workspace.session.tasks.push(task);
        state.workspace.session.active_task_id = Some(id.clone());
        drop(prefs);
        drop(state);
        self.restore_search_task(&id);
    }

    pub(super) fn switch_search_task(self: &Arc<Self>, id: &str) {
        let was_ai_batch = if let Some(ui) = self.ui.upgrade() {
            let was_ai_batch = ui.get_ai_batch_searching();
            self.cancel_ai_task_batch(&ui);
            was_ai_batch
        } else {
            false
        };
        self.switch_search_task_impl(id, was_ai_batch);
    }

    /// Automatic batches share normal restore/capture without cancelling their own queue.
    pub(super) fn switch_ai_batch_task(self: &Arc<Self>, id: &str) {
        self.switch_search_task_impl(id, false);
    }

    fn switch_search_task_impl(self: &Arc<Self>, id: &str, cancel_ai_restore: bool) {
        if !self.available() {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        {
            let state = self.task_workspace.lock().unwrap();
            if (state.loading && !(cancel_ai_restore && state.restoring))
                || state.workspace.session.active_task_id.as_deref() == Some(id)
                || !state
                    .workspace
                    .session
                    .tasks
                    .iter()
                    .any(|task| task.id == id)
            {
                return;
            }
        }
        if let Err(error) = self.enqueue_current_metadata(&ui) {
            ui.set_status(error.into());
            return;
        }
        self.capture_search_task(&ui);
        self.task_workspace
            .lock()
            .unwrap()
            .workspace
            .session
            .active_task_id = Some(id.to_owned());
        self.restore_search_task(id);
    }

    /// Create an AI query task with the displayed task's library scope and filters.
    pub(super) fn open_ai_query(self: &Arc<Self>, ui: &AppWindow, query: &str) {
        let _ = self.open_ai_queries(ui, &[query.to_owned()]);
    }

    /// Create a bounded batch from one captured scope, then activate the first.
    /// Return the new IDs so AI batching can prime their ordinary result caches.
    pub(super) fn open_ai_queries(
        self: &Arc<Self>,
        ui: &AppWindow,
        queries: &[String],
    ) -> Vec<String> {
        if queries.is_empty()
            || queries.len() > super::ai_search::MAX_AI_RECOMMENDATIONS
            || queries
                .iter()
                .any(|q| audiolib_core::ai_search::validate_ai_query(q).is_err())
        {
            return Vec::new();
        }
        if !self.available() || !self.workspace_mutations_allowed(ui) {
            return Vec::new();
        }
        if self.task_workspace.lock().unwrap().loading {
            return Vec::new();
        }
        if let Err(error) = self.enqueue_current_metadata(ui) {
            ui.set_status(error.into());
            return Vec::new();
        }
        self.capture_search_task(ui);
        let mut state = self.task_workspace.lock().unwrap();
        if state.workspace.session.tasks.len() + queries.len()
            > self.max_search_tasks.load(Ordering::Acquire) as usize
        {
            let message = self.localized(
                "剩余任务名额不足，请先关闭部分任务；未创建新任务",
                "Not enough task slots; close some tasks first. No new tasks were created",
            );
            ui.set_status(message.clone());
            ui.set_ai_status(message);
            return Vec::new();
        }
        let Some(current) = state
            .workspace
            .session
            .tasks
            .iter()
            .find(|t| Some(&t.id) == state.workspace.session.active_task_id.as_ref())
        else {
            return Vec::new();
        };
        let current_definition = current.definition.clone();
        let id = unique_id();
        let mut ids = Vec::with_capacity(queries.len());
        for (index, query) in queries.iter().enumerate() {
            let task_id = if index == 0 { id.clone() } else { unique_id() };
            ids.push(task_id.clone());
            let mut definition = current_definition.clone();
            definition.query = query.clone();
            state.workspace.session.tasks.push(SearchTask {
                id: task_id,
                title: query.chars().take(60).collect(),
                title_is_custom: true,
                definition,
                view: SearchTaskView::default(),
                saved_search_id: None,
            });
        }
        state.workspace.session.active_task_id = Some(id.clone());
        drop(state);
        self.restore_search_task(&id);
        ids
    }

    /// Query-only batch readiness; no provider I/O is performed on the event loop.
    /// None means navigation, identity validation or workspace protection stopped it.
    pub(super) fn ai_task_batch_ready(&self, id: &str) -> Option<bool> {
        let state = self.task_workspace.lock().unwrap();
        if state.protected
            || state.restore_failed
            || state.workspace.session.active_task_id.as_deref() != Some(id)
            || !state
                .workspace
                .session
                .tasks
                .iter()
                .any(|task| task.id == id)
            || (!state.loading
                && !state.restoring
                && (state.unavailable_folder.is_some() || state.unavailable_album.is_some()))
        {
            return None;
        }
        Some(
            !state.loading
                && !state.restoring
                && state.page_complete
                && state.page_revision.is_some()
                && state.page_revision == state.folders_revision
                && state
                    .caches
                    .get(id)
                    .is_some_and(|cache| Some(cache.revision) == state.page_revision),
        )
    }

    /// Inspect a published task cache without issuing another provider query.
    pub(super) fn ai_task_batch_has_results(&self, id: &str) -> Option<bool> {
        self.task_workspace
            .lock()
            .unwrap()
            .caches
            .get(id)
            .map(|cache| !cache.records.is_empty())
    }

    /// Capture valid editor conditions, then reuse their admitted provider request.
    /// Unavailable identities and unsubmitted invalid drafts cannot seed AI probes.
    pub(super) fn ai_search_probe_request(&self, ui: &AppWindow) -> Option<SearchRequest> {
        self.capture_search_task(ui);
        self.ai_condition_request(false)
    }

    /// Validate the captured condition editors while ignoring a query-only draft.
    pub(super) fn ai_captured_condition_request(&self) -> Option<SearchRequest> {
        self.ai_condition_request(true)
    }

    fn ai_condition_request(&self, ignore_query_draft: bool) -> Option<SearchRequest> {
        {
            let state = self.task_workspace.lock().unwrap();
            if state.loading
                || state.restoring
                || state.restore_failed
                || state.unavailable_folder.is_some()
                || state.unavailable_album.is_some()
            {
                return None;
            }
        }
        let request = self.request.lock().unwrap().clone();
        let state = self.task_workspace.lock().unwrap();
        let mut task = state
            .workspace
            .session
            .tasks
            .iter()
            .find(|task| Some(&task.id) == state.workspace.session.active_task_id.as_ref())
            .cloned()?;
        if ignore_query_draft {
            task.view
                .raw_inputs
                .insert("query".into(), task.definition.query.clone());
        }
        if !task_inputs_valid(&task) {
            return None;
        }
        let expected = task.definition.to_request(request.limit, request.offset);
        (request.query == expected.query
            && (request.scope == expected.scope
                || (expected.scope == SearchScope::All && request.scope == SearchScope::Main))
            && request.folder_id == expected.folder_id
            && request.include_subfolders == expected.include_subfolders
            && request.filters == expected.filters
            && request.order_by == expected.order_by
            && request.descending == expected.descending)
            .then_some(request)
    }

    pub(super) fn close_search_task(self: &Arc<Self>, id: &str) {
        if !self.available() {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.workspace_mutations_allowed(&ui) {
            return;
        }
        if self.task_workspace.lock().unwrap().loading {
            return;
        }
        if let Err(error) = self.enqueue_current_metadata(&ui) {
            ui.set_status(error.into());
            return;
        }
        self.capture_search_task(&ui);
        let mut state = self.task_workspace.lock().unwrap();
        let Some(index) = state
            .workspace
            .session
            .tasks
            .iter()
            .position(|task| task.id == id)
        else {
            return;
        };
        let active = state.workspace.session.active_task_id.as_deref() == Some(id);
        state.workspace.session.tasks.remove(index);
        state.caches.remove(id);
        state.histories.remove(id);
        if state.workspace.session.tasks.is_empty() {
            state.workspace.session.tasks.push(fresh_task(
                SortOrder::Relevance,
                false,
                search_scope_from_index(ui.get_search_scope_index()),
                self.chinese.load(Ordering::Acquire),
            ));
        }
        let next = state.workspace.session.tasks
            [index.min(state.workspace.session.tasks.len() - 1)]
        .id
        .clone();
        if active {
            state.workspace.session.active_task_id = Some(next.clone());
        }
        drop(state);
        if active {
            self.restore_search_task(&next);
        } else {
            self.publish_search_tasks(&ui);
            self.queue_workspace_save();
        }
    }

    fn rename_search_task(&self, id: &str, name: &str, saved: bool) {
        if !self.available() {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.workspace_mutations_allowed(&ui) {
            return;
        }
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
            ui.set_status(self.localized(
                "任务名称须为 1–100 个字符",
                "Task names must contain 1–100 characters",
            ));
            return;
        }
        let mut state = self.task_workspace.lock().unwrap();
        if saved {
            if let Some(task) = state
                .workspace
                .favorites
                .iter_mut()
                .find(|task| task.id == id)
            {
                task.title = name.to_owned();
                task.title_is_custom = true;
            }
        } else if let Some(task) = state
            .workspace
            .session
            .tasks
            .iter_mut()
            .find(|task| task.id == id)
        {
            task.title = name.to_owned();
            task.title_is_custom = true;
        }
        drop(state);
        self.publish_search_tasks(&ui);
        self.queue_workspace_save();
    }

    pub(super) fn toggle_search_task_favorite(self: &Arc<Self>, id: &str) {
        if !self.available() {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.workspace_mutations_allowed(&ui) {
            return;
        }
        self.capture_search_task(&ui);
        let mut state = self.task_workspace.lock().unwrap();
        let Some(index) = state
            .workspace
            .session
            .tasks
            .iter()
            .position(|task| task.id == id)
        else {
            return;
        };
        let task = state.workspace.session.tasks[index].clone();
        if let Some(saved_id) = task.saved_search_id {
            drop(state);
            self.delete_saved_search(&saved_id);
            return;
        }
        if !task_inputs_valid(&task) {
            ui.set_status(self.localized(
                "请先修正检索条件，再收藏任务",
                "Correct the search conditions before saving a task",
            ));
            return;
        }
        let saved_id = unique_id();
        state.workspace.favorites.push(SavedSearchTask {
            id: saved_id.clone(),
            title: task.title,
            title_is_custom: task.title_is_custom,
            definition: task.definition,
        });
        state.workspace.session.tasks[index].saved_search_id = Some(saved_id);
        drop(state);
        self.publish_search_tasks(&ui);
        self.queue_workspace_save();
    }

    fn delete_saved_search(&self, id: &str) {
        if !self.available() {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.workspace_mutations_allowed(&ui) {
            return;
        }
        let mut state = self.task_workspace.lock().unwrap();
        state.workspace.favorites.retain(|saved| saved.id != id);
        for task in &mut state.workspace.session.tasks {
            if task.saved_search_id.as_deref() == Some(id) {
                task.saved_search_id = None;
            }
        }
        drop(state);
        if let Some(ui) = self.ui.upgrade() {
            self.publish_search_tasks(&ui);
        }
        self.queue_workspace_save();
    }

    pub(super) fn update_saved_search(&self, id: &str) {
        if !self.available() {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.workspace_mutations_allowed(&ui) {
            return;
        }
        self.capture_search_task(&ui);
        let mut state = self.task_workspace.lock().unwrap();
        let task = state
            .workspace
            .session
            .tasks
            .iter()
            .find(|task| Some(&task.id) == state.workspace.session.active_task_id.as_ref())
            .cloned();
        let Some(task) = task.filter(task_inputs_valid) else {
            ui.set_status(
                self.localized("请先修正检索条件", "Correct the search conditions first"),
            );
            return;
        };
        if let Some(saved) = state
            .workspace
            .favorites
            .iter_mut()
            .find(|saved| saved.id == id)
        {
            saved.definition = task.definition;
        }
        drop(state);
        self.publish_search_tasks(&ui);
        self.queue_workspace_save();
    }

    pub(super) fn open_saved_search(self: &Arc<Self>, id: &str) {
        if !self.available() {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.workspace_mutations_allowed(&ui) {
            return;
        }
        if let Err(error) = self.enqueue_current_metadata(&ui) {
            ui.set_status(error.into());
            return;
        }
        self.capture_search_task(&ui);
        let mut state = self.task_workspace.lock().unwrap();
        if state.loading {
            return;
        }
        let Some(saved) = state
            .workspace
            .favorites
            .iter()
            .find(|saved| saved.id == id)
            .cloned()
        else {
            return;
        };
        if let Some(existing) = state.workspace.session.tasks.iter_mut().find(|task| {
            same_search_definition(&task.definition, &saved.definition) && task_inputs_valid(task)
        }) {
            // Opening a named favorite binds that favorite even when its search
            // can reuse an existing tab. Preserve the tab's independent title.
            existing.saved_search_id = Some(saved.id);
            let existing = existing.id.clone();
            drop(state);
            self.publish_search_tasks(&ui);
            self.queue_workspace_save();
            self.switch_search_task(&existing);
            return;
        }
        if state.workspace.session.tasks.len()
            >= self.max_search_tasks.load(Ordering::Acquire) as usize
        {
            ui.set_status(self.localized(
                "搜索任务已达上限，请先关闭一个任务",
                "Search task limit reached; close a task first",
            ));
            return;
        }
        let task = SearchTask {
            id: unique_id(),
            title: saved.title,
            title_is_custom: saved.title_is_custom,
            definition: saved.definition,
            saved_search_id: Some(saved.id),
            view: SearchTaskView::default(),
        };
        let id = task.id.clone();
        state.workspace.session.tasks.push(task);
        state.workspace.session.active_task_id = Some(id.clone());
        drop(state);
        self.restore_search_task(&id);
    }

    fn prepare_search_task_restore(
        &self,
        ui: &AppWindow,
        id: &str,
    ) -> Option<(SearchTask, Option<TaskCache>, u64)> {
        let preferences = self.audio_table.lock().unwrap().clone();
        let (task, cache, epoch) = {
            let mut state = self.task_workspace.lock().unwrap();
            // Reconcile every cold task before restoring any of its positions.
            // A settings save and workspace save need not finish together.
            let mut reset_ids = Vec::new();
            for task in &mut state.workspace.session.tasks {
                if reconcile_paging_view(&mut task.view, &preferences) {
                    reset_ids.push(task.id.clone());
                }
            }
            for id in reset_ids {
                state.caches.remove(&id);
            }
            let task = state
                .workspace
                .session
                .tasks
                .iter()
                .find(|task| task.id == id)
                .cloned()?;
            state
                .histories
                .entry(task.id.clone())
                .or_insert_with(|| SearchHistory::new(&task))
                .finish_typing();
            state.pending_history = None;
            state.workspace.session.active_task_id = Some(task.id.clone());
            state.epoch += 1;
            state.page_revision = None;
            state.folders_revision = None;
            state.page_complete = false;
            state.restoring = true;
            state.deferred_search = None;
            state.restore_failed = false;
            state.pending_view = None;
            state.resume_after_close = None;
            // Until the folder reference has been checked, it is an unavailable
            // scope rather than a usable numeric ID from another task or library.
            state.unavailable_folder = task.definition.folder.clone();
            (task, state.caches.get(id).cloned(), state.epoch)
        };
        self.search_cancel
            .lock()
            .unwrap()
            .store(true, Ordering::Release);
        self.search_generation.fetch_add(1, Ordering::AcqRel);
        ui.set_albums(ModelRc::new(VecModel::<crate::AlbumRow>::default()));
        self.tree_generation.fetch_add(1, Ordering::AcqRel);
        // Load admission uses this same mutex. An older selection cannot pass its
        // generation check and enqueue Load after the task switch has cancelled it.
        {
            let mut remembered = self.latest_selection.lock().unwrap();
            self.selection_generation.fetch_add(1, Ordering::AcqRel);
            self.clear_remote_audition_status();
            *remembered = None;
            *self.selection_job.lock().unwrap() = None;
            *self.selection_audio_job.lock().unwrap() = None;
        }
        self.invalidate_waveform();
        self.list_waveforms.invalidate();
        *self.search_job.lock().unwrap() = None;
        *self.facet_job.lock().unwrap() = None;
        *self.search_publication.lock().unwrap() = None;
        // Install one safe runtime for B before any fallible I/O. If validation
        // fails, none of A's request, directory IDs or checked rows can leak into B.
        self.result_pages.lock().unwrap().clear();
        self.window_coverage.lock().unwrap().take();
        *self.request.lock().unwrap() = task.definition.to_request(
            cache.as_ref().map_or_else(
                || {
                    task_result_window_limit_with_policy(
                        &task.view,
                        task_viewport_rows(ui),
                        &preferences,
                    )
                },
                |cache| {
                    cache
                        .limit
                        .clamp(self.result_page_size(), self.result_window_limit())
                },
            ),
            task.view.offset,
        );
        let stats = self.tree.lock().unwrap().stats.clone();
        *self.tree.lock().unwrap() = TreeState {
            stats,
            ..Default::default()
        };
        self.multi_selection.lock().unwrap().clear();
        *self.selection_anchor.lock().unwrap() = None;
        ui.set_task_restoring(true);
        ui.set_search_workspace_loading(true);
        ui.set_searching(false);
        ui.set_folder_counts_pending(false);
        apply_task_controls(ui, &task);
        self.replace_result_records(Vec::new());
        *self.selected.lock().unwrap() = None;
        ui.set_rows(ModelRc::new(VecModel::<AudioRow>::default()));
        ui.set_selected_id("".into());
        ui.set_has_selection(false);
        ui.set_selected_row(-1);
        ui.set_selected_folder(-1);
        ui.set_selected_folder_id("".into());
        ui.set_selected_folder_path("".into());
        ui.set_checked_count(0);
        ui.set_can_previous(false);
        ui.set_can_next(false);
        ui.set_result_summary("".into());
        ui.set_page_label(
            (task.view.offset / self.result_page_size() + 1)
                .to_string()
                .into(),
        );
        ui.set_folders(ModelRc::new(VecModel::<FolderRow>::default()));
        ui.set_crumbs(ModelRc::new(VecModel::<CrumbRow>::default()));
        self.publish_search_tasks(ui);
        let index = self
            .task_workspace
            .lock()
            .unwrap()
            .workspace
            .session
            .tasks
            .iter()
            .position(|task| task.id == id);
        if let Some(index) = index {
            ui.invoke_reveal_search_task(index as i32);
        }
        Some((task, cache, epoch))
    }

    fn finish_search_task_restore(
        self: &Arc<Self>,
        ui: &AppWindow,
        task_id: &str,
        epoch: u64,
        result: Result<ResolvedTask, String>,
    ) {
        if self.shutdown.load(Ordering::Acquire)
            || self.task_workspace.lock().unwrap().epoch != epoch
        {
            return;
        }
        if self.closing.load(Ordering::Acquire) {
            let mut state = self.task_workspace.lock().unwrap();
            state.restoring = false;
            state.restore_failed = true;
            state.resume_after_close = Some(WorkspaceResume::Task(task_id.to_owned()));
            return;
        }
        ui.set_search_workspace_loading(false);
        {
            let mut state = self.task_workspace.lock().unwrap();
            state.restoring = false;
            state.loading = false;
            state.deferred_search = None;
        }
        match result {
            Ok((task, cache, selected, folder_missing, folders)) => {
                self.task_workspace.lock().unwrap().restore_failed = false;
                self.apply_search_task(ui, task, cache, selected, folder_missing, folders);
                let protected = self.task_workspace.lock().unwrap().protected;
                if !protected && self.workspace_writes.lock().unwrap().errors.is_empty() {
                    ui.set_search_workspace_error("".into());
                }
            }
            Err(error) => {
                self.task_workspace.lock().unwrap().restore_failed = true;
                ui.set_task_restoring(false);
                self.resume_task_waveform(ui);
                ui.set_search_workspace_error(self.localized(
                    "任务恢复失败，原任务条件已保留；按 F5 重试，或切换到其他任务",
                    "Task restore failed. Original conditions are retained; press F5 to retry or switch to another task",
                ));
                ui.set_status(error.into());
                // Only the active ID changed: save the intact owned snapshots,
                // never capture the deliberately empty failed-restore view.
                self.queue_workspace_save();
            }
        }
    }

    fn restore_search_task(self: &Arc<Self>, id: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let Some((task, cache, epoch)) = self.prepare_search_task_restore(&ui, id) else {
            return;
        };
        let provider = self.provider();
        let c = self.clone();
        std::thread::spawn(move || {
            let task_id = task.id.clone();
            let result = resolve_task(&provider, task, cache);
            let c2 = c.clone();
            post(c.ui.clone(), move |ui| {
                c2.finish_search_task_restore(&ui, &task_id, epoch, result);
            });
        });
    }

    fn apply_search_task(
        self: &Arc<Self>,
        ui: &AppWindow,
        task: SearchTask,
        cache: Option<TaskCache>,
        selected: Option<AudioFile>,
        folder_missing: bool,
        folders: Vec<Folder>,
    ) {
        let album_missing = album_filter_unavailable(&task.definition);
        let preferences = self.audio_table.lock().unwrap().clone();
        self.result_pages.lock().unwrap().clear();
        self.window_coverage.lock().unwrap().take();
        apply_task_controls(ui, &task);
        let mut request = task.definition.to_request(
            cache.as_ref().map_or_else(
                || {
                    task_result_window_limit_with_policy(
                        &task.view,
                        task_viewport_rows(ui),
                        &preferences,
                    )
                },
                |cache| {
                    cache
                        .limit
                        .clamp(self.result_page_size(), self.result_window_limit())
                },
            ),
            task.view.offset,
        );
        if let Some(cache) = &cache {
            // resolve_task validated this execution scope on its background worker.
            // Do not reinterpret fallback Main rows as the saved All preference.
            request.scope = cache.executed_scope;
        }
        *self.request.lock().unwrap() = request;
        let stats = self.tree.lock().unwrap().stats.clone();
        *self.tree.lock().unwrap() = cache.as_ref().map_or_else(
            || TreeState {
                stats,
                ..Default::default()
            },
            |cache| cache.tree.clone(),
        );
        {
            let mut tree = self.tree.lock().unwrap();
            tree.selected = task
                .definition
                .folder
                .as_ref()
                .filter(|_| !folder_missing)
                .map(|folder| folder.id);
            if cache.is_none() && !folders.is_empty() {
                tree.known = Arc::new(
                    folders
                        .iter()
                        .map(|folder| (folder.id, folder.clone()))
                        .collect(),
                );
                tree.matches = Arc::new(folders);
            }
            tree.expanded = task
                .view
                .expanded_folders
                .iter()
                .map(|folder| folder.id)
                .collect();
        }
        *self.multi_selection.lock().unwrap() =
            task.view.checked_audio.iter().map(|file| file.id).collect();
        *self.selection_anchor.lock().unwrap() =
            task.view.selection_anchor.as_ref().map(|file| file.id);
        *self.selected.lock().unwrap() = selected.clone();
        if let Some(file) = selected {
            let (file, dirty) = self.metadata.lock().unwrap().for_display(&file, 0);
            *self.selected.lock().unwrap() = Some(file.clone());
            present_file(ui, &file);
            self.queue_artwork(&file);
            ui.set_metadata_dirty(dirty);
            self.restore_task_audio_selection(&file);
        } else {
            ui.set_selected_id("".into());
            ui.set_has_selection(false);
            ui.set_selected_name("".into());
            ui.set_selected_path("".into());
            ui.set_metadata_dirty(false);
        }
        self.resume_task_waveform(ui);
        let records = cache
            .as_ref()
            .map_or_else(Vec::new, |cache| cache.records.clone());
        self.publish_result_records(ui, records, false);
        ui.set_selected_folder_id(
            task.definition
                .folder
                .as_ref()
                .map_or_else(String::new, |folder| folder.id.to_string())
                .into(),
        );
        ui.set_selected_folder_path(
            task.definition
                .folder
                .as_ref()
                .map_or("", |folder| folder.path.as_str())
                .into(),
        );
        let (visible, expanded) = {
            let tree = self.tree.lock().unwrap();
            (tree.visible.clone(), tree.expanded.clone())
        };
        ui.set_folders(ModelRc::new(FolderTreeModel {
            visible,
            expanded,
            matches: RefCell::new(Weak::new()),
        }));
        ui.set_crumbs(ModelRc::new(VecModel::<CrumbRow>::default()));
        ui.set_result_summary(
            cache
                .as_ref()
                .map_or("", |cache| cache.summary.as_str())
                .into(),
        );
        ui.set_page_label(
            cache
                .as_ref()
                .map_or("1", |cache| cache.page.as_str())
                .into(),
        );
        ui.set_can_previous(cache.as_ref().is_some_and(|cache| cache.previous));
        ui.set_can_next(cache.as_ref().is_some_and(|cache| cache.next));
        if let Some(coverage) = cache
            .as_ref()
            .and_then(|cache| cache.window_coverage.clone())
        {
            let request = self.request.lock().unwrap().clone();
            self.result_pages
                .lock()
                .unwrap()
                .install_window(&request, &coverage);
            *self.window_coverage.lock().unwrap() = Some(coverage);
        }
        {
            let mut state = self.task_workspace.lock().unwrap();
            state.page_revision = cache.as_ref().map(|cache| cache.revision);
            state.folders_revision = state.page_revision;
            state.page_complete = cache.is_some();
            state.unavailable_folder = task.definition.folder.clone().filter(|_| folder_missing);
            state.unavailable_album = task.definition.filters.album_id.filter(|_| album_missing);
            let previous = state
                .workspace
                .session
                .tasks
                .iter()
                .find(|stored| stored.id == task.id)
                .map(|stored| stored.definition.clone());
            if let Some(previous) = previous
                && let Some(history) = state.histories.get_mut(&task.id)
            {
                history.reconcile_current(&previous, &task);
            }
            if let Some(stored) = state
                .workspace
                .session
                .tasks
                .iter_mut()
                .find(|stored| stored.id == task.id)
            {
                *stored = task.clone();
            }
        }
        if album_missing || folder_missing {
            let request = self.request.lock().unwrap().clone();
            self.show_unavailable_index(ui, &request, album_missing);
        } else if cache.is_none() {
            self.task_workspace.lock().unwrap().pending_view = Some(task.view.clone());
            self.request_navigation_search(ui, true, false);
        } else {
            self.admit_displayed_window_reads();
            self.reload_tree();
            // The cache owns its folder tree. Album rows and bindings were cleared
            // during restore and must be read from this task's own snapshot.
            if self.album_facets_available() {
                let request = self.request.lock().unwrap().clone();
                self.queue_task_facets(request, FacetMode::CachedPage);
            }
        }
        self.restore_task_scroll(ui, &task.view);
        self.publish_search_tasks(ui);
        self.queue_workspace_save();
    }

    fn task_selection_is_loaded(
        &self,
        file: &AudioFile,
        status: &audiolib_audio::PlaybackStatus,
    ) -> bool {
        if file.missing
            || status.sample_rate == 0
            || matches!(
                status.state,
                PlaybackState::Empty | PlaybackState::Loading | PlaybackState::Error
            )
            || status.generation == self.removed_audio_generation.load(Ordering::Acquire)
        {
            return false;
        }
        let Some(path) = status.file_path.as_deref() else {
            return false;
        };
        if self.remote_read_only() {
            // waveform_file may prefer the newly displayed row, so it cannot
            // prove which server record the engine actually loaded.
            self.remote_wave_file(path).is_some_and(|loaded| {
                loaded.id == file.id
                    && audiolib_db::indexed_paths_equal(&loaded.file_path, &file.file_path)
            })
        } else {
            audiolib_db::indexed_paths_equal(&path.to_string_lossy(), &file.file_path)
        }
    }

    fn restore_task_audio_selection(&self, file: &AudioFile) {
        let loaded = self.task_selection_is_loaded(file, &self.audio.status());
        let mut pending = self.audio_reload.lock().unwrap();
        if !loaded {
            *pending = Some(file.id);
        } else if *pending != Some(file.id) {
            // Clear a different task's marker, but retain a matching marker from
            // an explicitly failed/incomplete Load that still needs a retry.
            *pending = None;
        }
    }

    /// Switching invalidates any outstanding image publication, including one
    /// for audio which remains loaded. Requeue its Waveform without loading or
    /// playing audio; an unchanged playback generation will not trigger it again.
    fn resume_task_waveform(&self, ui: &AppWindow) {
        let status = self.audio.status();
        if let Some(file) = self.task_waveform_source(&status) {
            self.queue_waveform(&file);
        } else {
            ui.set_waveform_ready(false);
            ui.set_waveform_image(Image::default());
            ui.set_waveform_info("".into());
        }
    }

    fn task_waveform_source(&self, status: &audiolib_audio::PlaybackStatus) -> Option<AudioFile> {
        // In server mode the general preview helper may prefer the inspector's
        // row. A task switch does not load that row: the loaded or pending global
        // source keeps its Waveform. Its remote mapping supplies original source
        // Metadata even before a Loading status exposes its decoded sample rate.
        let mapped_source = (self.remote_read_only()
            && (status.state == PlaybackState::Loading
                || (status.sample_rate > 0
                    && !matches!(status.state, PlaybackState::Empty | PlaybackState::Error))))
        .then(|| {
            status
                .file_path
                .as_deref()
                .and_then(|path| self.remote_wave_file(path))
        })
        .flatten();
        mapped_source
            .or_else(|| self.waveform_file(status))
            .or_else(|| {
                let selected = self.selected.lock().unwrap().clone()?;
                // A local Load may still be finishing when a tab restores its
                // matching row. The status observer assumes that row's Waveform
                // was queued already, so use its Metadata while Loading rather
                // than waiting for an observer which will skip the same path.
                (status.file_path.is_none()
                    || (status.state == PlaybackState::Loading
                        && status.file_path.as_deref().is_some_and(|path| {
                            audiolib_db::indexed_paths_equal(
                                &path.to_string_lossy(),
                                &selected.file_path,
                            )
                        })))
                .then_some(selected)
            })
            .filter(|file| !file.missing)
    }

    /// Stored workspace scopes use a `server-` prefix for a server library and any
    /// other non-empty string for a local library. An empty scope is not loaded yet.
    fn workspace_scope_matches_source(scope: &str, remote: bool) -> bool {
        if scope.is_empty() {
            return true;
        }
        remote == scope.starts_with("server-")
    }

    fn result_scroll_belongs_to_workspace(&self) -> bool {
        let remote = self.remote_read_only();
        let state = self.task_workspace.lock().unwrap();
        let scope = state
            .target
            .as_ref()
            .map(|target| target.library_scope.as_str())
            .filter(|scope| !scope.is_empty())
            .unwrap_or(state.workspace.library_scope.as_str());
        Self::workspace_scope_matches_source(scope, remote)
    }

    fn restore_task_scroll(&self, ui: &AppWindow, view: &SearchTaskView) {
        if !self.result_scroll_belongs_to_workspace() {
            return;
        }
        let rows = ui.get_rows().row_count();
        // No rows yet (or an empty page): park the result list at the top. The saved
        // row index stays on the task and is applied only after rows are published.
        let (y, x) = if rows == 0 {
            (0.0, 0.0)
        } else {
            let row_height = ui.get_task_result_row_height().max(1.0);
            let top = view.list_top_row.min(rows - 1);
            let fraction = view.list_row_offset.clamp(0.0, 0.999);
            (-((top as f32) + fraction) * row_height, view.list_scroll_x)
        };
        ui.invoke_restore_search_task_viewport(
            y,
            x,
            view.folder_scroll_y,
            view.filter_scroll_y,
            view.inspector_scroll_y,
        );
    }

    pub(super) fn search_task_page_ready(&self, ui: &AppWindow, revision: Option<u64>) {
        self.task_workspace.lock().unwrap().page_revision = revision;
        // Rows for this page are already on the list. Apply a scroll that was
        // parked while the page was still empty (task switch or library reload).
        let pending_scroll = self.task_workspace.lock().unwrap().pending_view.take();
        if let Some(view) = pending_scroll {
            self.restore_task_scroll(ui, &view);
        }
        self.persist_search_task(ui);
        let state = self.task_workspace.lock().unwrap();
        if !state.protected
            && !state.restore_failed
            && self.workspace_writes.lock().unwrap().errors.is_empty()
        {
            ui.set_search_workspace_error("".into());
        }
    }

    pub(super) fn search_task_folders_ready(&self, revision: Option<u64>) {
        self.task_workspace.lock().unwrap().folders_revision = revision;
    }

    pub(super) fn search_task_directory_ready(&self, ui: &AppWindow) {
        self.task_workspace.lock().unwrap().page_complete = true;
        let view = self.task_workspace.lock().unwrap().pending_view.take();
        if let Some(view) = view {
            self.restore_task_scroll(ui, &view);
        }
        self.persist_search_task(ui);
    }
}

/// The whole window height is a conservative upper bound for the result viewport,
/// including while a task's cleared model has not completed its new layout.
fn task_viewport_rows(ui: &AppWindow) -> usize {
    let height = ui
        .window()
        .size()
        .to_logical(ui.window().scale_factor())
        .height;
    (height / ui.get_task_result_row_height().max(1.0)).ceil() as usize
}

/// Include the saved top row's full screen when no result cache survives.
/// Continuous positions stay within 600 rows; explicit pages use their fixed size.
fn task_result_window_limit_with_policy(
    view: &SearchTaskView,
    visible_rows: usize,
    preferences: &AudioTablePreferences,
) -> usize {
    if preferences.pagination_enabled {
        return preferences
            .page_size
            .clamp(1, audiolib_core::config::MAX_SEARCH_PAGE_SIZE) as usize;
    }
    view.list_top_row
        .saturating_add(visible_rows.max(1))
        .div_ceil(PAGE_SIZE)
        .clamp(1, 3)
        * PAGE_SIZE
}

#[cfg(test)]
fn task_result_window_limit(view: &SearchTaskView, visible_rows: usize) -> usize {
    task_result_window_limit_with_policy(view, visible_rows, &AudioTablePreferences::default())
}

fn task_inputs_valid(task: &SearchTask) -> bool {
    let mut request = task.definition.to_request(PAGE_SIZE, task.view.offset);
    let raw = &task.view.raw_inputs;
    if !raw.is_empty() {
        let samples = [0, 44_100, 48_000, 88_200, 96_000, 192_000];
        let bits = [0, 16, 24, 32];
        let channels = [0, 1, 2, 4, 6, 8];
        let sample = samples
            .get(task.view.sample_filter as usize)
            .copied()
            .unwrap_or(0);
        let bit = bits
            .get(task.view.bit_filter as usize)
            .copied()
            .unwrap_or(0);
        let channel = channels
            .get(task.view.channel_filter as usize)
            .copied()
            .unwrap_or(0);
        request.filters.sample_rate = (sample > 0).then_some(sample);
        request.filters.bit_depth = (bit > 0).then_some(bit);
        request.filters.channels = (channel > 0).then_some(channel);
        request.filters.visibility = match task.view.visibility_index {
            1 => FileVisibility::Missing,
            2 => FileVisibility::All,
            _ => FileVisibility::Present,
        };
    }
    if let Some(value) = raw.get("favorites_only") {
        request.filters.favorites_only = value == "true";
    }
    if let Some(value) = raw.get("tagged_only") {
        request.filters.tagged_only = value == "true";
    }
    if let Some(query) = raw.get("query") {
        request.query = query.clone();
    }
    for (key, destination) in [
        ("duration_min", &mut request.filters.duration_min),
        ("duration_max", &mut request.filters.duration_max),
    ] {
        if let Some(value) = raw.get(key) {
            *destination = if value.trim().is_empty() {
                None
            } else {
                let Ok(value) = value.trim().parse::<f64>() else {
                    return false;
                };
                Some(value)
            };
        }
    }
    if let Some(color) = raw.get("color_filter") {
        request.filters.color = (!color.trim().is_empty()).then(|| color.trim().to_owned());
    }
    if let Some(tags) = raw.get("tag_filter") {
        audiolib_core::tag_filter::apply_tag_terms(
            &mut request.filters,
            &audiolib_core::tag_filter::parse_tag_terms(tags),
        );
    }
    request.validate().is_ok()
        && !request.needs_more_search_text()
        && request.query == task.definition.query
        && request.filters == task.definition.filters
}

fn apply_task_controls(ui: &AppWindow, task: &SearchTask) {
    let definition = &task.definition;
    ui.set_search_scope_index(search_scope_index(definition.scope));
    ui.set_album_filter_unavailable(album_filter_unavailable(definition));
    let label = album_bindings::album_label(definition, ui.get_chinese()).unwrap_or_default();
    ui.set_album_filter(label.into());
    ui.set_album_filter_id(
        definition
            .filters
            .album_id
            .map(|id| id.to_string())
            .unwrap_or_default()
            .into(),
    );
    let view = &task.view;
    let raw = &view.raw_inputs;
    ui.set_query(
        raw.get("query")
            .unwrap_or(&definition.query)
            .as_str()
            .into(),
    );
    ui.set_duration_min(
        raw.get("duration_min")
            .cloned()
            .unwrap_or_else(|| {
                definition
                    .filters
                    .duration_min
                    .map_or_else(String::new, |value| value.to_string())
            })
            .into(),
    );
    ui.set_duration_max(
        raw.get("duration_max")
            .cloned()
            .unwrap_or_else(|| {
                definition
                    .filters
                    .duration_max
                    .map_or_else(String::new, |value| value.to_string())
            })
            .into(),
    );
    ui.set_color_filter(
        raw.get("color_filter")
            .cloned()
            .unwrap_or_else(|| definition.filters.color.clone().unwrap_or_default())
            .into(),
    );
    let tags = audiolib_core::tag_filter::format_tag_terms(
        &audiolib_core::tag_filter::tag_terms_of(&definition.filters),
    );
    ui.set_tag_filter(raw.get("tag_filter").unwrap_or(&tags).as_str().into());
    ui.set_tag_draft(raw.get("tag_draft").map_or("", String::as_str).into());
    let index = |values: &[u32], value: Option<u32>| {
        values
            .iter()
            .position(|candidate| Some(*candidate) == value)
            .map_or(0, |index| index as i32)
    };
    let has_raw = !raw.is_empty();
    ui.set_sample_filter(if has_raw {
        view.sample_filter
    } else {
        index(
            &[0, 44100, 48000, 88200, 96000, 192000],
            definition.filters.sample_rate,
        )
    });
    ui.set_bit_filter(if has_raw {
        view.bit_filter
    } else {
        index(
            &[0, 16, 24, 32],
            definition.filters.bit_depth.map(u32::from),
        )
    });
    ui.set_channel_filter(if has_raw {
        view.channel_filter
    } else {
        index(
            &[0, 1, 2, 4, 6, 8],
            definition.filters.channels.map(u32::from),
        )
    });
    ui.set_visibility_index(if has_raw {
        view.visibility_index
    } else {
        match definition.filters.visibility {
            FileVisibility::Present => 0,
            FileVisibility::Missing => 1,
            FileVisibility::All => 2,
        }
    });
    ui.set_favorites_only(
        raw.get("favorites_only")
            .map_or(definition.filters.favorites_only, |value| value == "true"),
    );
    ui.set_tagged_only(
        raw.get("tagged_only")
            .map_or(definition.filters.tagged_only, |value| value == "true"),
    );
    ui.set_sort_index(sort_index(definition.order_by));
    ui.set_sort_descending(definition.descending);
    ui.set_library_sidebar_page(view.sidebar_page);
    ui.set_favorites_category(view.favorites_category);
    ui.set_filters_visible(view.filters_visible);
    crate::tag_chips::relayout(ui);
    crate::tag_chips::update_color_swatch(ui);
}

type ResolvedTask = (
    SearchTask,
    Option<TaskCache>,
    Option<AudioFile>,
    bool,
    Vec<Folder>,
);

fn resolve_task(
    provider: &Arc<SqliteProvider>,
    mut task: SearchTask,
    cache: Option<TaskCache>,
) -> Result<ResolvedTask, String> {
    let album_missing = resolve_album_filter(provider, &mut task.definition)?;
    let resolve_audio = |reference: &SearchAudioRef| -> Result<Option<AudioFile>, String> {
        match provider.get_audio(reference.id) {
            Ok(file) if audiolib_db::indexed_paths_equal(&file.file_path, &reference.file_path) => {
                return Ok(Some(file));
            }
            Ok(_) | Err(audiolib_core::Error::NotFound(_)) => {}
            Err(error) => return Err(error.to_string()),
        }
        provider
            .find_audio_by_path(Path::new(&reference.file_path))
            .map_err(|error| error.to_string())
    };
    let resolve_folder = |reference: &SearchFolderRef| -> Result<Option<SearchFolderRef>, String> {
        match provider.get_folder(reference.id) {
            Ok(folder) if audiolib_db::indexed_paths_equal(&folder.path, &reference.path) => {
                return Ok(Some(folder_ref(&folder)));
            }
            Ok(_) | Err(audiolib_core::Error::NotFound(_)) => {}
            Err(error) => return Err(error.to_string()),
        }
        // Exact-first indexed lookup applies the stored path's identity
        // policy. Do not fold POSIX paths or enumerate the complete tree.
        provider
            .find_folder_by_path(Path::new(&reference.path))
            .map(|folder| folder.as_ref().map(folder_ref))
            .map_err(|error| error.to_string())
    };
    let folder_missing = if let Some(folder) = task.definition.folder.clone() {
        if let Some(resolved) = resolve_folder(&folder)? {
            task.definition.folder = Some(resolved);
            false
        } else {
            true
        }
    } else {
        false
    };
    task.view.expanded_folders = task
        .view
        .expanded_folders
        .iter()
        .map(resolve_folder)
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect();
    let selected = task
        .view
        .selected_audio
        .as_ref()
        .map(resolve_audio)
        .transpose()?
        .flatten();
    task.view.selected_audio = selected.as_ref().map(audio_ref);
    task.view.checked_audio = task
        .view
        .checked_audio
        .iter()
        .map(|reference| resolve_audio(reference).map(|file| file.as_ref().map(audio_ref)))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect();
    task.view.selection_anchor = task
        .view
        .selection_anchor
        .as_ref()
        .map(|reference| resolve_audio(reference).map(|file| file.as_ref().map(audio_ref)))
        .transpose()?
        .flatten();
    let expected_scope = if cache.is_some() {
        match task.definition.scope {
            SearchScope::All | SearchScope::Path => {
                let ready = provider
                    .path_search_ready()
                    .map_err(|error| error.to_string())?;
                match task.definition.scope {
                    SearchScope::All => Some(if ready {
                        SearchScope::All
                    } else {
                        SearchScope::Main
                    }),
                    SearchScope::Path if ready => Some(SearchScope::Path),
                    // A cold restore owns unavailable-path handling and any probe.
                    // Never reuse previously indexed path rows while it is absent.
                    _ => None,
                }
            }
            scope => Some(scope),
        }
    } else {
        None
    };
    let revision = provider
        .search_revision()
        .map_err(|error| error.to_string())?;
    let cache = cache.filter(|cache| {
        !folder_missing
            && !album_missing
            && cache.provider.ptr_eq(&Arc::downgrade(provider))
            && Some(cache.revision) == revision
            && Some(cache.executed_scope) == expected_scope
            && cache.window_coverage.as_ref().is_some_and(|coverage| {
                coverage.revision == Some(cache.revision)
                    && coverage.positions.len() == cache.records.len()
                    && coverage.positions.len() <= MAX_RESULT_WINDOW_ROWS
                    && coverage.before_raw == task.view.offset
            })
    });
    Ok((task, cache, selected, folder_missing, Vec::new()))
}
