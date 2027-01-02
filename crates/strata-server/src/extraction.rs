//! Reads the text of digital documents, so that they can be found by what
//! they say (CAPTURE-07).
//!
//! A background task takes one document after another. `text_extractions`
//! holds what became of each; a document whose current version is not in
//! there, or was given up half-way, is next. That makes the table the queue:
//! a crash loses nothing, and an upgrade catches up on what is already
//! stored.
//!
//! Files are untrusted. PDFs are read by `pdftotext` in a process of its own,
//! with a time limit. Office files are ZIP archives of XML and are read here,
//! with limits on how much comes out of them. Images, and pages without text,
//! are left to `recognition.rs`.

use std::borrow::Cow;
use std::io::Read;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use quick_xml::events::Event;
use sqlx::PgConnection;
use strata_common::DocumentId;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::audit;
use crate::documents::{self, DocumentRecord, ExtractedText};
use crate::error::ApiError;
use crate::{AppState, content};

/// The service account extracted text is attributed to.
pub(crate) const ACTOR: &str = "text-extraction";

/// More text than this is cut off; a thousand pages have about 3 MB.
pub(crate) const MAX_TEXT: u64 = 10 * 1024 * 1024;

/// Office files are held in memory while they are read; larger ones are not
/// attempted.
const MAX_OFFICE_FILE: u64 = 100 * 1024 * 1024;

/// How much XML an office file may unpack to.
const MAX_OFFICE_XML: u64 = 200 * 1024 * 1024;

const PDF_TIMEOUT: Duration = Duration::from_secs(120);

/// How often to look for work nobody announced, such as given-up attempts.
const INTERVAL: Duration = Duration::from_secs(60);

pub(crate) const MAX_ATTEMPTS: i32 = 3;

/// SQL for the state of the text of document `d`: `pending`, `stored`,
/// `empty`, `unsupported`, or `failed`; NULL without any content.
pub(crate) const TEXT_OUTCOME: &str = "(CASE WHEN d.current_version IS NOT NULL THEN COALESCE(
    (SELECT e.outcome FROM text_extractions e
     WHERE e.document = d.id AND e.version = d.current_version AND e.outcome NOT IN ('running', 'recognizing')),
    'pending') END)";

pub(crate) async fn outcome(
    conn: &mut PgConnection,
    record: &DocumentRecord,
) -> Result<Option<String>, ApiError> {
    let query = sqlx::AssertSqlSafe(format!(
        "SELECT {TEXT_OUTCOME} FROM documents d WHERE id = $1"
    ));
    let outcome = sqlx::query_scalar(query)
        .bind(record.id.0)
        .fetch_optional(conn)
        .await?;
    Ok(outcome.flatten())
}

/// Somebody else supplied the text of the current version: leave it alone.
pub(crate) async fn supplied(
    conn: &mut PgConnection,
    record: &DocumentRecord,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO text_extractions (document, version, outcome, attempts, at)
         SELECT $1, $2, 'stored', 0, now() WHERE $2 IS NOT NULL
         ON CONFLICT (document) DO UPDATE SET version = EXCLUDED.version, outcome = 'stored',
             at = now()",
    )
    .bind(record.id.0)
    .bind(record.version)
    .execute(conn)
    .await?;
    Ok(())
}

/// Read the text of documents for as long as the server runs.
pub async fn extract_texts(state: Arc<AppState>) {
    let news = state.clone();
    repeat(state, &news.new_content, extract_next).await;
}

/// Call `job` again and again: at once as long as it finds something to do,
/// else when there is `news` or after a while.
pub(crate) async fn repeat<F>(
    state: Arc<AppState>,
    news: &tokio::sync::Notify,
    job: impl Fn(Arc<AppState>) -> F,
) where
    F: Future<Output = Result<bool, ApiError>> + Send + 'static,
{
    loop {
        // A task of its own: a file that crashes the reader must not end
        // this loop. The attempt is counted, so it ends after a few.
        match tokio::spawn(job(state.clone())).await {
            Ok(Ok(true)) => continue,
            Ok(Ok(false)) => {}
            Ok(Err(error)) => tracing::warn!(%error, "reading texts interrupted"),
            Err(error) => tracing::error!(%error, "reading a text crashed"),
        }
        tokio::select! {
            () = news.notified() => {}
            () = tokio::time::sleep(INTERVAL) => {}
        }
    }
}

