//! End-to-end tests: verify Rust eStargz parser output matches
//! what Podman sees when running the same image.
//!
//! Uses the raw layer blob fetched via `crane blob` from
//! ghcr.io/stargz-containers/alpine:3.15.3-esgz (linux/amd64).

use std::collections::HashSet;
use std::fs::File;
use std::path::PathBuf;

use stargz_snapshotter::estargz::reader::StargzReader;
use stargz_snapshotter::estargz::toc::{EntryType, Jtoc, TocEntry};

fn layer_path() -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("testdata/images/alpine-layer.tar.gz");
    p
}

fn load_toc() -> Jtoc {
    let path = layer_path();
    assert!(path.exists(), "Test layer not found: {}", path.display());

    let file = File::open(&path).unwrap();
    let mut reader = StargzReader::new(file).unwrap();
    reader.read_footer().unwrap();
    reader.read_toc().unwrap().clone()
}

// --- Footer & TOC structural tests ---

#[test]
fn e2e_footer_is_51_bytes_estargz() {
    let path = layer_path();
    let file = File::open(&path).unwrap();
    let mut reader = StargzReader::new(file).unwrap();
    let (toc_offset, footer_size) = reader.read_footer().unwrap();

    assert_eq!(footer_size, 51, "eStargz footer must be 51 bytes");
    assert!(toc_offset > 0);
    assert!(
        (toc_offset as u64) < reader.size(),
        "TOC offset must be within file"
    );
}

#[test]
fn e2e_toc_version_1() {
    let toc = load_toc();
    assert_eq!(toc.version, 1);
}

#[test]
fn e2e_toc_has_511_entries() {
    let toc = load_toc();
    assert_eq!(toc.entries.len(), 511, "Alpine eStargz should have 511 TOC entries");
}

// --- File existence tests (must match `podman run ... find`) ---

#[test]
fn e2e_contains_expected_files() {
    let toc = load_toc();
    let names: HashSet<String> = toc
        .entries
        .iter()
        .map(|e| {
            let n = e.name.trim_start_matches("./").trim_start_matches('/');
            n.trim_end_matches('/').to_string()
        })
        .collect();

    let expected = [
        "bin/busybox",
        "etc/alpine-release",
        "etc/os-release",
        "etc/passwd",
        "etc/hosts",
        "etc/shadow",
        "etc/shells",
        "etc/group",
        "lib/ld-musl-x86_64.so.1",
        "lib/libcrypto.so.1.1",
        "lib/libssl.so.1.1",
        "lib/libz.so.1.2.12",
        "lib/libapk.so.3.12.0",
    ];

    for f in &expected {
        assert!(names.contains(*f), "Missing expected file: {}", f);
    }
}

#[test]
fn e2e_contains_prefetch_landmark() {
    let toc = load_toc();
    let has_landmark = toc
        .entries
        .iter()
        .any(|e| e.name.contains(".prefetch.landmark"));
    assert!(has_landmark, "eStargz must have .prefetch.landmark");
}

// --- File metadata tests (must match `podman run ... stat`) ---

#[test]
fn e2e_busybox_metadata() {
    let toc = load_toc();
    let entry = toc.lookup("bin/busybox").expect("bin/busybox not found");
    assert_eq!(entry.entry_type, EntryType::Reg);
    assert_eq!(entry.size, 824984, "busybox size mismatch");
    // Mode 755 = 0o755 = 493
    assert_eq!(entry.mode & 0o777, 0o755, "busybox should be 755");
}

#[test]
fn e2e_alpine_release_metadata() {
    let toc = load_toc();
    let entry = toc
        .lookup("etc/alpine-release")
        .expect("etc/alpine-release not found");
    assert_eq!(entry.entry_type, EntryType::Reg);
    assert_eq!(entry.size, 7, "alpine-release is '3.15.3\\n' = 7 bytes");
    assert_eq!(entry.mode & 0o777, 0o644);
}

#[test]
fn e2e_os_release_metadata() {
    let toc = load_toc();
    let entry = toc
        .lookup("etc/os-release")
        .expect("etc/os-release not found");
    assert_eq!(entry.entry_type, EntryType::Reg);
    assert_eq!(entry.size, 164);
    assert_eq!(entry.mode & 0o777, 0o644);
}

#[test]
fn e2e_passwd_metadata() {
    let toc = load_toc();
    let entry = toc.lookup("etc/passwd").expect("etc/passwd not found");
    assert_eq!(entry.entry_type, EntryType::Reg);
    assert_eq!(entry.size, 1172);
    assert_eq!(entry.mode & 0o777, 0o644);
}

// --- Symlink tests ---

