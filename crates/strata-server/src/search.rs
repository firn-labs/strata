//! The search facade (SEARCH-01 … SEARCH-05).
//!
//! One query core powers every search mode, and every mode is exposed on
//! the same `/search` surface (SEARCH-05) so finding a document never
//! depends on knowing which corner of the system to ask:
//!
//! - full text over document text, titles, types, keywords, and metadata
//!   (SEARCH-01), from an index the database keeps up to date
//!   (`document_search`),
//! - boolean `field:value` filter strings (SEARCH-02, grammar in
//!   `strata_common::FilterExpr`),
//! - folder-tree and time-based navigation (SEARCH-03) via `/search/folders`
//!   and `/search/timeline`,
//! - stable `strata:doc:<uuid>` references, resolvable at `/refs/{reference}`
//!   (SEARCH-04); every hit carries its reference.
//!
//! Everything here is read-only and permission-filtered: a document the
//! caller may not view is invisible to every mode, exactly as in
//! `GET /documents`.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::types::Json as Jsonb;
use sqlx::{PgConnection, Postgres, QueryBuilder, Row};
use strata_common::{
    AccessList, Actor, Comparison, Confidentiality, DocumentAction, DocumentId, DocumentRef,
    DocumentStatus, FilterExpr, is_decimal, parse_date,
};
use strata_db::parse_enum;
use uuid::Uuid;

use crate::access::{Access, Governed};
use crate::documents::{self, DocumentRecord, normalize_folder, select_documents};
use crate::error::ApiError;
use crate::extraction::TEXT_OUTCOME;
use crate::identity::Principal;
use crate::{AppState, audit};

const DEFAULT_LIMIT: usize = 50;
const MAX_LIMIT: usize = 200;

/// More than anybody types, and few enough to stay fast.
const MAX_WORDS: usize = 20;

/// How many matches are put in order by how well they match. Counting words
/// in more would take longer than people like to wait, and says little: what
/// is everywhere distinguishes nothing. The rest follows newest first.
const MAX_RANKED: usize = 1000;

/// One search result. Carries the document's stable reference (SEARCH-04)
/// and enough descriptive fields to render a result list without a second
/// round-trip; the full record stays behind `GET /documents/{id}`.
#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub reference: DocumentRef,
    pub id: DocumentId,
    pub title: String,
    pub folder: Option<String>,
    pub doc_type: Option<String>,
    pub team: Option<String>,
    pub status: DocumentStatus,
    pub classification: Confidentiality,
    pub keywords: Vec<String>,
    pub metadata: BTreeMap<String, String>,
    /// Media type of the content, if there is any.
    pub content_type: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// Extract of the document's text around a match; only set for text
    /// queries that matched the text.
    pub snippet: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SearchResponse {
    /// All matches, not only those returned.
    pub total: usize,
    pub hits: Vec<SearchHit>,
}

/// Parameters of `GET /search` — all modes combine freely in one request
/// (SEARCH-05): full text, boolean filter, folder subtree, and time range.
#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    /// Words (SEARCH-01), each of which must occur in the document's text,
    /// title, type, keywords, or metadata: as entered, also inside longer
    /// words, or in another form. `"in quotes"` only as entered.
    pub text: Option<String>,
    /// Boolean filter string (SEARCH-02), e.g.
    /// `type:invoice AND (team:finance OR keyword:urgent)`.
    pub filter: Option<String>,
    /// Restrict to documents filed in this folder or below (SEARCH-03).
    pub folder: Option<String>,
    /// Only documents registered at or after this instant (SEARCH-03).
    pub created_after: Option<Timestamp>,
    /// Only documents registered at or before this instant (SEARCH-03).
    pub created_before: Option<Timestamp>,
    /// How many hits to return, 50 unless given and at most 200; `total`
    /// reports all matches.
    pub limit: Option<usize>,
    /// How many hits to skip, for the pages after the first.
    pub offset: Option<usize>,
}

/// The compiled form of a query, shared by every mode.
#[derive(Default)]
struct Criteria {
    text: Vec<Word>,
    filter: Option<FilterExpr>,
    folder: Option<String>,
    created_after: Option<Timestamp>,
    created_before: Option<Timestamp>,
}

