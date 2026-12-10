//! Reads the speech model's file back into memory when a dictation starts,
//! while the person is still speaking.
//!
//! Hex maps a GGUF model's weights from its file, and ggml keeps them resident
//! only for a few minutes after a run (see `Parakeet::prewarm`). After that,
//! macOS drops those pages whenever it needs the memory. The next dictation
//! then faults the whole file back in, page by page, before it can decode:
//! 11.6 s for the 2.35 GB Cohere Transcribe 2 on a 16 GB Mac, against 0.7 s
//! warm. Reading the same file through in large blocks takes 4.2 s, and the
//! decode after it runs warm.
//!
//! [`read_back_held`] does that read on its own thread when a dictation turns
//! intentional. It never touches the engine, so nothing queues ahead of the
//! dictation, and it reads only the pages macOS dropped: for a warm model it
//! costs one residency check.

use std::fs::File;
use std::ops::Range;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Bytes read per call: large enough that the disk streams.
const CHUNK: usize = 8 << 20;

/// Resident pages between two dropped runs that are read again anyway, so a
/// file with a few pages still cached reads in long sequential runs.
const MERGE_PAGES: usize = 64;

/// Whether a read is running, so presses in quick succession start one.
static READING: AtomicBool = AtomicBool::new(false);

/// Reads the pages of the engine's model file that are no longer in memory,
/// on a background thread. Does nothing while a read is running, without a
/// shared engine, or when the engine holds no installed GGUF model.
pub(crate) fn read_back_held() {
    if READING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("hex-model-pages".into())
        .spawn(|| {
            if let Some(path) = held_model_path() {
                let started = Instant::now();
                match read_back(&path) {
                    Ok(0) => {}
                    Ok(read) => tracing::info!(
                        read_mb = read >> 20,
                        read_ms = started.elapsed().as_millis(),
                        "read the speech model back into memory"
                    ),
                    Err(error) => {
                        tracing::debug!(%error, "could not read the speech model into memory");
                    }
                }
            }
            READING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        READING.store(false, Ordering::Release);
    }
}

fn held_model_path() -> Option<std::path::PathBuf> {
    let selection =
        crate::transcription::engine::TranscriptionEngine::shared()?.held_selection()?;
    let definition = crate::transcription::models::validate(&selection).ok()?;
    crate::transcription::models::model_path(&definition).ok()
}

/// Reads the parts of `path` that are not in memory, and returns how many
/// bytes that was.
pub(crate) fn read_back(path: &Path) -> std::io::Result<u64> {
    let file = File::open(path)?;
    let missing = dropped(&file)?;
    let mut buffer = vec![0; CHUNK];
    let mut read = 0;
    for range in missing {
        let mut at = range.start;
        while at < range.end {
            let take = usize::try_from(range.end - at).map_or(CHUNK, |left| left.min(CHUNK));
            file.read_exact_at(&mut buffer[..take], at)?;
            at += take as u64;
            read += take as u64;
        }
    }
    Ok(read)
}

/// The byte ranges of `file` that are not in memory.
fn dropped(file: &File) -> std::io::Result<Vec<Range<u64>>> {
    let len = usize::try_from(file.metadata()?.len())
        .map_err(|_| std::io::Error::other("the model file is too large to map"))?;
    if len == 0 {
        return Ok(Vec::new());
    }
    let resident = resident_pages(file, len)?;
    Ok(missing_ranges(&resident, page_size(), len))
}

fn page_size() -> usize {
    // SAFETY: sysconf reads a constant of the running system.
    usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap_or(16 << 10)
}

/// One byte per page of `file`'s first `len` bytes, its low bit set when the
/// page is in memory.
fn resident_pages(file: &File, len: usize) -> std::io::Result<Vec<u8>> {
    use std::os::fd::AsRawFd;
    // SAFETY: a fresh read-only shared mapping of the whole file, unmapped
    // below; `mincore` writes one byte per page into a buffer that size.
    unsafe {
        let map = libc::mmap(
            std::ptr::null_mut(),
            len,
            libc::PROT_READ,
            libc::MAP_SHARED,
            file.as_raw_fd(),
            0,
        );
        if map == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        let mut pages = vec![0u8; len.div_ceil(page_size())];
        let checked = libc::mincore(map, len, pages.as_mut_ptr().cast());
        let error = std::io::Error::last_os_error();
        libc::munmap(map, len);
        if checked != 0 {
            return Err(error);
        }
        Ok(pages)
    }
}

/// The byte ranges of a `len`-byte file whose pages (`page` bytes each, one
/// entry per page in `resident`) are not in memory, joined across short
/// resident runs ([`MERGE_PAGES`]).
pub(crate) fn missing_ranges(resident: &[u8], page: usize, len: usize) -> Vec<Range<u64>> {
    let mut pages: Vec<Range<usize>> = Vec::new();
    for (index, _) in resident
        .iter()
        .enumerate()
        .filter(|(_, state)| *state & 1 == 0)
    {
        match pages.last_mut() {
            Some(last) if index <= last.end + MERGE_PAGES => last.end = index + 1,
            _ => pages.push(index..index + 1),
        }
    }
    pages
        .into_iter()
        .map(|run| (run.start * page) as u64..(run.end * page).min(len) as u64)
        .collect()
}

#[cfg(test)]
#[path = "model_pages_tests.rs"]
mod tests;
