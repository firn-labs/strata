//! Recognizes text in scans and photos (CAPTURE-05).
//!
//! `extraction.rs` reads every document first. Where that leaves images, or
//! pages of a PDF without any text, this second background task turns them
//! into text. It takes one document at a time, so that a long scan does not
//! hold up documents that are quick to read.
//!
//! Images are untrusted. They are handled by programs of their own, without
//! our environment and with limits on memory, pixels, pages, and time. Nothing
//! is written to disk, because content may be encrypted where it is stored.

use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use strata_common::DocumentId;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};

use crate::documents::{self, ExtractedText};
use crate::error::ApiError;
use crate::extraction::{self, MAX_ATTEMPTS, MAX_TEXT, blank};
use crate::{AppState, audit, content};

/// Pages are drawn with this many pixels on the longer side, whatever size
/// they claim to have: 300 per inch for A4.
const PAGE_PIXELS: usize = 3508;

/// Larger images are not attempted.
const MAX_PIXELS: usize = 100_000_000;
const MAX_IMAGE: u64 = 100 * 1024 * 1024;

/// Further pages are left out.
const MAX_PAGES: usize = 500;

/// For one image.
const IMAGE_TIMEOUT: Duration = Duration::from_secs(120);

/// For one document.
const TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// Memory for one program, in bytes.
#[cfg(target_os = "linux")]
const MAX_MEMORY: u64 = 2 * 1024 * 1024 * 1024;

/// Something that finds text in an image.
#[async_trait::async_trait]
pub trait Recognizer: Send + Sync {
    /// The text in `image`, which is in a common format such as PNG, JPEG,
    /// TIFF, or PGM. An error says why there is none.
    async fn recognize(&self, image: Bytes) -> Result<String, String>;
}

/// Runs Tesseract, which has to be installed along with its languages.
pub struct Tesseract {
    languages: String,
}

impl Tesseract {
    /// `languages` as Tesseract names them, such as `deu+eng`.
    pub async fn find(languages: &str) -> Result<Self, String> {
        let output = confined("tesseract")
            .arg("--list-langs")
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|error| format!("cannot run tesseract: {error}"))?;
        let installed = String::from_utf8_lossy(&output.stdout);
        for language in languages.split('+') {
            if !installed.lines().any(|line| line.trim() == language) {
                return Err(format!("tesseract has no language '{language}'"));
            }
        }
        Ok(Self {
            languages: languages.to_owned(),
        })
    }
}

#[async_trait::async_trait]
impl Recognizer for Tesseract {
    async fn recognize(&self, image: Bytes) -> Result<String, String> {
        let mut child = confined("tesseract")
            .args(["stdin", "stdout", "-l", &self.languages])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| format!("cannot run tesseract: {error}"))?;
        let mut input = child.stdin.take().expect("piped");
        let output = child.stdout.take().expect("piped");
        let work = async {
            let feed = async {
                // Not reading everything shows in the exit code.
                input.write_all(&image).await.ok();
                drop(input);
            };
            let mut text = Vec::new();
            let mut output = output.take(MAX_TEXT);
            let ((), read) = tokio::join!(feed, output.read_to_end(&mut text));
            read.map_err(|error| error.to_string())?;
            succeeded(&mut child, "tesseract").await?;
            Ok(String::from_utf8_lossy(&text).into_owned())
        };
        tokio::time::timeout(IMAGE_TIMEOUT, work)
            .await
            .unwrap_or_else(|_| Err("tesseract took too long".into()))
    }
}

/// A program that gets nothing but what it needs.
fn confined(program: &str) -> Command {
    #[cfg(target_os = "linux")]
    let mut command = {
        let mut command = Command::new("prlimit");
        command.arg(format!("--as={MAX_MEMORY}")).arg("--core=0");
        command.arg(program);
        command
    };
    #[cfg(not(target_os = "linux"))]
    let mut command = Command::new(program);
    command
        // Our environment has secrets in it.
        .env_clear()
        .envs(std::env::var_os("PATH").map(|path| ("PATH", path)))
        // One processor is enough; the rest is for those who are waiting.
        .env("OMP_THREAD_LIMIT", "1")
        .stderr(Stdio::null())
        .kill_on_drop(true);
    command
}

