use super::*;

const IN: u8 = 1;
const OUT: u8 = 0;

#[test]
fn a_file_in_memory_reads_nothing() {
    assert!(missing_ranges(&[IN; 8], 16, 128).is_empty());
}

#[test]
fn a_dropped_file_reads_whole_and_stops_at_its_end() {
    // The last page holds only 4 of its 16 bytes.
    assert_eq!(missing_ranges(&[OUT; 3], 16, 36), vec![0..36]);
}

#[test]
fn a_few_cached_pages_between_dropped_ones_are_read_through() {
    let mut pages = vec![OUT; 10];
    pages[4] = IN;
    pages[5] = IN;
    assert_eq!(missing_ranges(&pages, 16, 160), vec![0..160]);
}

#[test]
fn a_long_cached_run_splits_the_read() {
    let mut pages = vec![IN; MERGE_PAGES + 4];
    pages[0] = OUT;
    pages[MERGE_PAGES + 2] = OUT;
    let len = pages.len() * 16;
    assert_eq!(
        missing_ranges(&pages, 16, len),
        vec![
            0..16,
            ((MERGE_PAGES + 2) * 16) as u64..((MERGE_PAGES + 3) * 16) as u64
        ]
    );
}

#[test]
fn only_the_low_bit_says_a_page_is_in_memory() {
    // mincore sets other bits for referenced or modified pages.
    assert!(missing_ranges(&[0b11, 0b101], 16, 32).is_empty());
    assert_eq!(missing_ranges(&[0b10, IN], 16, 32), vec![0..16]);
}

#[test]
fn a_dropped_file_is_read_back_and_then_left_alone() {
    let directory = scratch_dir("dropped");
    let path = directory.join("model.gguf");
    let bytes: Vec<u8> = (0..3 * CHUNK + 12_345).map(|at| at as u8).collect();
    std::fs::write(&path, &bytes).unwrap();
    File::open(&path).unwrap().sync_all().unwrap();
    drop_pages(&path);
    assert_eq!(read_back(&path).unwrap(), bytes.len() as u64);
    assert_eq!(read_back(&path).unwrap(), 0);
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn an_empty_or_missing_file_reads_nothing() {
    let directory = scratch_dir("empty");
    let empty = directory.join("empty.gguf");
    std::fs::write(&empty, b"").unwrap();
    assert_eq!(read_back(&empty).unwrap(), 0);
    assert!(read_back(&directory.join("missing.gguf")).is_err());
    let _ = std::fs::remove_dir_all(directory);
}

fn scratch_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "hex-model-pages-{tag}-{}-{}",
        std::process::id(),
        crate::desktop::events::now_ms()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Drops `path`'s clean pages from memory, as macOS does under pressure.
fn drop_pages(path: &Path) {
    use std::os::fd::AsRawFd;
    let file = File::open(path).unwrap();
    let len = file.metadata().unwrap().len() as usize;
    // SAFETY: a fresh read-only mapping of the whole file, unmapped below.
    unsafe {
        let map = libc::mmap(
            std::ptr::null_mut(),
            len,
            libc::PROT_READ,
            libc::MAP_SHARED,
            file.as_raw_fd(),
            0,
        );
        assert_ne!(map, libc::MAP_FAILED);
        assert_eq!(libc::msync(map, len, libc::MS_INVALIDATE), 0);
        libc::munmap(map, len);
    }
    assert_eq!(dropped(&file).unwrap(), vec![0..len as u64]);
}