/// One thing the text has to contain.
#[derive(Debug, PartialEq)]
struct Word {
    text: String,
    /// Quoted: exactly these characters, no other forms of the word.
    exact: bool,
    /// Says little about a document ("the", "zu"), see [`mark_fillers`].
    filler: bool,
}

impl Word {
    /// The index knows groups of three characters. Looking for less means
    /// reading everything.
    fn is_short(&self) -> bool {
        self.text.chars().count() < 3
    }

    /// Whether the index finds this word quickly, also inside of others.
    fn is_weighty(&self) -> bool {
        self.exact || !(self.filler || self.is_short())
    }

    /// As a pattern for `LIKE`.
    fn pattern(&self) -> String {
        let mut pattern = String::from("%");
        for c in self.text.chars() {
            if matches!(c, '%' | '_' | '\\') {
                pattern.push('\\');
            }
            pattern.push(c);
        }
        pattern.push('%');
        pattern
    }

    /// As a `tsquery` for words that begin like this one.
    fn prefix(&self) -> String {
        let quoted = self.text.replace('\\', r"\\").replace('\'', "''");
        format!("'{quoted}':*")
    }
}

/// Split into words; `"several words"` in quotes stay together.
fn words(text: &str) -> Vec<Word> {
    text.split('"')
        .enumerate()
        .flat_map(|(i, part)| {
            let exact = i % 2 == 1;
            let words: Vec<String> = if exact {
                let phrase = part.split_whitespace().collect::<Vec<_>>().join(" ");
                [phrase].into_iter().filter(|p| !p.is_empty()).collect()
            } else {
                part.split_whitespace().map(str::to_owned).collect()
            };
            words.into_iter().map(move |text| Word {
                text,
                exact,
                filler: false,
            })
        })
        .collect()
}

impl Criteria {
    fn compile(
        text: Option<&str>,
        filter: Option<&str>,
        folder: Option<&str>,
        created_after: Option<Timestamp>,
        created_before: Option<Timestamp>,
    ) -> Result<Self, ApiError> {
        let text = text.map(words).unwrap_or_default();
        if text.len() > MAX_WORDS {
            return Err(ApiError::Invalid(format!(
                "a search takes at most {MAX_WORDS} words"
            )));
        }
        Ok(Self {
            text,
            filter: filter
                .map(FilterExpr::parse)
                .transpose()
                .map_err(|e| ApiError::InvalidFilter(e.0))?,
            folder: folder.map(normalize_folder).transpose()?,
            created_after,
            created_before,
        })
    }

    /// `SELECT` for [`Found`]. Who may see what is not part of it.
    fn query(&self) -> Result<QueryBuilder<Postgres>, ApiError> {
        let mut query = QueryBuilder::new(
            "SELECT d.id, d.owner, d.folder, d.access, d.status, d.created_at, 0::float8",
        );
        for word in &self.text {
            query.push(" + CASE WHEN search_form(d.title) LIKE search_form(");
            query.push_bind(word.pattern());
            query.push(") THEN 1 ELSE 0 END");
        }
        query.push(" AS score FROM documents d");
        if !self.text.is_empty() {
            query.push(" JOIN document_search s ON s.document = d.id");
        }
        query.push(" WHERE TRUE");

        let has_weighty = self.text.iter().any(Word::is_weighty);
        for word in &self.text {
            if word.is_weighty() {
                query.push(" AND (s.content LIKE search_form(");
                query.push_bind(word.pattern()).push(")");
                if !word.exact {
                    query.push(" OR s.words @@ ");
                    push_forms(&mut query, word);
                }
                query.push(")");
            } else if !has_weighty {
                // Better than nothing: words that begin like this.
                query.push(" AND s.words @@ search_form(");
                query.push_bind(word.prefix()).push(")::tsquery");
            } else if !word.filler {
                query.push(" AND s.words @@ ");
                push_forms(&mut query, word);
            }
        }
        if let Some(folder) = &self.folder {
            query.push(" AND (d.folder = ").push_bind(folder.clone());
            query
                .push(" OR starts_with(d.folder, ")
                .push_bind(format!("{folder}/"))
                .push("))");
        }
        if let Some(after) = self.created_after {
            query
                .push(" AND d.created_at >= ")
                .push_bind(after.to_sqlx());
        }
        if let Some(before) = self.created_before {
            query
                .push(" AND d.created_at <= ")
                .push_bind(before.to_sqlx());
        }
        if let Some(filter) = &self.filter {
            query.push(" AND ");
            push_filter(&mut query, filter)?;
        }
        query.push(" ORDER BY score DESC, d.created_at DESC, d.id");
        Ok(query)
    }
}