/// Read the text of the next document that needs it. Returns whether there
/// was one.
pub async fn extract_next(state: Arc<AppState>) -> Result<bool, ApiError> {
    let state = &*state;
    // Marked as running before the work begins and without holding a lock
    // while it lasts, so nobody has to wait for it.
    let next: Option<(uuid::Uuid, i32, i32)> = sqlx::query_as(
        "INSERT INTO text_extractions (document, version, outcome, attempts, at)
         SELECT d.id, d.current_version, 'running', 1, now()
         FROM documents d LEFT JOIN text_extractions e ON e.document = d.id
         WHERE d.current_version IS NOT NULL
           AND (e.document IS NULL OR e.version <> d.current_version
                OR (e.outcome = 'running' AND e.at < now() - INTERVAL '10 minutes'))
         ORDER BY d.updated_at LIMIT 1
         FOR UPDATE OF d SKIP LOCKED
         ON CONFLICT (document) DO UPDATE SET version = EXCLUDED.version, outcome = 'running',
             at = now(), attempts = CASE WHEN text_extractions.version = EXCLUDED.version
                 THEN text_extractions.attempts + 1 ELSE 1 END
         RETURNING document, version, attempts",
    )
    .fetch_optional(&state.pool)
    .await?;
    let Some((id, version, attempts)) = next else {
        return Ok(false);
    };
    let id = DocumentId(id);
    let result = if attempts > MAX_ATTEMPTS {
        Err(Unreadable::Failed("given up after several attempts".into()))
    } else {
        read(state, id, version).await?
    };
    finish(state, id, version, result).await?;
    Ok(true)
}

/// What a file says.
struct Found {
    text: String,
    /// There are images left that may have more.
    scans: bool,
}

/// Why there is no text.
#[derive(Debug)]
pub(crate) enum Unreadable {
    /// Nothing here can read this kind of file.
    Unsupported,
    Failed(String),
}

fn failed(error: impl std::fmt::Display) -> Unreadable {
    Unreadable::Failed(error.to_string())
}

/// Store the outcome, unless a newer version or somebody's own text came in
/// between.
async fn finish(
    state: &AppState,
    id: DocumentId,
    version: i32,
    result: Result<Found, Unreadable>,
) -> Result<(), ApiError> {
    let mut tx = state.pool.begin().await?;
    let record = match documents::load_locked(&mut tx, id).await {
        Err(ApiError::DocumentNotFound(_)) => return Ok(()),
        record => record?,
    };
    let text = match &result {
        Ok(found) => tidy(&found.text),
        Err(_) => String::new(),
    };
    let outcome = match &result {
        Ok(found) if found.scans => "recognizing",
        Ok(_) if text.is_empty() => "empty",
        Ok(_) => "stored",
        Err(Unreadable::Unsupported) => "unsupported",
        Err(Unreadable::Failed(reason)) => {
            tracing::warn!(document = %id, version, reason, "cannot read the document's text");
            "failed"
        }
    };
    let ours = sqlx::query(
        "UPDATE text_extractions SET outcome = $3, at = now(),
             attempts = CASE WHEN $3 = 'recognizing' THEN 0 ELSE attempts END
         WHERE document = $1 AND version = $2 AND outcome = 'running'",
    )
    .bind(id.0)
    .bind(version)
    .bind(outcome)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if ours == 0 || record.version != Some(version) {
        return Ok(());
    }
    if text.is_empty() {
        // What there is belongs to an earlier version.
        sqlx::query("DELETE FROM document_texts WHERE document = $1")
            .bind(id.0)
            .execute(&mut *tx)
            .await?;
    } else {
        let extracted = ExtractedText {
            text,
            extracted_by: ACTOR.into(),
            extracted_at: strata_db::now(),
            recognized: false,
        };
        let by = audit::Author::only(ACTOR);
        documents::store_text(&mut tx, id, &extracted, by).await?;
    }
    tx.commit().await?;
    if outcome == "recognizing" {
        state.new_scans.notify_one();
    }
    Ok(())
}

