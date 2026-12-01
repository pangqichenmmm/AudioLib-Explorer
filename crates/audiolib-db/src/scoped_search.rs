// crates/audiolib-db/src/scoped_search.rs
//! Filtered directory search and facets share one parameterized membership recipe.
mod folder_index;
pub(super) use folder_index::{FolderIndex, PendingMain, completed_total};

use crate::*;
use rusqlite::types::Value;
use sha2::{Digest, Sha256};

/// Compose directory membership without expanding matching files in application memory.
pub(crate) fn predicate(
    conn: &Connection,
    tokenizer: &Jieba,
    query: &str,
    scope: SearchScope,
    values: &mut Vec<Value>,
) -> Result<String> {
    if !dir_search::ready(conn)? {
        return if scope == SearchScope::Path {
            Ok("0".into())
        } else {
            values.push(Value::Text(compile_query(tokenizer, query)?));
            Ok(format!(
                "af.id IN (SELECT rowid FROM audio_search WHERE audio_search MATCH ?{})",
                values.len()
            ))
        };
    }
    let mut conditions = Vec::new();
    let terms = search_text::query_terms(tokenizer, query);
    if terms.len() > audiolib_core::MAX_QUERY_TERMS {
        return Err(Error::Validation(format!(
            "Query may contain at most {} search terms",
            audiolib_core::MAX_QUERY_TERMS
        )));
    }
    for term in terms {
        let dirs = term_directories(tokenizer, &term, values)?;
        let directories = format!("af.folder_id IN ({dirs})");
        if scope == SearchScope::Path {
            conditions.push(directories);
        } else {
            values.push(Value::Text(compile_query(tokenizer, &term)?));
            conditions.push(format!(
                "({directories} OR af.id IN (SELECT rowid FROM audio_search WHERE audio_search MATCH ?{}))",
                values.len()
            ));
        }
    }
    if conditions.is_empty() {
        return Err(Error::Validation("Search requires a word or number".into()));
    }
    Ok(format!("({})", conditions.join(" AND ")))
}

/// Effective descendants of one directory term, including the half-library guard.
fn term_directories(tokenizer: &Jieba, term: &str, values: &mut Vec<Value>) -> Result<String> {
    values.push(Value::Text(search_text::compile_query_columns(
        tokenizer,
        &dir_search::t3_norm(term),
        "{path_tokens}",
        "{path_tokens_tokenized}",
    )?));
    let parameter = values.len();
    Ok(format!(
        "WITH matched(dir_id) AS MATERIALIZED (
            SELECT DISTINCT descendant_id FROM folder_closure
            WHERE ancestor_id IN (SELECT rowid FROM audio_dir_search WHERE audio_dir_search MATCH ?{parameter})
         )
         SELECT dir_id FROM matched WHERE
           (SELECT COALESCE(SUM(n),0) FROM audio_dir_runs WHERE dir_id IN matched)*2
           <= (SELECT COUNT(*) FROM audio_files)"
    ))
}

#[derive(Serialize, Deserialize)]
struct FilterCursor {
    request: String,
    revision: u64,
    id: i64,
}

#[derive(Serialize, Deserialize)]
struct NativeCursor {
    request: String,
    revision: u64,
    position: u64,
    inner: String,
}

/// Validate the opaque optimized-page cursor before exposing its inner rank key.
pub(crate) fn native_cursor(
    provider: &SqliteProvider,
    request: &SearchRequest,
    revision: u64,
) -> Result<Option<(String, u64)>> {
    let Some(raw) = request.cursor.as_deref() else {
        return Ok(None);
    };
    let bytes = raw
        .strip_prefix("v3.")
        .ok_or_else(|| Error::Validation("CURSOR_STALE: search cursor protocol changed".into()))
        .and_then(|raw| {
            dir_search::base64url_decode(raw)
                .map_err(|_| Error::Validation("Search cursor is invalid".into()))
        })?;
    let value: NativeCursor = serde_json::from_slice(&bytes)
        .map_err(|_| Error::Validation("Search cursor is invalid".into()))?;
    if value.request != fingerprint(provider, request)? || value.revision != revision {
        return Err(Error::Validation(
            "CURSOR_STALE: search or library changed".into(),
        ));
    }
    Ok(Some((value.inner, value.position)))
}

