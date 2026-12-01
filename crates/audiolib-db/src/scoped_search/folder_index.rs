// crates/audiolib-db/src/scoped_search/folder_index.rs
//! Keep the complete, ordered membership behind the most recent directory counts.
use super::*;
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

/// One bounded handoff from a foreground main tier to the folder worker.
pub(crate) struct PendingMain {
    pub revision: u64,
    pub query: String,
    pub scores: dir_search::MainScores,
}

pub(crate) struct FolderIndex {
    revision: u64,
    request: SearchRequest,
    total: u64,
    // Over-budget matches retain the count but fall back to SQL for pages.
    complete_membership: bool,
    // Each direct folder's hits are already in canonical global order.
    by_folder: HashMap<i64, Vec<usize>>,
    pub(super) ids: Vec<i64>,
}

pub(super) fn lookup(
    provider: &SqliteProvider,
    request: &SearchRequest,
    revision: u64,
) -> Option<Arc<FolderIndex>> {
    provider
        .scoped_folders
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .filter(|index| {
            index.revision == revision
                && index.request.query == request.query
                && index.request.scope == request.scope
                && index.request.filters == request.filters
                && index.request.order_by == request.order_by
                && index.request.descending == request.descending
        })
        .cloned()
}

pub(crate) fn completed_total(
    provider: &SqliteProvider,
    request: &SearchRequest,
    revision: u64,
) -> Option<u64> {
    if request.folder_id.is_some() {
        return None;
    }
    lookup(provider, request, revision).map(|index| index.total)
}

pub(super) fn membership(
    provider: &SqliteProvider,
    request: &SearchRequest,
    revision: u64,
) -> Option<Arc<FolderIndex>> {
    lookup(provider, request, revision).filter(|index| index.complete_membership)
}

