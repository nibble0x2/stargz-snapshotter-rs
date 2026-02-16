//! Integration tests against real eStargz images from ghcr.io/stargz-containers

use std::fs::File;
use std::path::Path;

use stargz_snapshotter::estargz::reader::StargzReader;
use stargz_snapshotter::estargz::toc::EntryType;

#[test]
fn test_parse_real_alpine_esgz() {
    let path = Path::new("testdata/images/alpine-layer.esgz");
    if !path.exists() {
        eprintln!("Skipping: testdata/images/alpine-layer.esgz not found");
        return;
    }

    let file = File::open(path).expect("Failed to open alpine esgz");
    let size = file.metadata().unwrap().len();
    println!("Alpine eStargz layer size: {} bytes ({:.2} MB)", size, size as f64 / 1024.0 / 1024.0);

    let mut reader = StargzReader::new(file).expect("Failed to create reader");
    
    // Read footer
    let (toc_offset, footer_size) = reader.read_footer().expect("Failed to read footer");
    println!("TOC offset: {}", toc_offset);
    println!("Footer size: {}", footer_size);
    assert!(toc_offset > 0, "TOC offset should be positive");

    // Read and parse TOC
    let toc = reader.read_toc().expect("Failed to read TOC");
    println!("TOC version: {}", toc.version);
    println!("Number of entries: {}", toc.entries.len());
    
    assert_eq!(toc.version, 1, "TOC version should be 1");
    assert!(!toc.entries.is_empty(), "TOC should have entries");

    // Print first 20 entries
    println!("\nFirst 20 TOC entries:");
    for (i, entry) in toc.entries.iter().take(20).enumerate() {
        println!(
            "  [{:3}] {:?} {:>10} {}",
            i,
            entry.entry_type,
            entry.size,
            entry.name
        );
    }

    // Count entry types
    let mut dirs = 0;
    let mut files = 0;
    let mut symlinks = 0;
    let mut other = 0;
    for e in &toc.entries {
        match e.entry_type {
            EntryType::Dir => dirs += 1,
            EntryType::Reg => files += 1,
            EntryType::Symlink => symlinks += 1,
            _ => other += 1,
        }
    }
    println!("\nEntry summary:");
    println!("  Directories: {}", dirs);
    println!("  Regular files: {}", files);
    println!("  Symlinks: {}", symlinks);
    println!("  Other: {}", other);
    println!("  Total: {}", toc.entries.len());

    // Verify we can find common alpine files
    let has_etc = toc.entries.iter().any(|e| e.name == "etc/" || e.name == "etc");
    let has_bin = toc.entries.iter().any(|e| e.name == "bin/" || e.name == "bin");
    println!("\nKey directories present:");
    println!("  /etc: {}", has_etc);
    println!("  /bin: {}", has_bin);
    
    assert!(dirs > 0, "Should have directories");
    assert!(files > 0, "Should have regular files");
}