pub(crate) fn encode_native_cursor(
    provider: &SqliteProvider,
    request: &SearchRequest,
    revision: u64,
    position: u64,
    inner: String,
) -> Result<String> {
    let value = NativeCursor {
        request: fingerprint(provider, request)?,
        revision,
        position,
        inner,
    };
    let bytes = serde_json::to_vec(&value).map_err(|error| Error::Database(error.to_string()))?;
    Ok(format!("v3.{}", dir_search::base64url(&bytes)))
}

fn number_conditions(conditions: Vec<String>, parameters: usize) -> Result<Vec<String>> {
    let mut last = 0_usize;
    let mut output = Vec::with_capacity(conditions.len());
    for condition in conditions {
        let mut rest = condition.as_str();
        let mut numbered = String::with_capacity(condition.len());
        while let Some(position) = rest.find('?') {
            numbered.push_str(&rest[..position]);
            rest = &rest[position + 1..];
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            let index = if digits == 0 {
                last + 1
            } else {
                rest[..digits]
                    .parse::<usize>()
                    .map_err(|_| Error::Database("Invalid internal SQL parameter".into()))?
            };
            last = last.max(index);
            numbered.push('?');
            numbered.push_str(&index.to_string());
            rest = &rest[digits..];
        }
        numbered.push_str(rest);
        output.push(numbered);
    }
    if last != parameters {
        return Err(Error::Database(
            "Search filter parameter count disagrees with its SQL".into(),
        ));
    }
    Ok(output)
}

fn fingerprint(provider: &SqliteProvider, request: &SearchRequest) -> Result<String> {
    let mut identity = request.clone();
    identity.cursor = None;
    identity.offset = 0;
    identity.page = None;
    let mut hash = Sha256::new();
    hash.update(provider.cursor_session.as_bytes());
    hash.update(provider.path.to_string_lossy().as_bytes());
    hash.update(serde_json::to_vec(&identity).map_err(|e| Error::Validation(e.to_string()))?);
    Ok(format!("{:x}", hash.finalize()))
}

fn filter_cursor(
    request: &SearchRequest,
    revision: u64,
    identity: &str,
) -> Result<Option<FilterCursor>> {
    request
        .cursor
        .as_deref()
        .map(|raw| -> Result<FilterCursor> {
            let bytes = raw
                .strip_prefix("v2.")
                .ok_or_else(|| {
                    Error::Validation("CURSOR_STALE: search configuration changed".into())
                })
                .and_then(|v| {
                    dir_search::base64url_decode(v)
                        .map_err(|_| Error::Validation("Search cursor is invalid".into()))
                })?;
            let cursor: FilterCursor = serde_json::from_slice(&bytes)
                .map_err(|_| Error::Validation("Search cursor is invalid".into()))?;
            if cursor.request != identity || cursor.revision != revision {
                return Err(Error::Validation(
                    "CURSOR_STALE: search or library changed".into(),
                ));
            }
            Ok(cursor)
        })
        .transpose()
}

/// A complete cached BM25 order can use its ordinal for the same tier-zero order.
fn main_scores(
    values: &mut Vec<Value>,
    provider: &SqliteProvider,
    request: &SearchRequest,
    ranked: Option<&[i64]>,
) -> Result<String> {
    if let Some(ids) = ranked {
        let json =
            serde_json::to_string(ids).map_err(|error| Error::Database(error.to_string()))?;
        values.push(Value::Text(json));
        Ok(format!(
            "SELECT value AS id,key AS score FROM json_each(?{})",
            values.len()
        ))
    } else {
        values.push(Value::Text(compile_query(
            &provider.tokenizer,
            &request.query,
        )?));
        Ok(format!(
            "SELECT rowid AS id,bm25(audio_search) AS score FROM audio_search WHERE audio_search MATCH ?{}",
            values.len()
        ))
    }
}