#[test]
fn e2e_busybox_symlinks() {
    let toc = load_toc();

    // Many /bin/* are symlinks to busybox
    let symlinks_to_busybox: Vec<&TocEntry> = toc
        .entries
        .iter()
        .filter(|e| e.entry_type == EntryType::Symlink && e.link_name.contains("busybox"))
        .collect();

    // Alpine 3.15 has ~300+ busybox applet symlinks
    assert!(
        symlinks_to_busybox.len() > 100,
        "Expected 100+ busybox symlinks, got {}",
        symlinks_to_busybox.len()
    );

    // Verify specific ones
    let ash = toc.lookup("bin/ash").expect("bin/ash");
    assert_eq!(ash.entry_type, EntryType::Symlink);
    assert!(
        ash.link_name.contains("busybox"),
        "ash should link to busybox, got: {}",
        ash.link_name
    );
}

// --- Directory structure tests ---

#[test]
fn e2e_directory_structure() {
    let toc = load_toc();
    let dirs: HashSet<String> = toc
        .entries
        .iter()
        .filter(|e| e.entry_type == EntryType::Dir)
        .map(|e| e.name.trim_end_matches('/').to_string())
        .collect();

    for d in &["bin", "etc", "lib", "usr", "var", "tmp", "dev", "proc", "sys"] {
        assert!(dirs.contains(*d), "Missing directory: {}", d);
    }
}

// --- Data integrity: decompress a chunk and verify content ---

#[test]
fn e2e_decompress_alpine_release() {
    let path = layer_path();
    let file = File::open(&path).unwrap();
    let mut reader = StargzReader::new(file).unwrap();
    reader.read_footer().unwrap();
    let toc = reader.read_toc().unwrap().clone();

    let entry = toc
        .lookup("etc/alpine-release")
        .expect("etc/alpine-release not found");
    assert!(entry.offset > 0, "File should have an offset");

    // Decompress the chunk containing this file
    // The chunk is a gzip member starting at entry.offset
    // We need to figure out its compressed size (next entry's offset - this offset)
    let next_offset = toc
        .entries
        .iter()
        .filter(|e| e.offset > entry.offset && e.is_data_type())
        .map(|e| e.offset)
        .min()
        .unwrap_or(reader.size() as i64);

    let compressed_size = (next_offset - entry.offset) as usize;
    let decompressed = reader
        .decompress_chunk(entry.offset as u64, compressed_size)
        .expect("decompress chunk");

    // The decompressed data is a tar segment - find our file content inside
    // For small files in eStargz, the tar entry header (512 bytes) + content
    // The file is 7 bytes: "3.15.3\n"
    let content_str = String::from_utf8_lossy(&decompressed);
    assert!(
        content_str.contains("3.15.3"),
        "Decompressed chunk should contain '3.15.3', got {} bytes",
        decompressed.len()
    );
}

// --- Chunk lookup tests ---

#[test]
fn e2e_chunk_for_offset() {
    let toc = load_toc();

    // busybox is 824984 bytes - verify chunk lookup works at offset 0
    let chunk = toc
        .chunk_for_offset("bin/busybox", 0)
        .expect("chunk at offset 0");
    assert_eq!(chunk.name.trim_start_matches("./"), "bin/busybox");
}

// --- Prefetch region tests ---

#[test]
fn e2e_prefetch_landmark_position() {
    let toc = load_toc();

    // In eStargz, the prefetch landmark should appear after the prioritized files
    // and before the rest. Files before the landmark are in the prefetch region.
    let landmark_idx = toc
        .entries
        .iter()
        .position(|e| e.name.contains(".prefetch.landmark"))
        .expect("prefetch landmark must exist");

    // Landmark should not be the first entry (some files should be prefetched)
    assert!(
        landmark_idx > 0,
        "Prefetch landmark at index 0 - no prefetch region?"
    );

    // busybox and ld-musl should be in the prefetch region (before landmark)
    let busybox_idx = toc
        .entries
        .iter()
        .position(|e| e.name == "bin/busybox")
        .expect("busybox");
    let ld_idx = toc
        .entries
        .iter()
        .position(|e| e.name == "lib/ld-musl-x86_64.so.1")
        .expect("ld-musl");

    assert!(
        busybox_idx < landmark_idx,
        "busybox should be in prefetch region"
    );
    assert!(
        ld_idx < landmark_idx,
        "ld-musl should be in prefetch region"
    );
}

// --- Digest verification ---

#[test]
fn e2e_entries_have_digests() {
    let toc = load_toc();

    // Regular files should have digests
    let reg_files: Vec<&TocEntry> = toc.entries.iter().filter(|e| e.is_regular()).collect();
    let with_digest = reg_files.iter().filter(|e| !e.digest.is_empty()).count();

    // Most regular files should have SHA256 digests
    let ratio = with_digest as f64 / reg_files.len() as f64;
    assert!(
        ratio > 0.5,
        "Expected >50% of regular files to have digests, got {:.0}% ({}/{})",
        ratio * 100.0,
        with_digest,
        reg_files.len()
    );

    // Verify digest format
    for entry in &reg_files {
        if !entry.digest.is_empty() {
            assert!(
                entry.digest.starts_with("sha256:"),
                "Digest should be sha256:..., got: {}",
                entry.digest
            );
        }
    }
}
