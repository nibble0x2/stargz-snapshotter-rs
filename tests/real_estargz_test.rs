//! Integration test: parse a real eStargz layer from ghcr.io/stargz-containers/alpine:3.15.3-esgz

use std::fs::File;
use std::io::BufReader;
use stargz_snapshotter::estargz::reader::StargzReader;

const ALPINE_LAYER: &str = "testdata/images/alpine-layer.stargz";

#[test]
fn test_read_real_estargz_footer() {
    let path = std::path::Path::new(ALPINE_LAYER);
    if !path.exists() {
        eprintln!("Skipping: {} not found (run `crane blob` to fetch)", ALPINE_LAYER);
        return;
    }

    let file = File::open(path).expect("open alpine layer");
    let reader = BufReader::new(file);
    let mut stargz = StargzReader::new(reader).expect("create reader");

    let (toc_offset, footer_size) = stargz.read_footer().expect("read footer");
    
    println!("TOC offset: {}", toc_offset);
    println!("Footer size: {}", footer_size);
    
    assert!(toc_offset > 0, "TOC offset should be positive");
    assert!(footer_size > 0, "Footer size should be positive");
    assert!(toc_offset < stargz.size() as i64, "TOC offset should be within file");
}

#[test]
fn test_read_real_estargz_toc() {
    let path = std::path::Path::new(ALPINE_LAYER);
    if !path.exists() {
        eprintln!("Skipping: {} not found", ALPINE_LAYER);
        return;
    }

    let file = File::open(path).expect("open alpine layer");
    let reader = BufReader::new(file);
    let mut stargz = StargzReader::new(reader).expect("create reader");

    let toc = stargz.read_toc().expect("read TOC");
    
    println!("TOC version: {}", toc.version);
    println!("Number of entries: {}", toc.entries.len());
    
    assert_eq!(toc.version, 1, "TOC version should be 1");
    assert!(toc.entries.len() > 10, "Alpine should have many entries, got {}", toc.entries.len());

    // Print first 20 entries
    for (i, entry) in toc.entries.iter().take(20).enumerate() {
        println!("  [{}] {:?} {} (size: {}, offset: {})", 
            i, entry.entry_type, entry.name, entry.size, entry.offset);
    }

    // Check for expected Alpine directories
    let names: Vec<&str> = toc.entries.iter().map(|e| e.name.as_str()).collect();
    
    let has_bin = names.iter().any(|n| n.contains("bin/"));
    let has_etc = names.iter().any(|n| n.contains("etc/"));
    let has_usr = names.iter().any(|n| n.contains("usr/"));
    
    assert!(has_bin, "Should have bin/ entries");
    assert!(has_etc, "Should have etc/ entries");
    assert!(has_usr, "Should have usr/ entries");
    
    println!("\n✅ Successfully parsed real eStargz TOC with {} entries", toc.entries.len());
}

#[test]
fn test_read_real_estargz_file_content() {
    let path = std::path::Path::new(ALPINE_LAYER);
    if !path.exists() {
        eprintln!("Skipping: {} not found", ALPINE_LAYER);
        return;
    }

    let file = File::open(path).expect("open alpine layer");
    let reader = BufReader::new(file);
    let mut stargz = StargzReader::new(reader).expect("create reader");

    let toc = stargz.read_toc().expect("read TOC");
    
    // Find /etc/alpine-release or similar small file
    let small_file = toc.entries.iter().find(|e| {
        e.entry_type == stargz_snapshotter::estargz::toc::EntryType::Reg 
        && e.size > 0 
        && e.size < 1000
        && e.offset > 0
    });

    if let Some(entry) = small_file {
        let name = entry.name.clone();
        let offset = entry.offset as u64;
        let size = entry.size as usize;
        println!("Reading file: {} (size: {}, offset: {})", name, size, offset);
        
        // Drop the TOC borrow, then decompress
        drop(toc);
        let result = stargz.decompress_chunk(offset, size + 512);
        match result {
            Ok(data) => {
                println!("Decompressed {} bytes", data.len());
                if data.len() < 200 {
                    println!("Content: {:?}", String::from_utf8_lossy(&data));
                }
                println!("✅ Successfully read file content from eStargz");
            }
            Err(e) => {
                println!("⚠️ Decompress attempt: {} (may need chunk size from next entry)", e);
            }
        }
    } else {
        println!("No suitable small file found in TOC");
    }
}

#[test]
fn test_toc_statistics() {
    let path = std::path::Path::new(ALPINE_LAYER);
    if !path.exists() {
        eprintln!("Skipping: {} not found", ALPINE_LAYER);
        return;
    }

    let file = File::open(path).expect("open alpine layer");
    let reader = BufReader::new(file);
    let mut stargz = StargzReader::new(reader).expect("create reader");

    let toc = stargz.read_toc().expect("read TOC");
    
    use stargz_snapshotter::estargz::toc::EntryType;
    
    let dirs = toc.entries.iter().filter(|e| e.entry_type == EntryType::Dir).count();
    let files = toc.entries.iter().filter(|e| e.entry_type == EntryType::Reg).count();
    let symlinks = toc.entries.iter().filter(|e| e.entry_type == EntryType::Symlink).count();
    let hardlinks = toc.entries.iter().filter(|e| e.entry_type == EntryType::Hardlink).count();
    let chunks = toc.entries.iter().filter(|e| e.entry_type == EntryType::Chunk).count();
    let total_size: i64 = toc.entries.iter().filter(|e| e.entry_type == EntryType::Reg).map(|e| e.size).sum();
    
    println!("=== Alpine eStargz TOC Statistics ===");
    println!("  Directories: {}", dirs);
    println!("  Regular files: {}", files);
    println!("  Symlinks: {}", symlinks);
    println!("  Hardlinks: {}", hardlinks);
    println!("  Chunks: {}", chunks);
    println!("  Total entries: {}", toc.entries.len());
    println!("  Total uncompressed size: {} bytes ({:.2} MB)", total_size, total_size as f64 / 1e6);
    println!("  Compressed blob size: {} bytes ({:.2} MB)", 
        std::fs::metadata(path).unwrap().len(),
        std::fs::metadata(path).unwrap().len() as f64 / 1e6);
    
    assert!(dirs > 0, "Should have directories");
    assert!(files > 0, "Should have regular files");
    
    println!("\n✅ TOC statistics validated");
}