/// Reuse the main tier directly. Every additional match must belong to at
/// least one term's directory set, even when different terms match different fields.
fn ranked_folder_matches(
    provider: &SqliteProvider,
    tx: &Connection,
    request: &SearchRequest,
    ranked: Option<&[i64]>,
) -> Result<(String, Vec<Value>)> {
    let mut filter = request.clone();
    filter.query.clear();
    let SearchSql {
        conditions,
        mut values,
        ..
    } = search_sql(
        tx,
        &provider.tokenizer,
        &filter,
        false,
        provider.derived_tags.load(Ordering::Acquire),
    )?;
    let conditions = number_conditions(conditions, values.len())?.join(" AND ");
    let main = main_scores(&mut values, provider, request, ranked)?;
    let terms = search_text::query_terms(&provider.tokenizer, &request.query);
    let mut ctes = vec![format!("full AS MATERIALIZED ({main})")];
    let mut candidates = Vec::new();
    let mut path = Vec::new();
    let mut matched = Vec::new();
    for (i, term) in terms.iter().enumerate() {
        let dirs = term_directories(&provider.tokenizer, term, &mut values)?;
        ctes.push(format!("d{i}(id) AS MATERIALIZED ({dirs})"));
        candidates.push(format!("SELECT id FROM d{i}"));
        if terms.len() > 1 {
            let directory = format!("af.folder_id IN d{i}");
            values.push(Value::Text(compile_query(&provider.tokenizer, term)?));
            matched.push(format!("({directory} OR af.id IN (SELECT rowid FROM audio_search WHERE audio_search MATCH ?{}))", values.len()));
            path.push(directory);
        }
    }
    let (tier, extra) = if path.is_empty() {
        ("2".to_owned(), String::new())
    } else {
        (
            format!("CASE WHEN {} THEN 2 ELSE 1 END", path.join(" AND ")),
            format!(" AND {}", matched.join(" AND ")),
        )
    };
    Ok((
        format!(
            "WITH {}, matching AS (
           SELECT af.id,af.folder_id,0 AS tier,full.score AS sort_value
           FROM full CROSS JOIN audio_files af ON af.id=full.id WHERE {conditions}
           UNION ALL
           SELECT af.id,af.folder_id,{tier},0.0 FROM audio_files af
           WHERE af.folder_id IN ({}) AND af.id NOT IN (SELECT id FROM full) AND {conditions}{extra}
         )",
            ctes.join(","),
            candidates.join(" UNION ")
        ),
        values,
    ))
}