async fn succeeded(child: &mut Child, program: &str) -> Result<(), String> {
    match child.wait().await {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err(format!("{program} could not read the file")),
        Err(error) => Err(error.to_string()),
    }
}

/// Recognize text for as long as the server runs.
pub async fn recognize_texts(state: Arc<AppState>) {
    let news = state.clone();
    extraction::repeat(state, &news.new_scans, recognize_next).await;
}

/// A document being worked on.
struct Claim {
    document: DocumentId,
    version: i32,
    attempts: i32,
}

enum Stopped {
    /// A newer version or somebody's own text came in between.
    Superseded,
    Failed(String),
    Installation(ApiError),
}

impl From<ApiError> for Stopped {
    fn from(error: ApiError) -> Self {
        Self::Installation(error)
    }
}

impl From<String> for Stopped {
    fn from(reason: String) -> Self {
        Self::Failed(reason)
    }
}

/// Recognize the text of the next document that needs it. Returns whether
/// there was one.
pub async fn recognize_next(state: Arc<AppState>) -> Result<bool, ApiError> {
    let Some(recognizer) = state.recognizer.clone() else {
        return Ok(false);
    };
    let next: Option<(uuid::Uuid, i32, i32)> = sqlx::query_as(
        "UPDATE text_extractions SET at = now(), attempts = attempts + 1
         WHERE document = (
             SELECT document FROM text_extractions
             WHERE outcome = 'recognizing'
               AND (attempts = 0 OR at < now() - INTERVAL '10 minutes')
             ORDER BY at LIMIT 1 FOR UPDATE SKIP LOCKED)
         RETURNING document, version, attempts",
    )
    .fetch_optional(&state.pool)
    .await?;
    let Some((document, version, attempts)) = next else {
        return Ok(false);
    };
    let claim = Claim {
        document: DocumentId(document),
        version,
        attempts,
    };
    let result = if attempts > MAX_ATTEMPTS {
        Err(Stopped::Failed("given up after several attempts".into()))
    } else {
        tokio::time::timeout(TIMEOUT, read(&state, recognizer.as_ref(), &claim))
            .await
            .unwrap_or_else(|_| Err(Stopped::Failed("it took too long".into())))
    };
    match result {
        Ok(text) => finish(&state, &claim, Ok(text)).await?,
        Err(Stopped::Failed(reason)) => finish(&state, &claim, Err(reason)).await?,
        Err(Stopped::Superseded) => {}
        Err(Stopped::Installation(error)) => return Err(error),
    }
    Ok(true)
}

async fn read(
    state: &AppState,
    recognizer: &dyn Recognizer,
    claim: &Claim,
) -> Result<String, Stopped> {
    let blob = {
        let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
        match content::find_blob(&mut conn, claim.document, claim.version).await {
            Err(ApiError::VersionNotFound { .. }) => return Err(Stopped::Superseded),
            blob => blob?,
        }
    };
    let mut stored = content::open(state, claim.document, &blob).await?;
    if extraction::is_image(&blob.content_type) {
        if blob.size as u64 > MAX_IMAGE {
            return Err(Stopped::Failed("the image is too large".into()));
        }
        let mut bytes = Vec::new();
        stored
            .read_to_end(&mut bytes)
            .await
            .map_err(|error| error.to_string())?;
        check_image(&bytes)?;
        return Ok(recognizer.recognize(bytes.into()).await?);
    }

    let text = extraction::read_pdf(&mut stored)
        .await
        .map_err(|_| "the PDF could not be read".to_owned())?;
    let mut pages: Vec<String> = extraction::pages(&text).map(str::to_owned).collect();
    let mut scans: Vec<usize> = (0..pages.len()).filter(|&nr| blank(&pages[nr])).collect();
    if scans.len() > MAX_PAGES {
        tracing::warn!(document = %claim.document, "only the first {MAX_PAGES} scanned pages are read");
        scans.truncate(MAX_PAGES);
    }
    let (Some(first), Some(last)) = (scans.first(), scans.last()) else {
        return Ok(text);
    };
    let stored = content::open(state, claim.document, &blob).await?;
    let mut drawn = Drawing::start(stored, *first, *last)?;
    let mut problem = None;
    for (nr, page) in pages.iter_mut().enumerate().take(last + 1).skip(*first) {
        let Some(image) = drawn.next().await? else {
            break;
        };
        if scans.binary_search(&nr).is_err() {
            continue;
        }
        // One bad page does not spoil the others.
        match recognizer.recognize(image).await {
            Ok(text) => *page = text,
            Err(reason) => problem = Some(reason),
        }
        still_ours(state, claim).await?;
    }
    drawn.finish().await?;
    if let Some(reason) = problem {
        if pages.iter().all(|page| blank(page)) {
            return Err(Stopped::Failed(reason));
        }
        tracing::warn!(document = %claim.document, reason, "some pages could not be read");
    }
    Ok(pages.join("\u{c}"))
}

