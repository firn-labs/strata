//! Writing a ZIP file piece by piece, without holding it in memory.
//!
//! ZIP libraries write synchronously. That happens on a thread of its own,
//! which is fed through a channel with room for a few pieces: whoever reads
//! slowly slows down everything before it.

use std::io::{self, Write};

use bytes::Bytes;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use zip::write::SimpleFileOptions;

const PIECE: usize = 64 * 1024;

enum Piece {
    File {
        name: String,
        at: Timestamp,
        compress: bool,
    },
    Data(Bytes),
    End,
}

pub(super) struct Archive<W> {
    pieces: mpsc::Sender<Piece>,
    writer: JoinHandle<io::Result<W>>,
}

impl<W: Write + Send + 'static> Archive<W> {
    pub fn new(out: W) -> Self {
        let (pieces, received) = mpsc::channel(4);
        Self {
            pieces,
            writer: tokio::task::spawn_blocking(move || write(out, received)),
        }
    }

    async fn send(&self, piece: Piece) -> io::Result<()> {
        // The reason comes from `finish`; here it only matters to stop.
        let stopped = |_| io::Error::from(io::ErrorKind::BrokenPipe);
        self.pieces.send(piece).await.map_err(stopped)
    }

    pub async fn add(&self, name: &str, at: Timestamp, content: Vec<u8>) -> io::Result<()> {
        self.copy(name, at, true, &mut &content[..]).await
    }

    pub async fn copy(
        &self,
        name: &str,
        at: Timestamp,
        compress: bool,
        content: &mut (impl AsyncRead + Unpin + ?Sized),
    ) -> io::Result<()> {
        let name = name.to_owned();
        self.send(Piece::File { name, at, compress }).await?;
        loop {
            let mut piece = Vec::with_capacity(PIECE);
            if (&mut *content)
                .take(PIECE as u64)
                .read_to_end(&mut piece)
                .await?
                == 0
            {
                return Ok(());
            }
            self.send(Piece::Data(piece.into())).await?;
        }
    }

    /// Write the directory at the end. Without that, or after an error, it is
    /// not a ZIP file, and no program takes it for a complete one.
    pub async fn finish(self, result: io::Result<()>) -> io::Result<W> {
        let complete = match &result {
            Ok(()) => self.send(Piece::End).await,
            Err(_) => Ok(()),
        };
        drop(self.pieces);
        let written = self.writer.await.map_err(io::Error::other)?;
        match result {
            // Our own error only says that the writer stopped.
            Err(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(error),
            _ => written.and_then(|out| complete.map(|()| out)),
        }
    }
}

fn write<W: Write>(out: W, mut pieces: mpsc::Receiver<Piece>) -> io::Result<W> {
    let mut zip = zip::ZipWriter::new_stream(out);
    while let Some(piece) = pieces.blocking_recv() {
        match piece {
            Piece::File { name, at, compress } => {
                let options = SimpleFileOptions::default()
                    // Sizes are not known beforehand.
                    .large_file(true)
                    .unix_permissions(0o644)
                    .last_modified_time(time(at))
                    .compression_method(match compress {
                        true => zip::CompressionMethod::Deflated,
                        false => zip::CompressionMethod::Stored,
                    });
                zip.start_file(name, options)?;
            }
            Piece::Data(data) => zip.write_all(&data)?,
            Piece::End => {
                let mut out = zip.finish()?.into_inner();
                out.flush()?;
                return Ok(out);
            }
        }
    }
    Err(io::Error::other("the export was not completed"))
}

fn time(at: Timestamp) -> zip::DateTime {
    let at = at.to_zoned_datetime(TimeZone::UTC).datetime();
    let part = |value: i8| value.unsigned_abs();
    zip::DateTime::from_date_and_time(
        at.year().unsigned_abs(),
        part(at.month()),
        part(at.day()),
        part(at.hour()),
        part(at.minute()),
        part(at.second()),
    )
    .unwrap_or_default()
}