/// Find out which words are too common to look for next to others, in
/// either language. Quoted words always count.
async fn mark_fillers(conn: &mut PgConnection, words: &mut [Word]) -> Result<(), ApiError> {
    if words.is_empty() {
        return Ok(());
    }
    let texts: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
    let fillers: Vec<bool> = sqlx::query_scalar(
        "SELECT numnode(plainto_tsquery('german', search_form(word))) = 0
             OR numnode(plainto_tsquery('english', search_form(word))) = 0
         FROM unnest($1::text[]) WITH ORDINALITY AS w (word, nr) ORDER BY nr",
    )
    .bind(texts)
    .fetch_all(conn)
    .await?;
    for (word, filler) in words.iter_mut().zip(fillers) {
        word.filler = filler && word.text.chars().all(char::is_alphanumeric);
    }
    Ok(())
}

/// Put `found` in order of how well it matches: words in the title count
/// most, then those in type, keywords, and metadata, then those in the text.
async fn rank(
    conn: &mut PgConnection,
    found: &mut [Found],
    words: &[Word],
) -> Result<(), ApiError> {
    if words.is_empty() {
        return Ok(());
    }
    let count = found.len().min(MAX_RANKED);
    let head = &mut found[..count];
    let ids: Vec<Uuid> = head.iter().map(|found| found.id.0).collect();
    // Weights of D, C, B, A: text, unused, labels, title.
    let mut query = QueryBuilder::new("SELECT document, ts_rank('{0.1, 0.2, 0.5, 1.0}', words, ");
    for (i, word) in words.iter().enumerate() {
        query.push(if i > 0 { " || " } else { "" });
        push_forms(&mut query, word);
    }
    query.push(", 1) FROM document_search WHERE document = ANY(");
    query.push_bind(&ids).push(")");
    let ranks: Vec<(Uuid, f32)> = query.build_query_as().fetch_all(conn).await?;
    let ranks: HashMap<Uuid, f32> = ranks.into_iter().collect();
    for found in head.iter_mut() {
        found.score += ranks.get(&found.id.0).copied().map_or(0.0, f64::from);
    }
    // Stable: equally good matches stay newest first.
    head.sort_by(|a, b| b.score.total_cmp(&a.score));
    Ok(())
}

/// `word` in any of its forms, as a `tsquery`.
fn push_forms(query: &mut QueryBuilder<Postgres>, word: &Word) {
    query
        .push("(plainto_tsquery('german', search_form(")
        .push_bind(word.text.clone())
        .push(")) || plainto_tsquery('english', search_form(")
        .push_bind(word.text.clone())
        .push(")))");
}

/// A filter as an SQL condition that is never NULL, so that `NOT` includes
/// documents without the field.
fn push_filter(query: &mut QueryBuilder<Postgres>, filter: &FilterExpr) -> Result<(), ApiError> {
    match filter {
        FilterExpr::And(parts) => push_joined(query, parts, "TRUE", " AND "),
        FilterExpr::Or(parts) => push_joined(query, parts, "FALSE", " OR "),
        FilterExpr::Not(inner) => {
            query.push("NOT ");
            push_filter(query, inner)
        }
        FilterExpr::Term { field, value } => push_term(query, field, value),
        FilterExpr::Compare { field, by, value } => push_comparison(query, field, *by, value),
    }
}