/// Say that the work goes on, unless it is no longer wanted.
async fn still_ours(state: &AppState, claim: &Claim) -> Result<(), Stopped> {
    let ours = sqlx::query(
        "UPDATE text_extractions SET at = now()
         WHERE document = $1 AND version = $2 AND attempts = $3 AND outcome = 'recognizing'",
    )
    .bind(claim.document.0)
    .bind(claim.version)
    .bind(claim.attempts)
    .execute(&state.pool)
    .await
    .map_err(ApiError::from)?
    .rows_affected();
    match ours {
        0 => Err(Stopped::Superseded),
        _ => Ok(()),
    }
}

/// An image says how large it is before anything has to be unpacked.
fn check_image(bytes: &[u8]) -> Result<(), String> {
    let size = imagesize::blob_size(bytes).map_err(|error| error.to_string())?;
    match size.width.checked_mul(size.height) {
        Some(0) => Err("the image is empty".into()),
        Some(pixels) if pixels <= MAX_PIXELS => Ok(()),
        _ => Err("the image has too many pixels".into()),
    }
}

/// The pages of a PDF as gray images, one after the other.
struct Drawing {
    child: Child,
    output: BufReader<tokio::process::ChildStdout>,
    feed: tokio::task::JoinHandle<()>,
}

impl Drawing {
    /// Pages count from 0 here and from 1 in the program.
    fn start(
        mut pdf: impl AsyncRead + Unpin + Send + 'static,
        first: usize,
        last: usize,
    ) -> Result<Self, String> {
        let mut child = confined("pdftoppm")
            .args(["-gray", "-scale-to", &PAGE_PIXELS.to_string()])
            .args([
                "-f",
                &(first + 1).to_string(),
                "-l",
                &(last + 1).to_string(),
            ])
            .arg("-")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| format!("cannot run pdftoppm: {error}"))?;
        let mut input = child.stdin.take().expect("piped");
        let output = BufReader::new(child.stdout.take().expect("piped"));
        let feed = tokio::spawn(async move {
            // What is missing shows in the exit code.
            tokio::io::copy(&mut pdf, &mut input).await.ok();
            input.shutdown().await.ok();
        });
        Ok(Self {
            child,
            output,
            feed,
        })
    }

    async fn next(&mut self) -> Result<Option<Bytes>, String> {
        let image = read_pgm(&mut self.output);
        tokio::time::timeout(IMAGE_TIMEOUT, image)
            .await
            .unwrap_or_else(|_| Err("pdftoppm took too long".into()))
    }

    async fn finish(mut self) -> Result<(), String> {
        let end = async {
            tokio::io::copy(&mut self.output, &mut tokio::io::sink())
                .await
                .ok();
            succeeded(&mut self.child, "pdftoppm").await
        };
        tokio::time::timeout(IMAGE_TIMEOUT, end)
            .await
            .unwrap_or_else(|_| Err("pdftoppm took too long".into()))
    }
}

impl Drop for Drawing {
    fn drop(&mut self) {
        self.feed.abort();
    }
}