fn matching_sql(
    provider: &SqliteProvider,
    tx: &Connection,
    request: &SearchRequest,
    include_folder: bool,
    ranked: Option<&[i64]>,
) -> Result<(String, Vec<Value>)> {
    if !include_folder
        && request.scope == SearchScope::All
        && request.order_by == SortOrder::Relevance
        && dir_search::ready(tx)?
    {
        return ranked_folder_matches(provider, tx, request, ranked);
    }
    let SearchSql {
        from,
        conditions,
        mut values,
    } = search_sql(
        tx,
        &provider.tokenizer,
        request,
        include_folder,
        provider.derived_tags.load(Ordering::Acquire),
    )?;
    let conditions = number_conditions(conditions, values.len())?;
    let relevance = request.order_by == SortOrder::Relevance;
    let (prefix, join, tier, value) = if relevance && request.scope == SearchScope::Path {
        (String::new(), String::new(), "2".into(), "0.0".into())
    } else if relevance {
        let main = main_scores(&mut values, provider, request, ranked)?;
        let path = predicate(
            tx,
            &provider.tokenizer,
            &request.query,
            SearchScope::Path,
            &mut values,
        )?;
        (
            format!("full AS MATERIALIZED ({main}),"),
            "LEFT JOIN full ON full.id=af.id".to_string(),
            format!("CASE WHEN full.id IS NOT NULL THEN 0 WHEN {path} THEN 2 ELSE 1 END"),
            "COALESCE(full.score,0.0)".to_string(),
        )
    } else {
        let order = match request.order_by {
            SortOrder::Filename => "af.filename",
            SortOrder::Duration => "af.duration",
            SortOrder::SampleRate => "af.sample_rate",
            SortOrder::Modified => "af.modified_at",
            SortOrder::Channels => "af.channels",
            SortOrder::Tags => {
                "COALESCE(audiolib_user_tags_key(af.user_tags),audiolib_source_tags_key(af.metadata_json))"
            }
            SortOrder::Relevance => unreachable!(),
        };
        (String::new(), String::new(), "0".into(), order.to_owned())
    };
    let common = format!(
        "WITH {prefix} matching AS MATERIALIZED (
          SELECT af.id,af.folder_id,{tier} AS tier,{value} AS sort_value FROM {from} {join} WHERE {}
        )",
        conditions.join(" AND ")
    );
    Ok((common, values))
}

fn sort_key(request: &SearchRequest) -> (&'static str, &'static str) {
    let text = matches!(request.order_by, SortOrder::Filename | SortOrder::Tags);
    let key = if text {
        "r.sort_value COLLATE NOCASE"
    } else {
        "r.sort_value"
    };
    let direction = if request.descending && request.order_by != SortOrder::Relevance {
        "DESC"
    } else {
        "ASC"
    };
    (key, direction)
}

struct IndexedRows<'a> {
    ids: &'a [i64],
    count: usize,
    has_more: bool,
}

/// An indexed global slice keeps rows in canonical order, including matches
/// without a folder. The next v2 cursor also works if the index is evicted.
fn indexed_page(
    provider: &SqliteProvider,
    tx: &Connection,
    request: &SearchRequest,
    revision: u64,
    rows: IndexedRows<'_>,
    start: Instant,
) -> Result<SearchPage> {
    let results = hydrate_ranked_ids(tx, rows.ids)?;
    Ok(SearchPage {
        next_cursor: encode_committed_first_page_cursor(
            provider,
            request,
            revision,
            rows.ids.last().copied(),
            rows.has_more,
        )?,
        total_count_exact: true,
        total_count: rows.count as u64,
        returned_count: results.len(),
        results,
        query: request.query.clone(),
        execution_time_ms: start.elapsed().as_secs_f64() * 1000.0,
        cache_hit: true,
    })
}

/// Cross from a native main/mixed/path cursor into the completed index without
/// re-scoring FTS. A native cursor reports only its observed suffix on this call.
pub(super) fn indexed_native_continuation(
    provider: &SqliteProvider,
    tx: &Connection,
    request: &SearchRequest,
    revision: u64,
    cursor: &(String, u64),
    start: Instant,
) -> Result<Option<SearchPage>> {
    let Some(index) = folder_index::membership(provider, request, revision) else {
        return Ok(None);
    };
    let id = dir_search::continuation_id(&cursor.0)?;
    let Ok(offset) = usize::try_from(cursor.1) else {
        return Ok(None);
    };
    if offset == 0 || index.ids.get(offset - 1) != Some(&id) {
        return Ok(None);
    }
    let end = offset.saturating_add(request.limit).min(index.ids.len());
    let more = end < index.ids.len();
    let mut page = indexed_page(
        provider,
        tx,
        request,
        revision,
        IndexedRows {
            ids: &index.ids[offset..end],
            count: end - offset + usize::from(more),
            has_more: more,
        },
        start,
    )?;
    page.total_count_exact = !more;
    Ok(Some(page))
}