fn push_joined(
    query: &mut QueryBuilder<Postgres>,
    parts: &[FilterExpr],
    empty: &str,
    operator: &str,
) -> Result<(), ApiError> {
    query.push("(").push(empty);
    for part in parts {
        query.push(operator);
        push_filter(query, part)?;
    }
    query.push(")");
    Ok(())
}

fn push_term(query: &mut QueryBuilder<Postgres>, field: &str, value: &str) -> Result<(), ApiError> {
    let column = match field {
        "title" => "d.title",
        "type" | "doc_type" => "d.doc_type",
        "team" => "d.team",
        "owner" => "d.owner",
        "status" => "d.status",
        "classification" => "d.classification",
        "folder" => "d.folder",
        "text" => TEXT_OUTCOME,
        "keyword" | "keywords" => {
            query
                .push("EXISTS (SELECT 1 FROM unnest(d.keywords) k WHERE lower(k) = lower(")
                .push_bind(value.to_owned())
                .push("))");
            return Ok(());
        }
        "created" | "updated" => return push_day(query, field, "=", value),
        _ => {
            let key = metadata_key(field)?;
            query
                .push("COALESCE(lower(d.metadata ->> ")
                .push_bind(key.to_owned())
                .push(") = lower(")
                .push_bind(value.to_owned())
                .push("), FALSE)");
            return Ok(());
        }
    };
    query
        .push("COALESCE(lower(")
        .push(column)
        .push(") = lower(")
        .push_bind(value.to_owned())
        .push("), FALSE)");
    Ok(())
}

fn push_comparison(
    query: &mut QueryBuilder<Postgres>,
    field: &str,
    by: Comparison,
    value: &str,
) -> Result<(), ApiError> {
    if matches!(field, "created" | "updated") {
        return push_day(query, field, by.sign(), value);
    }
    let key = metadata_key(field)?;
    // Only numbers compare with numbers and dates with dates. `CASE` keeps
    // the database from converting anything else.
    let (shape, cast) = if is_decimal(value) {
        (r"^-?[0-9]+(\.[0-9]+)?$", "::numeric")
    } else if parse_date(value).is_some() {
        // Canonical dates sort like text; this also survives a 31 February.
        (r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$", " COLLATE \"C\"")
    } else {
        return Err(ApiError::InvalidFilter(format!(
            "'{value}' can not be compared; use a number like 12.5 or a date like 2026-12-30"
        )));
    };
    query
        .push("COALESCE(CASE WHEN d.metadata ->> ")
        .push_bind(key.to_owned())
        .push(format!(" ~ '{shape}' THEN (d.metadata ->> "))
        .push_bind(key.to_owned())
        .push(format!("){cast} {} ", by.sign()))
        .push_bind(value.to_owned())
        .push(if cast == "::numeric" {
            "::text::numeric"
        } else {
            ""
        })
        .push(" END, FALSE)");
    Ok(())
}

/// Compare the day a document was registered or last changed, in UTC.
fn push_day(
    query: &mut QueryBuilder<Postgres>,
    field: &str,
    sign: &str,
    value: &str,
) -> Result<(), ApiError> {
    let day = parse_date(value).ok_or_else(|| {
        ApiError::InvalidFilter(format!("'{value}' is not a date like 2026-12-30"))
    })?;
    query
        .push(format!("((d.{field}_at AT TIME ZONE 'UTC')::date {sign} "))
        .push_bind(day.to_string())
        .push("::text::date)");
    Ok(())
}

fn metadata_key(field: &str) -> Result<&str, ApiError> {
    field.strip_prefix("meta.").ok_or_else(|| {
        ApiError::InvalidFilter(format!(
            "unknown field '{field}'; expected one of title, type, team, owner, status, \
             classification, keyword, folder, text, created, updated, or meta.<key>"
        ))
    })
}

/// What decides about access and order, without the rest of the document.
struct Found {
    id: DocumentId,
    owner: String,
    folder: Option<String>,
    access: Option<AccessList>,
    status: DocumentStatus,
    created_at: Timestamp,
    /// How many of the words are in the title; [`rank`] adds to it.
    score: f64,
}