/// Read one image: `P5`, width, height, and 255 in lines of text, then a
/// byte for each pixel.
async fn read_pgm(input: &mut (impl AsyncBufReadExt + Unpin)) -> Result<Option<Bytes>, String> {
    let damaged = || "pdftoppm wrote something unexpected".to_owned();
    let mut image = Vec::new();
    for line in 0..3 {
        let read = (&mut *input)
            .take(64)
            .read_until(b'\n', &mut image)
            .await
            .map_err(|error| error.to_string())?;
        if read == 0 && line == 0 {
            return Ok(None);
        }
    }
    let header = std::str::from_utf8(&image).map_err(|_| damaged())?;
    let mut parts = header.split_ascii_whitespace();
    let (Some("P5"), Some(width), Some(height), Some("255"), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return Err(damaged());
    };
    let size = width
        .parse::<usize>()
        .ok()
        .zip(height.parse::<usize>().ok())
        .and_then(|(width, height)| width.checked_mul(height))
        .filter(|pixels| (1..=MAX_PIXELS).contains(pixels))
        .ok_or_else(damaged)?;
    let start = image.len();
    image.resize(start + size, 0);
    input
        .read_exact(&mut image[start..])
        .await
        .map_err(|_| damaged())?;
    Ok(Some(image.into()))
}

/// Store the outcome. Without a result, what `extraction.rs` has found before
/// stays.
async fn finish(
    state: &AppState,
    claim: &Claim,
    result: Result<String, String>,
) -> Result<(), ApiError> {
    let id = claim.document;
    let mut tx = state.pool.begin().await?;
    let record = match documents::load_locked(&mut tx, id).await {
        Err(ApiError::DocumentNotFound(_)) => return Ok(()),
        record => record?,
    };
    let text = match &result {
        Ok(text) => extraction::tidy(text),
        Err(reason) => {
            tracing::warn!(document = %id, reason, "cannot recognize the document's text");
            String::new()
        }
    };
    let ours = sqlx::query(
        "UPDATE text_extractions SET at = now(), outcome = CASE
             WHEN $4 OR EXISTS (SELECT 1 FROM document_texts WHERE document = $1) THEN 'stored'
             WHEN $5 THEN 'empty' ELSE 'failed' END
         WHERE document = $1 AND version = $2 AND attempts = $3 AND outcome = 'recognizing'",
    )
    .bind(id.0)
    .bind(claim.version)
    .bind(claim.attempts)
    .bind(!text.is_empty())
    .bind(result.is_ok())
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if ours == 0 || record.version != Some(claim.version) {
        return Ok(());
    }
    if !text.is_empty() {
        let extracted = ExtractedText {
            text,
            extracted_by: extraction::ACTOR.into(),
            extracted_at: strata_db::now(),
            recognized: true,
        };
        let by = audit::Author::only(extraction::ACTOR);
        documents::store_text(&mut tx, id, &extracted, by).await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn images_are_cut_from_the_stream() {
        let mut input: &[u8] = b"P5\n2 2\n255\nabcdP5\n1 1\n255\n\n";
        let first = read_pgm(&mut input).await.unwrap().unwrap();
        assert_eq!(&first[..], b"P5\n2 2\n255\nabcd");
        let second = read_pgm(&mut input).await.unwrap().unwrap();
        assert_eq!(&second[..], b"P5\n1 1\n255\n\n");
        assert!(read_pgm(&mut input).await.unwrap().is_none());

        let broken: [&[u8]; 5] = [
            b"P5\n2 2\n255\nabc",
            b"P5\n99999999 99999999\n255\n",
            b"P5\n18446744073709551615 2\n255\n",
            b"P6\n1 1\n255\na",
            b"P5\n",
        ];
        for mut input in broken {
            assert!(read_pgm(&mut input).await.is_err(), "{input:?}");
        }
    }

    /// The start of a PNG that claims to be this large.
    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut image = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        image.extend(width.to_be_bytes());
        image.extend(height.to_be_bytes());
        image.extend([8, 0, 0, 0, 0, 0, 0, 0, 0]);
        image
    }

    #[test]
    fn images_that_would_unpack_to_something_huge_are_refused() {
        assert!(check_image(&png(2480, 3508)).is_ok());
        assert!(check_image(&png(100_000, 100_000)).is_err());
        assert!(check_image(&png(u32::MAX, u32::MAX)).is_err());
        assert!(check_image(&png(0, 5)).is_err());
        assert!(check_image(b"no image").is_err());
    }
}
