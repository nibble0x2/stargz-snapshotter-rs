//! Integration tests using real eStargz images from ghcr.io/stargz-containers

use std::fs::File;
use std::path::PathBuf;

use stargz_snapshotter::estargz::reader::StargzReader;

fn testdata_path(name: &str) -> PathBuf {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("testdata");
    path.push("images");
    path.push(name);
    path
}

#[test]
fn test_read_real_alpine_esgz_layer() {
    let path = testdata_path("alpine-layer.tar.gz");
    if !path.exists() {
        eprintln!("Skipping: {} not found (run with local registry)", path.display());
        return;
    }

    let file = File::open(&path).expect("open alpine layer");
    let file_size = file.metadata().unwrap().len();
    println!("Alpine eStargz layer: {} bytes", file_size);

    let mut reader = StargzReader::new(file).expect("create reader");
    assert_eq!(reader.size(), file_size);

    // Read footer
    let (toc_offset, footer_size) = reader.read_footer().expect("read footer");
    println!("TOC offset: {}, footer size: {}", toc_offset, footer_size);
    assert!(toc_offset > 0, "TOC offset should be positive");
    assert!(toc_offset < file_size as i64, "TOC offset should be within file");

    // Read and parse TOC
    let toc = reader.read_toc().expect("read TOC");
    println!("TOC version: {}", toc.version);
    println!("TOC entries: {}", toc.entries.len());

    assert_eq!(toc.version, 1);
    assert!(!toc.entries.is_empty(), "TOC should have entries");

    // Print first few entries
    for (i, entry) in toc.entries.iter().take(10).enumerate() {
        println!(
            "  [{}] name={:?} type={:?} size={}",
            i, entry.name, entry.entry_type, entry.size
        );
    }

    // Verify we can find typical alpine files
    let has_etc = toc.entries.iter().any(|e| e.name.starts_with("etc/"));
    let has_bin = toc.entries.iter().any(|e| e.name.starts_with("bin/") || e.name.starts_with("usr/bin/"));
    println!("Has etc/: {}, Has bin/: {}", has_etc, has_bin);
    assert!(has_etc, "Alpine should have etc/ entries");
    assert!(has_bin, "Alpine should have bin/ entries");
}

#[test]
fn test_read_alpine_esgz_from_oci_dir() {
    let oci_dir = testdata_path("alpine-esgz-oci");
    if !oci_dir.exists() {
        eprintln!("Skipping: {} not found", oci_dir.display());
        return;
    }

    // Read OCI layout - find the layer blob
    let index_path = oci_dir.join("index.json");
    if !index_path.exists() {
        eprintln!("Skipping: no index.json in OCI dir");
        return;
    }

    let index_data = std::fs::read_to_string(&index_path).unwrap();
    println!("OCI index: {}", index_data);

    // Parse to find manifest, then layer digests
    let index: serde_json::Value = serde_json::from_str(&index_data).unwrap();
    let manifests = index["manifests"].as_array().unwrap();
    let manifest_digest = manifests[0]["digest"].as_str().unwrap();
    println!("Manifest digest: {}", manifest_digest);

    // Read manifest
    let digest_path = manifest_digest.replace("sha256:", "sha256/");
    let manifest_path = oci_dir.join("blobs").join(&digest_path);
    let manifest_data = std::fs::read_to_string(&manifest_path).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&manifest_data).unwrap();

    let layers = manifest["layers"].as_array().unwrap();
    println!("Found {} layers", layers.len());

    for (i, layer) in layers.iter().enumerate() {
        let digest = layer["digest"].as_str().unwrap();
        let layer_path_str = digest.replace("sha256:", "sha256/");
        let layer_path = oci_dir.join("blobs").join(&layer_path_str);

        if !layer_path.exists() {
            println!("Layer {} blob not found at {}", i, layer_path.display());
            continue;
        }

        println!("\nLayer {}: {} ({} bytes)", i, digest, layer_path.metadata().unwrap().len());

        let file = File::open(&layer_path).unwrap();
        let mut reader = StargzReader::new(file).expect("create reader for layer");

        match reader.read_footer() {
            Ok((toc_offset, footer_size)) => {
                println!("  TOC offset: {}, footer: {}", toc_offset, footer_size);
                match reader.read_toc() {
                    Ok(toc) => {
                        println!("  TOC v{} with {} entries", toc.version, toc.entries.len());
                    }
                    Err(e) => println!("  TOC parse error: {}", e),
                }
            }
            Err(e) => println!("  Footer error: {} (may not be eStargz)", e),
        }
    }
}