fn found(row: PgRow) -> Result<Found, sqlx::Error> {
    Ok(Found {
        id: DocumentId(row.try_get("id")?),
        owner: row.try_get("owner")?,
        folder: row.try_get("folder")?,
        access: row
            .try_get::<Option<Jsonb<_>>, _>("access")?
            .map(|Jsonb(list)| list),
        status: parse_enum(row.try_get("status")?)?,
        created_at: row
            .try_get::<jiff_sqlx::Timestamp, _>("created_at")?
            .to_jiff(),
        score: row.try_get("score")?,
    })
}

/// Everything that matches `criteria` and that the caller may view, those
/// with the words in the title first, else newest first. The single query core behind every mode.
async fn run_query(
    conn: &mut PgConnection,
    actor: &Actor,
    criteria: &mut Criteria,
) -> Result<Vec<Found>, ApiError> {
    mark_fillers(&mut *conn, &mut criteria.text).await?;
    let access = Access::everywhere(&mut *conn, actor).await?;
    let mut matches = criteria
        .query()?
        .build()
        .try_map(found)
        .fetch_all(conn)
        .await?;
    matches.retain(|found| {
        let governed = Governed {
            owner: &found.owner,
            folder: found.folder.as_deref(),
            access: found.access.as_ref(),
            status: found.status,
        };
        access.allows(governed, DocumentAction::View)
    });
    Ok(matches)
}

/// The full entries for `found`, in the same order.
async fn to_hits(
    conn: &mut PgConnection,
    found: &[Found],
    words: &[Word],
) -> Result<Vec<SearchHit>, ApiError> {
    let ids: Vec<Uuid> = found.iter().map(|found| found.id.0).collect();
    let mut records: HashMap<DocumentId, DocumentRecord> =
        sqlx::query(select_documents!("WHERE d.id = ANY($1)"))
            .bind(&ids)
            .try_map(documents::from_row)
            .fetch_all(&mut *conn)
            .await?
            .into_iter()
            .map(|record| (record.id, record))
            .collect();
    let mut snippets = snippets(conn, &ids, words).await?;
    Ok(found
        .iter()
        // One may have been deleted just now.
        .filter_map(|found| records.remove(&found.id))
        .map(|record| to_hit(snippets.remove(&record.id.0), record))
        .collect())
}

fn to_hit(snippet: Option<String>, record: DocumentRecord) -> SearchHit {
    SearchHit {
        reference: DocumentRef::new(record.id),
        id: record.id,
        title: record.title,
        folder: record.folder,
        doc_type: record.doc_type,
        team: record.team,
        status: record.status,
        classification: record.classification,
        keywords: record.keywords,
        metadata: record.metadata,
        content_type: record.content.map(|content| content.content_type),
        created_at: record.created_at,
        updated_at: record.updated_at,
        snippet,
    }
}

/// Where the texts of these documents mention one of `words`.
///
/// The database finds the place and returns only that part. It looks for the
/// characters as entered; where the text only has another form of the word,
/// it uses the slower `ts_headline`.
async fn snippets(
    conn: &mut PgConnection,
    ids: &[Uuid],
    words: &[Word],
) -> Result<HashMap<Uuid, String>, ApiError> {
    if words.is_empty() {
        return Ok(HashMap::new());
    }
    let wanted: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
    let rows: Vec<(Uuid, i32, String, bool)> = sqlx::query_as(
        "SELECT t.document, at.place, substr(t.text, greatest(at.place - 80, 1), 240),
                length(t.text) > greatest(at.place - 80, 1) + 239
         FROM document_texts t, LATERAL (
             SELECT strpos(lower(t.text), lower(normalize(word, NFC))) AS place
             FROM unnest($2::text[]) WITH ORDINALITY AS w (word, nr)
             WHERE strpos(lower(t.text), lower(normalize(word, NFC))) > 0
             ORDER BY nr LIMIT 1
         ) at
         WHERE t.document = ANY($1)",
    )
    .bind(ids)
    .bind(&wanted)
    .fetch_all(&mut *conn)
    .await?;
    let mut snippets: HashMap<Uuid, String> = rows
        .into_iter()
        .map(|(id, place, part, more)| (id, excerpt(&part, place > 81, more)))
        .collect();

    let missing: Vec<Uuid> = ids
        .iter()
        .filter(|id| !snippets.contains_key(id))
        .copied()
        .collect();
    let forms = wanted.join(" OR ");
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT t.document, ts_headline(q.config, left(t.text, 150000), q.query,
                    'StartSel=\"\", StopSel=\"\", MaxWords=30, MinWords=15')
         FROM document_texts t JOIN document_search s USING (document), LATERAL (
             SELECT config, websearch_to_tsquery(config, search_form($2)) AS query
             FROM unnest('{german, english}'::regconfig[]) AS config
             WHERE to_tsvector(config, left(t.text, 150000))
                       @@ websearch_to_tsquery(config, search_form($2))
             LIMIT 1
         ) q
         WHERE t.document = ANY($1)",
    )
    .bind(&missing)
    .bind(&forms)
    .fetch_all(conn)
    .await?;
    snippets.extend(
        rows.into_iter()
            .map(|(id, part)| (id, excerpt(&part, true, true))),
    );
    Ok(snippets)
}