fn check_cancel(cancel: Option<&AtomicBool>) -> Result<()> {
    if cancel.is_some_and(|flag| flag.load(Ordering::Acquire)) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

impl FolderIndex {
    /// Merge the selected direct folders until the page is full. Counts come
    /// from list lengths, including when the requested offset is past the end.
    pub(super) fn page_ids(
        &self,
        tx: &Connection,
        folder: i64,
        request: &SearchRequest,
        mut after: Option<i64>,
        cancel: Option<&AtomicBool>,
    ) -> Result<(Vec<i64>, usize, bool)> {
        let mut lists = Vec::new();
        let mut total = 0;
        let mut add = |folder: i64| {
            if let Some(list) = self.by_folder.get(&folder) {
                total += list.len();
                lists.push(list.as_slice());
            }
        };
        if request.include_subfolders {
            let mut stmt = tx
                .prepare_cached("SELECT descendant_id FROM folder_closure WHERE ancestor_id=?1")
                .map_err(db_error)?;
            let rows = stmt
                .query_map([folder], |row| row.get(0))
                .map_err(db_error)?;
            for id in rows {
                add(id.map_err(db_error)?);
            }
        } else {
            add(folder);
        }
        let mut skip = if after.is_some() { 0 } else { request.offset };
        let mut page = Vec::with_capacity(request.limit.min(total.saturating_sub(skip)));
        if skip >= total {
            return Ok((page, total, false));
        }
        let mut heads: BinaryHeap<_> = lists
            .iter()
            .enumerate()
            .map(|(i, list)| Reverse((list[0], i)))
            .collect();
        let mut visited = 0usize;
        while let Some(Reverse((_, i))) = heads.pop() {
            if visited.is_multiple_of(1024) {
                check_cancel(cancel)?;
            }
            visited += 1;
            let (&rank, rest) = lists[i].split_first().expect("queued nonempty folder");
            let id = self.ids[rank];
            if let Some(anchor) = after {
                if id == anchor {
                    after = None;
                }
            } else if skip > 0 {
                skip -= 1;
            } else {
                page.push(id);
                if page.len() == request.limit {
                    return Ok((page, total, visited < total));
                }
            }
            lists[i] = rest;
            if let Some(rank) = rest.first() {
                heads.push(Reverse((*rank, i)));
            }
        }
        Ok((page, total, false))
    }
}

pub(super) fn folders(
    provider: &SqliteProvider,
    request: &SearchRequest,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<Vec<Folder>> {
    let mut reader = provider.search_reader(cancel.clone())?;
    let before = provider.observe_search_revision()?;
    let tx = reader.transaction().map_err(db_error)?;
    tx.query_row("SELECT COUNT(*) FROM library_meta", [], |row| {
        row.get::<_, i64>(0)
    })
    .map_err(db_error)?;
    let revision = provider.observe_search_revision()?;
    let stable = before == revision;
    let cached = stable
        .then(|| membership(provider, request, revision))
        .flatten();
    let mut counts = FolderCounter::default();
    let mut candidate = None;
    let direct = if let Some(index) = cached {
        index
            .by_folder
            .iter()
            .map(|(&id, hits)| (id, hits.len() as u64))
            .collect()
    } else {
        let ranking = if stable
            && request.scope == SearchScope::All
            && request.order_by == SortOrder::Relevance
        {
            let query = compile_query(&provider.tokenizer, &request.query)?;
            let key = provider.cache_revision(&tx, revision)?;
            let pending = provider
                .pending_main
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take_if(|p| p.revision == revision && p.query == query);
            let cached = provider
                .ranking_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .peek(&key, &query);
            if let Some(cached) = cached {
                Some(cached)
            } else if let Some(p) = pending {
                let ids = Arc::new(p.scores.ranked_ids());
                check_cancel(cancel.as_deref())?;
                if provider.observe_search_revision()? == revision {
                    provider
                        .ranking_cache
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .insert(key, query, ids.clone());
                }
                Some(ids)
            } else {
                None
            }
        } else {
            None
        };
        let (common, values) = matching_sql(
            provider,
            &tx,
            request,
            false,
            ranking.as_deref().map(Vec::as_slice),
        )?;
        let (key, direction) = sort_key(request);
        let mut stmt = tx
            .prepare(&format!(
                "{common} SELECT r.id,r.folder_id FROM matching r
             ORDER BY r.tier,{key} {direction},r.id"
            ))
            .map_err(db_error)?;
        let mut rows = stmt.query(params_from_iter(&values)).map_err(db_error)?;
        let mut by_folder = stable.then(HashMap::<i64, Vec<_>>::new);
        let mut ids = Vec::new();
        let mut rank = 0usize;
        while let Some(row) = rows.next().map_err(db_error)? {
            if rank.is_multiple_of(1024) {
                check_cancel(cancel.as_deref())?;
            }
            let folder: Option<i64> = row.get(1).map_err(db_error)?;
            counts.push(folder);
            if rank == search_cache::MAX_RANKED_IDS {
                by_folder = None;
                ids = Vec::new();
            }
            if let Some(lists) = &mut by_folder {
                ids.push(row.get(0).map_err(db_error)?);
                if let Some(folder) = folder {
                    lists.entry(folder).or_default().push(rank);
                }
            }
            rank += 1;
        }
        candidate = stable.then(|| {
            Arc::new(FolderIndex {
                revision,
                request: request.clone(),
                total: rank as u64,
                ids,
                complete_membership: by_folder.is_some(),
                by_folder: by_folder.unwrap_or_default(),
            })
        });
        counts.into_counts()
    };
    let json =
        serde_json::to_string(&direct).map_err(|error| Error::Database(error.to_string()))?;
    let mut stmt = tx.prepare(
        "WITH direct(id,n) AS MATERIALIZED (SELECT json_extract(value,'$[0]'),json_extract(value,'$[1]') FROM json_each(?1)),
         totals(id,n) AS MATERIALIZED (SELECT fc.ancestor_id,SUM(d.n) FROM direct d CROSS JOIN folder_closure fc ON fc.descendant_id=d.id GROUP BY fc.ancestor_id)
         SELECT f.id,f.folder_path,f.folder_name,f.parent_id,t.n FROM totals t CROSS JOIN folders f ON f.id=t.id ORDER BY f.folder_path COLLATE NOCASE,f.id"
    ).map_err(db_error)?;
    let folders = stmt
        .query_map([json], |r| {
            Ok(Folder {
                id: r.get(0)?,
                path: r.get(1)?,
                name: r.get(2)?,
                parent_id: r.get(3)?,
                file_count: unsigned(r, 4)?,
            })
        })
        .map_err(db_error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(db_error)?;
    check_cancel(cancel.as_deref())?;
    if let Some(index) = candidate
        && provider.observe_search_revision()? == revision
    {
        *provider
            .scoped_folders
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(index);
    }
    Ok(folders)
}
