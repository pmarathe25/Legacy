//! Streaming output for an archive with independently finished gzip members.
use flate2::{Compression, write::GzEncoder};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

type Compressed = BufWriter<GzEncoder<BufWriter<File>>>;

pub(super) enum Archive {
    Plain(BufWriter<File>),
    Compressed(Option<Compressed>),
}

impl Archive {
    pub(super) fn new(file: File, path: &Path) -> Self {
        let output = BufWriter::with_capacity(64 * 1024, file);
        if is_compressed(path) {
            Self::Compressed(Some(compress(output)))
        } else {
            Self::Plain(output)
        }
    }

    pub(super) fn stream(&mut self) -> &mut dyn Write {
        match self {
            Self::Plain(writer) => writer,
            Self::Compressed(writer) => writer.as_mut().expect("open archive member"),
        }
    }

    pub(super) fn finish_member(&mut self, more: bool) -> io::Result<()> {
        match self {
            Self::Plain(writer) => writer.flush(),
            Self::Compressed(writer) => {
                let compressed = writer.take().expect("open archive member");
                let mut output = compressed
                    .into_inner()
                    .map_err(|error| error.into_error())?
                    .finish()?;
                output.flush()?;
                if more {
                    *writer = Some(compress(output));
                }
                Ok(())
            }
        }
    }
}

fn compress(output: BufWriter<File>) -> Compressed {
    // JSON serialization writes individual keys and values. Feed larger
    // buffers to the encoder while retaining flushes at record boundaries.
    BufWriter::with_capacity(64 * 1024, GzEncoder::new(output, Compression::fast()))
}

fn is_compressed(path: &Path) -> bool {
    path.extension()
        .is_some_and(|part| part.eq_ignore_ascii_case("gz"))
}

pub(super) fn checkpoint_path(archive: &Path, year: u64) -> PathBuf {
    if is_compressed(archive) {
        archive
            .with_extension("")
            .with_extension(format!("year-{year}.json"))
    } else {
        archive.with_extension(format!("year-{year}.json"))
    }
}