/// Whole words only, on one line, with `…` where something is left out.
fn excerpt(part: &str, before: bool, after: bool) -> String {
    let mut words: Vec<&str> = part.split_whitespace().collect();
    if before && words.len() > 2 && !part.starts_with(char::is_whitespace) {
        words.remove(0);
    }
    if after && words.len() > 2 && !part.ends_with(char::is_whitespace) {
        words.pop();
    }
    let mark = |cut: bool| if cut { "…" } else { "" };
    format!("{}{}{}", mark(before), words.join(" "), mark(after))
}

/// `GET /search` — the unified search endpoint (SEARCH-01/02/05).
pub async fn search(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Query(query): Query<SearchQuery>,
) -> Result<Json<SearchResponse>, ApiError> {
    let mut criteria = Criteria::compile(
        query.text.as_deref(),
        query.filter.as_deref(),
        query.folder.as_deref(),
        query.created_after,
        query.created_before,
    )?;
    let mut conn = state.pool.acquire().await?;
    let mut matches = run_query(&mut conn, &actor, &mut criteria).await?;
    rank(&mut conn, &mut matches, &criteria.text).await?;

    let total = matches.len();
    let from = query.offset.unwrap_or(0).min(total);
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT);
    let page = &matches[from..(from + limit).min(total)];
    let hits = to_hits(&mut conn, page, &criteria.text).await?;

    Ok(Json(SearchResponse { total, hits }))
}