pub(crate) fn page(
    provider: &SqliteProvider,
    request: &SearchRequest,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<SearchPage> {
    let start = Instant::now();
    let before = provider.observe_search_revision()?;
    let mut conn = provider.search_reader(cancel.clone())?;
    let tx = conn.transaction().map_err(db_error)?;
    tx.query_row("SELECT COUNT(*) FROM library_meta", [], |r| {
        r.get::<_, i64>(0)
    })
    .map_err(db_error)?;
    let revision = provider.observe_search_revision()?;
    if before != revision {
        return Err(Error::Validation(
            "CURSOR_STALE: library changed while opening search".into(),
        ));
    }
    if let Some(index) = folder_index::membership(provider, request, revision) {
        let identity = fingerprint(provider, request)?;
        let cursor = filter_cursor(request, revision, &identity)?.map(|c| c.id);
        if let Some(folder_id) = request.folder_id {
            let (ids, total, more) =
                index.page_ids(&tx, folder_id, request, cursor, cancel.as_deref())?;
            return indexed_page(
                provider,
                &tx,
                request,
                revision,
                IndexedRows {
                    ids: &ids,
                    count: total,
                    has_more: more,
                },
                start,
            );
        }
        let total = index.ids.len();
        let mut offset = request.offset.min(total);
        if let Some(id) = cursor
            && (offset == 0 || index.ids[offset - 1] != id)
        {
            offset = index
                .ids
                .iter()
                .position(|&item| item == id)
                .map_or(total, |pos| pos + 1);
        }
        let end = offset.saturating_add(request.limit).min(total);
        return indexed_page(
            provider,
            &tx,
            request,
            revision,
            IndexedRows {
                ids: &index.ids[offset..end],
                count: total,
                has_more: end < total,
            },
            start,
        );
    }
    page_in_snapshot(provider, &tx, request, revision, start)
}

/// Execute the complete scoped page in the caller's pinned snapshot. This does
/// not open another reader or admit uncommitted directory/ranking cache state.
pub(crate) fn page_in_snapshot(
    provider: &SqliteProvider,
    tx: &Connection,
    request: &SearchRequest,
    revision: u64,
    start: Instant,
) -> Result<SearchPage> {
    if tx.is_autocommit() {
        return Err(Error::Database(
            "Scoped search snapshot requires an active transaction".into(),
        ));
    }
    let identity = fingerprint(provider, request)?;
    let cursor = filter_cursor(request, revision, &identity)?;
    let (common, mut values) = matching_sql(provider, tx, request, true, None)?;
    let relevance = request.order_by == SortOrder::Relevance;
    let (key, direction) = sort_key(request);
    let continuation = if let Some(cursor) = cursor {
        values.push(Value::Integer(cursor.id));
        let p = values.len();
        if relevance {
            format!(
                "WHERE (r.tier,r.sort_value,r.id) > (SELECT tier,sort_value,id FROM matching WHERE id=?{p})"
            )
        } else {
            let op = if request.descending { "<" } else { ">" };
            let nulls = if request.descending {
                format!(
                    "r.sort_value IS NULL AND (SELECT sort_value FROM matching WHERE id=?{p}) IS NOT NULL"
                )
            } else {
                format!(
                    "r.sort_value IS NOT NULL AND (SELECT sort_value FROM matching WHERE id=?{p}) IS NULL"
                )
            };
            format!(
                "WHERE (({nulls}) OR {key} {op} (SELECT sort_value FROM matching WHERE id=?{p}) OR ({key} IS (SELECT sort_value FROM matching WHERE id=?{p}) AND r.id>?{p}))"
            )
        }
    } else {
        String::new()
    };
    values.push(Value::Integer(request.limit.saturating_add(1) as i64));
    let limit = values.len();
    values.push(Value::Integer(if request.cursor.is_some() {
        0
    } else {
        i64::try_from(request.offset)
            .map_err(|_| Error::Validation("Offset is too large".into()))?
    }));
    let offset = values.len();
    let projection = audio_projection(tx)?;
    let page_key = if matches!(request.order_by, SortOrder::Filename | SortOrder::Tags) {
        "h.page_sort_value COLLATE NOCASE"
    } else {
        "h.page_sort_value"
    };
    // Count and page share exactly one complete membership in this snapshot.
    // Hydrate only the bounded page, before the count singleton's outer join:
    // an empty/deep page must not run Metadata functions on a synthetic NULL row.
    let mut statement = tx
        .prepare(&format!(
            "{common},
         paged AS MATERIALIZED (
           SELECT r.id,r.tier,r.sort_value FROM matching r {continuation}
           ORDER BY r.tier ASC,{key} {direction},r.id ASC LIMIT ?{limit} OFFSET ?{offset}
         ),
         hydrated AS MATERIALIZED (
           SELECT {projection},r.tier AS page_tier,r.sort_value AS page_sort_value,r.id AS page_id
           FROM paged r JOIN audio_files af ON af.id=r.id
         ),
         exact_count AS MATERIALIZED (SELECT COUNT(*) AS n FROM matching)
         SELECT h.*,c.n FROM exact_count c LEFT JOIN hydrated h ON 1
         ORDER BY h.page_tier ASC,{page_key} {direction},h.page_id ASC"
        ))
        .map_err(db_error)?;
    let count_column = statement.column_count() - 1;
    let mut rows = statement
        .query(params_from_iter(&values))
        .map_err(db_error)?;
    let mut total = 0;
    let mut results = Vec::new();
    while let Some(row) = rows.next().map_err(db_error)? {
        total = unsigned(row, count_column).map_err(db_error)?;
        if row.get::<_, Option<i64>>(0).map_err(db_error)?.is_some() {
            results.push(audio_from_row(row).map_err(db_error)?);
        }
    }
    let more = results.len() > request.limit;
    results.truncate(request.limit);
    let next_cursor = if more {
        results
            .last()
            .map(|row| {
                serde_json::to_vec(&FilterCursor {
                    request: identity,
                    revision,
                    id: row.id,
                })
                .map(|bytes| format!("v2.{}", dir_search::base64url(&bytes)))
                .map_err(|e| Error::Database(e.to_string()))
            })
            .transpose()?
    } else {
        None
    };
    Ok(SearchPage {
        total_count_exact: true,
        returned_count: results.len(),
        results,
        total_count: total,
        query: request.query.clone(),
        execution_time_ms: start.elapsed().as_secs_f64() * 1000.0,
        cache_hit: false,
        next_cursor,
    })
}

/// Encode a committed first-page continuation without trusting a provisional
/// writer cursor or a native cursor's opaque representation. Both scoped plans
/// order by tier, then exact main BM25 (or zero for other tiers), then audio ID.
pub(crate) fn encode_committed_first_page_cursor(
    provider: &SqliteProvider,
    request: &SearchRequest,
    revision: u64,
    last_id: Option<i64>,
    has_more: bool,
) -> Result<Option<String>> {
    if !has_more
        || request.query.trim().is_empty()
        || !matches!(request.scope, SearchScope::All | SearchScope::Path)
    {
        return Ok(None);
    }
    let id = last_id.ok_or_else(|| {
        Error::Database("Scoped first page has a continuation without a last audio ID".into())
    })?;
    let cursor = FilterCursor {
        request: fingerprint(provider, request)?,
        revision,
        id,
    };
    serde_json::to_vec(&cursor)
        .map(|bytes| Some(format!("v2.{}", dir_search::base64url(&bytes))))
        .map_err(|error| Error::Database(error.to_string()))
}

pub(crate) fn folders(
    provider: &SqliteProvider,
    request: &SearchRequest,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<Vec<Folder>> {
    folder_index::folders(provider, request, cancel)
}