/// Lines without trailing blanks, at most one empty line in a row, and none
/// of the control characters that a database or a browser stumbles over.
pub(crate) fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.split(['\n', '\r', '\u{c}']) {
        let line: Cow<str> = if line.contains(|c: char| c.is_control() && c != '\t') {
            line.replace(|c: char| c.is_control() && c != '\t', "")
                .into()
        } else {
            line.into()
        };
        let line = line.trim_end();
        blank = if line.is_empty() { blank + 1 } else { 0 };
        if blank < 2 && !(line.is_empty() && out.is_empty()) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// The outer error is about the installation and worth another attempt, the
/// inner one about the file.
async fn read(
    state: &AppState,
    id: DocumentId,
    version: i32,
) -> Result<Result<Found, Unreadable>, ApiError> {
    let blob = {
        let mut conn = state.pool.acquire().await?;
        match content::find_blob(&mut conn, id, version).await {
            // The document was deleted just now.
            Err(ApiError::VersionNotFound { .. }) => return Ok(Err(Unreadable::Unsupported)),
            blob => blob?,
        }
    };
    let kind = Kind::of(&blob.content_type);
    if kind == Kind::Image && state.recognizer.is_some() {
        return Ok(Ok(Found {
            text: String::new(),
            scans: true,
        }));
    }
    if matches!(kind, Kind::Other | Kind::Image) {
        return Ok(Err(Unreadable::Unsupported));
    }
    if kind == Kind::Office && blob.size as u64 > MAX_OFFICE_FILE {
        return Ok(Err(failed("the file is too large")));
    }
    let mut stored = content::open(state, id, &blob).await?;
    if kind == Kind::Pdf {
        let text = read_pdf(&mut stored).await;
        return Ok(text.map(|text| Found {
            scans: state.recognizer.is_some() && pages(&text).any(blank),
            text,
        }));
    }
    let limit = match kind {
        Kind::Office => MAX_OFFICE_FILE,
        _ => MAX_TEXT,
    };
    let mut bytes = Vec::new();
    if let Err(error) = stored.take(limit).read_to_end(&mut bytes).await {
        return Ok(Err(failed(error)));
    }
    let parsed = tokio::task::spawn_blocking(move || match kind {
        Kind::Office => read_office(&bytes),
        Kind::Html => Ok(strip_html(&decode(&bytes))),
        _ => Ok(decode(&bytes)),
    });
    Ok(parsed
        .await
        .unwrap_or_else(|_| Err(failed("the reader crashed")))
        .map(|text| Found { text, scans: false }))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Pdf,
    Office,
    Html,
    Text,
    Image,
    Other,
}

impl Kind {
    fn of(content_type: &str) -> Self {
        let essence = content_type.split(';').next().unwrap_or("").trim();
        match essence.to_ascii_lowercase().as_str() {
            "application/pdf" => Kind::Pdf,
            "text/html" | "application/xhtml+xml" => Kind::Html,
            "image/png" | "image/jpeg" | "image/tiff" | "image/bmp" | "image/webp" => Kind::Image,
            // Markup that would need a reader of its own.
            "text/rtf" => Kind::Other,
            "application/json" | "application/xml" => Kind::Text,
            // A ZIP file whose type nobody declared may be one as well.
            "application/zip" => Kind::Office,
            t if t.starts_with("application/vnd.openxmlformats-officedocument.")
                || t.starts_with("application/vnd.oasis.opendocument.") =>
            {
                Kind::Office
            }
            t if t.starts_with("text/") => Kind::Text,
            _ => Kind::Other,
        }
    }
}

/// Whether `recognition.rs` can read this kind of file.
pub(crate) fn is_image(content_type: &str) -> bool {
    Kind::of(content_type) == Kind::Image
}

/// The pages of what [`read_pdf`] returns: each one ends with a form feed.
pub(crate) fn pages(text: &str) -> impl Iterator<Item = &str> {
    text.split_terminator('\u{c}')
}

/// Whether there is nothing to read here. Scanners like to leave a line or a
/// dot.
pub(crate) fn blank(page: &str) -> bool {
    !page.contains(char::is_alphanumeric)
}

/// The text layer of a PDF.
pub(crate) async fn read_pdf(
    stored: &mut (impl tokio::io::AsyncRead + Unpin),
) -> Result<String, Unreadable> {
    let mut child = tokio::process::Command::new("pdftotext")
        .args(["-enc", "UTF-8", "-", "-"])
        // Our environment has secrets in it.
        .env_clear()
        .envs(std::env::var_os("PATH").map(|path| ("PATH", path)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| failed(format!("cannot run pdftotext: {error}")))?;
    let mut input = child.stdin.take().expect("piped");
    let output = child.stdout.take().expect("piped");

    let work = async {
        let feed = async {
            let copied = tokio::io::copy(stored, &mut input).await;
            input.shutdown().await.ok();
            drop(input);
            copied
        };
        let mut text = Vec::new();
        let mut output = output.take(MAX_TEXT);
        let (fed, collected) = tokio::join!(feed, output.read_to_end(&mut text));
        collected.map_err(failed)?;
        // Enough read; do not wait for the rest.
        let complete = (text.len() as u64) < MAX_TEXT;
        if complete {
            let status = child.wait().await.map_err(failed)?;
            if !status.success() {
                // A read error on our side shows up as a broken file there.
                fed.map_err(failed)?;
                return Err(failed("pdftotext could not read the file"));
            }
        }
        Ok(String::from_utf8_lossy(&text).into_owned())
    };
    tokio::time::timeout(PDF_TIMEOUT, work)
        .await
        .unwrap_or_else(|_| Err(failed("pdftotext took too long")))
}

/// UTF-8 or UTF-16 as announced, else UTF-8 if it is valid, else what older
/// Windows programs write.
fn decode(bytes: &[u8]) -> String {
    if let Some((encoding, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return encoding.decode(bytes).0.into_owned();
    }
    // The end may be missing in the middle of a character.
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(e) if e.error_len().is_none() => {
            String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned()
        }
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

/// The parts of an office file that hold its text, in reading order.
fn read_office(bytes: &[u8]) -> Result<String, Unreadable> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(failed)?;
    let mut parts: Vec<String> = archive
        .file_names()
        .filter_map(|name| Some(name.ok()?.into_owned()))
        .filter(|name| is_text_part(name))
        .collect();
    if parts.is_empty() {
        return Err(Unreadable::Unsupported);
    }
    // slide2 before slide10
    parts.sort_by_key(|name| (name.len(), name.clone()));
    let mut text = String::new();
    let mut remaining = MAX_OFFICE_XML;
    for name in parts {
        let mut xml = Vec::new();
        archive
            .by_name(&name)
            .map_err(failed)?
            .take(remaining)
            .read_to_end(&mut xml)
            .map_err(failed)?;
        remaining -= xml.len() as u64;
        append_xml_text(&decode(&xml), &mut text)?;
        text.push('\n');
        if remaining == 0 || text.len() as u64 >= MAX_TEXT {
            break;
        }
    }
    let end = text.floor_char_boundary(MAX_TEXT as usize);
    text.truncate(end);
    Ok(text)
}

fn is_text_part(name: &str) -> bool {
    let numbered = |prefix: &str| {
        name.strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(".xml"))
            .is_some_and(|nr| nr.bytes().all(|b| b.is_ascii_digit()))
    };
    matches!(
        name,
        "word/document.xml" | "word/footnotes.xml" | "word/endnotes.xml" | "xl/sharedStrings.xml"
            // OpenDocument, whatever the application.
            | "content.xml"
    ) || [
        "word/header",
        "word/footer",
        "ppt/slides/slide",
        "ppt/notesSlides/notesSlide",
    ]
    .into_iter()
    .any(numbered)
}

/// The text between the tags, with a break after each paragraph or cell.
fn append_xml_text(xml: &str, text: &mut String) -> Result<(), Unreadable> {
    let mut reader = quick_xml::Reader::from_str(xml);
    loop {
        match reader.read_event().map_err(failed)? {
            Event::Text(part) => text.push_str(&part),
            Event::GeneralRef(entity) => match entity.resolve_char_ref() {
                Ok(Some(c)) => text.push(c),
                _ => text.push_str(quick_xml::escape::resolve_xml_entity(&entity).unwrap_or(" ")),
            },
            Event::End(tag) => match tag.local_name().as_ref() {
                "p" | "h" | "si" | "table-cell" => text.push('\n'),
                _ => {}
            },
            Event::Empty(tag) => match tag.local_name().as_ref() {
                "br" | "tab" | "s" | "line-break" | "p" => text.push(' '),
                _ => {}
            },
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

/// Readable text of a web page: no tags, scripts, or styles.
fn strip_html(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = if rest.starts_with("<!--") {
            rest.find("-->").map(|at| at + 3)
        } else {
            // No lowercase copy of the whole rest for each tag.
            let skipped = ["script", "style"].into_iter().find(|name| {
                rest.get(1..=name.len())
                    .is_some_and(|tag| tag.eq_ignore_ascii_case(name))
            });
            match skipped {
                Some(name) => find_end_tag(rest, name),
                None => rest.find('>').map(|at| at + 1),
            }
        };
        let Some(end) = end else {
            rest = "";
            break;
        };
        text.push(if rest.starts_with("</") || rest.starts_with("<br") {
            '\n'
        } else {
            ' '
        });
        rest = &rest[end..];
    }
    text.push_str(rest);
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start + 1..];
        let entity = rest
            .bytes()
            .take(32)
            .position(|b| b == b';')
            .map(|end| &rest[..end]);
        let resolved = entity.and_then(|name| {
            quick_xml::escape::unescape_with(
                &format!("&{name};"),
                quick_xml::escape::resolve_html5_entity,
            )
            .ok()
            .map(Cow::into_owned)
        });
        match (entity, resolved) {
            (Some(name), Some(resolved)) => {
                out.push_str(&resolved);
                rest = &rest[name.len() + 1..];
            }
            _ => out.push('&'),
        }
    }
    out.push_str(rest);
    // Line breaks in the source mean nothing, but separate words.
    out.lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Where the element that `html` starts with ends.
fn find_end_tag(html: &str, name: &str) -> Option<usize> {
    let mut from = 1;
    loop {
        let at = from + html[from..].find("</")?;
        let tag = at + 2;
        if html
            .get(tag..tag + name.len())
            .is_some_and(|found| found.eq_ignore_ascii_case(name))
        {
            return Some(at + html[at..].find('>')? + 1);
        }
        from = tag;
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn archive(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, content) in parts {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn office_files_give_their_text_in_order() {
        let word = archive(&[(
            "word/document.xml",
            "<w:document><w:p><w:r><w:t>Miet</w:t></w:r><w:r><w:t>vertrag</w:t></w:r></w:p>\
             <w:p><w:t>M&#252;ller &amp; Co</w:t></w:p></w:document>",
        )]);
        assert_eq!(
            tidy(&read_office(&word).unwrap()),
            "Mietvertrag\nMüller & Co"
        );

        let slide = |text: &str| format!("<p:sld><a:p><a:t>{text}</a:t></a:p></p:sld>");
        let (second, tenth) = (slide("second"), slide("tenth"));
        let slides = archive(&[
            ("ppt/slides/slide10.xml", &tenth),
            ("ppt/slides/slide2.xml", &second),
            ("ppt/slides/_rels/slide2.xml.rels", "<x>no</x>"),
        ]);
        assert_eq!(tidy(&read_office(&slides).unwrap()), "second\n\ntenth");
    }

    #[test]
    fn other_archives_and_damaged_files_are_told_apart() {
        let photos = archive(&[("photo.jpg", "…")]);
        assert!(matches!(read_office(&photos), Err(Unreadable::Unsupported)));
        assert!(matches!(
            read_office(b"PK nonsense"),
            Err(Unreadable::Failed(_))
        ));
        let broken = archive(&[("content.xml", "<a><b></a>")]);
        assert!(matches!(read_office(&broken), Err(Unreadable::Failed(_))));
    }

    #[test]
    fn web_pages_lose_their_markup() {
        let html = "<html><STYLE>p { color: red }</STYLE><p title='a'>Gr&uuml;&szlig;e &amp;\n mehr</p>\
                    <script>if (a < b) { '</p>' }</script><!-- <p>no</p> -->3 &lt; 4 & so<br>on";
        assert_eq!(strip_html(html), "Grüße &\nmehr\n3 < 4 & so\non");
        assert_eq!(strip_html("cut <scr"), "cut");
        assert_eq!(strip_html("ü<é>ß"), "ü ß");
    }

    #[test]
    fn old_encodings_are_understood() {
        assert_eq!(decode("Grüße".as_bytes()), "Grüße");
        assert_eq!(decode(b"Gr\xfc\xdfe"), "Grüße");
        assert_eq!(decode(b"\xff\xfeG\0r\0\xfc\0"), "Grü");
        assert_eq!(decode("Grü".as_bytes().split_last().unwrap().1), "Gr");
    }

    #[test]
    fn pages_without_text_are_noticed() {
        let blanks: Vec<bool> = pages("Invoice\n\u{c} . \n\u{c}\u{c}7\u{c}")
            .map(blank)
            .collect();
        assert_eq!(blanks, [false, true, true, false]);
    }

    #[test]
    fn tidy_text_has_no_control_characters_or_gaps() {
        assert_eq!(tidy("\n\na\0b  \r\n\n\n\n\tc\u{c}"), "ab\n\n\tc");
    }
}