#[derive(Debug, Deserialize)]
pub struct FoldersQuery {
    /// Folder to list; omit for the root of the filing structure.
    pub under: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Subfolder {
    pub path: String,
    pub name: String,
    /// Viewable documents filed in this folder or anywhere below it.
    pub documents: usize,
}

#[derive(Debug, Serialize)]
pub struct FolderListing {
    pub folder: String,
    pub subfolders: Vec<Subfolder>,
    /// Documents filed directly in `folder` (not in subfolders).
    pub documents: Vec<SearchHit>,
}

/// `GET /search/folders[?under=/a/b]` — one level of the folder tree
/// (SEARCH-03): immediate subfolders with subtree counts, plus the documents
/// filed right here. Counts only include what the caller may view, so the
/// tree leaks nothing the result list would not show.
pub async fn folders(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Query(query): Query<FoldersQuery>,
) -> Result<Json<FolderListing>, ApiError> {
    let under = query
        .under
        .as_deref()
        .map(normalize_folder)
        .transpose()?
        .unwrap_or_else(|| "/".to_string());

    let mut conn = state.pool.acquire().await?;
    let visible = run_query(&mut conn, &actor, &mut Criteria::default()).await?;

    // Path prefix child folders extend: "" at the root (paths start with
    // '/'), the folder itself everywhere else.
    let prefix = if under == "/" { "" } else { under.as_str() };

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut direct = Vec::new();
    for found in visible {
        let Some(folder) = &found.folder else {
            continue;
        };
        if *folder == under {
            direct.push(found);
        } else if let Some(rest) = folder.strip_prefix(prefix)
            && let Some(child) = rest.strip_prefix('/').and_then(|r| r.split('/').next())
        {
            *counts.entry(child.to_string()).or_default() += 1;
        }
    }

    let subfolders = counts
        .into_iter()
        .map(|(name, documents)| Subfolder {
            path: format!("{prefix}/{name}"),
            name,
            documents,
        })
        .collect();

    Ok(Json(FolderListing {
        folder: under,
        subfolders,
        documents: to_hits(&mut conn, &direct, &[]).await?,
    }))
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Granularity {
    Year,
    #[default]
    Month,
    Day,
}

impl Granularity {
    fn bucket(self, at: Timestamp) -> String {
        let zoned = at.to_zoned_datetime(TimeZone::UTC);
        let format = match self {
            Granularity::Year => "%Y",
            Granularity::Month => "%Y-%m",
            Granularity::Day => "%Y-%m-%d",
        };
        zoned.strftime(format).to_string()
    }
}

/// Parameters of `GET /search/timeline` — the same criteria as `/search`
/// plus a bucket size, so a calendar view can histogram any result set.
#[derive(Debug, Deserialize)]
pub struct TimelineQuery {
    pub text: Option<String>,
    pub filter: Option<String>,
    pub folder: Option<String>,
    pub created_after: Option<Timestamp>,
    pub created_before: Option<Timestamp>,
    #[serde(default)]
    pub granularity: Granularity,
}

#[derive(Debug, Serialize)]
pub struct TimelineBucket {
    /// `2026`, `2026-07`, or `2026-07-10`, depending on granularity (UTC).
    pub period: String,
    pub count: usize,
}

/// `GET /search/timeline` — viewable matches bucketed by registration time
/// (SEARCH-03), oldest bucket first; empty buckets are omitted.
pub async fn timeline(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Query(query): Query<TimelineQuery>,
) -> Result<Json<Vec<TimelineBucket>>, ApiError> {
    let mut criteria = Criteria::compile(
        query.text.as_deref(),
        query.filter.as_deref(),
        query.folder.as_deref(),
        query.created_after,
        query.created_before,
    )?;
    let mut conn = state.pool.acquire().await?;
    let matches = run_query(&mut conn, &actor, &mut criteria).await?;

    let mut buckets: BTreeMap<String, usize> = BTreeMap::new();
    for found in &matches {
        *buckets
            .entry(query.granularity.bucket(found.created_at))
            .or_default() += 1;
    }

    Ok(Json(
        buckets
            .into_iter()
            .map(|(period, count)| TimelineBucket { period, count })
            .collect(),
    ))
}

/// `GET /refs/{reference}` — resolve a stable `strata:doc:<uuid>` reference
/// to its document (SEARCH-04). Same visibility rule as `GET /documents/{id}`:
/// a reference to a document the caller may not view reads as not found.
pub async fn resolve(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(raw): Path<String>,
) -> Result<Json<DocumentRecord>, ApiError> {
    let reference: DocumentRef = raw.parse().map_err(|_| ApiError::InvalidReference(raw))?;
    let id = reference.0;

    let mut conn = state.pool.acquire().await?;
    let record = documents::load_authorized(&mut conn, id, DocumentAction::View, &actor).await?;
    audit::record_read(&mut conn, &actor.user, "document.read", &record, json!({})).await?;
    Ok(Json(record))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_keep_words_together() {
        let word = |text: &str, exact| Word {
            text: text.into(),
            exact,
            filler: false,
        };
        assert_eq!(
            words(r#"rent "annual  report" 2026 """#),
            [
                word("rent", false),
                word("annual report", true),
                word("2026", false)
            ]
        );
        assert_eq!(words(r#"5" pipe"#)[1], word("pipe", true));
    }

    #[test]
    fn excerpts_do_not_begin_or_end_within_a_word() {
        assert_eq!(
            excerpt("alf the\nwords  are cu", true, true),
            "…the words are…"
        );
        assert_eq!(excerpt("short text", false, false), "short text");
    }
}
