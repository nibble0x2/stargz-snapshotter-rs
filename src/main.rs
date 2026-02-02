//! stargz-snapshotter-rs
//!
//! A Rust implementation of stargz-snapshotter for Podman.
//! Enables lazy-pulling of container images using the eStargz format.

mod cache;
mod estargz;
// mod fuse; // Requires macFUSE: brew install macfuse
mod remote;

use clap::{Parser, Subcommand};

use crate::estargz::{Jtoc, parse_footer, FOOTER_SIZE};
use crate::remote::{ImageReference, RegistryClient};

#[derive(Parser)]
#[command(name = "stargz-snapshotter")]
#[command(about = "Rust implementation of stargz-snapshotter for Podman", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Inspect an eStargz layer from a registry
    Inspect {
        /// Image reference (e.g., "ghcr.io/stargz-containers/alpine:esgz")
        image: String,
        
        /// Layer index to inspect (0-based)
        #[arg(short, long, default_value = "0")]
        layer: usize,
    },
    
    /// List files in an eStargz layer
    Ls {
        /// Image reference
        image: String,
        
        /// Layer index (0-based)
        #[arg(short, long, default_value = "0")]
        layer: usize,
        
        /// Show all details
        #[arg(short = 'l', long)]
        long: bool,
    },
    
    /// Parse a local TOC JSON file
    ParseToc {
        /// Path to TOC JSON file
        file: String,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Inspect { image, layer } => {
            inspect_layer(&image, layer).await?;
        }
        Commands::Ls { image, layer, long } => {
            list_files(&image, layer, long).await?;
        }
        Commands::ParseToc { file } => {
            parse_local_toc(&file)?;
        }
    }

    Ok(())
}

async fn inspect_layer(image: &str, layer_idx: usize) -> anyhow::Result<()> {
    println!("Inspecting layer {} of {}", layer_idx, image);
    println!();

    // Parse image reference
    let image_ref = ImageReference::parse(image)?;
    println!("Registry: {}", image_ref.registry);
    println!("Repository: {}", image_ref.repository);
    println!("Reference: {}", image_ref.reference);
    println!();

    // Create registry client and authenticate
    let mut client = RegistryClient::new();
    println!("Authenticating...");
    client.authenticate(&image_ref).await?;
    println!("Authentication successful");
    println!();

    // Fetch manifest
    println!("Fetching manifest...");
    let manifest = client.fetch_manifest(&image_ref).await?;
    
    // Get layer digests
    let digests = RegistryClient::get_layer_digests(&manifest);
    println!("Found {} layers", digests.len());
    
    if layer_idx >= digests.len() {
        anyhow::bail!("Layer index {} out of range (max: {})", layer_idx, digests.len() - 1);
    }

    let digest = &digests[layer_idx];
    println!("Layer {}: {}", layer_idx, digest);
    println!();

    // Create blob client
    let mut blob_client = client.blob_client(&image_ref, digest);
    
    // Probe blob
    println!("Probing blob...");
    let info = blob_client.probe().await?;
    println!("Size: {} bytes", info.size.unwrap_or(0));
    println!("Supports range requests: {}", info.supports_range);
    println!();

    if !info.supports_range {
        anyhow::bail!("Registry does not support range requests");
    }

    // Fetch footer to find TOC offset
    println!("Fetching footer...");
    let footer = blob_client.fetch_tail(FOOTER_SIZE as u64 * 2).await?;
    
    let (toc_offset, footer_size) = parse_footer(&footer)?;
    println!("TOC offset: {}", toc_offset);
    println!("Footer size: {}", footer_size);
    println!();

    // Fetch TOC
    let blob_size = info.size.ok_or_else(|| anyhow::anyhow!("Unknown blob size"))?;
    let toc_size = blob_size as i64 - toc_offset - footer_size;
    println!("TOC size: {} bytes", toc_size);
    
    println!("Fetching TOC...");
    let toc_data = blob_client.fetch_range(toc_offset as u64..(toc_offset + toc_size) as u64).await?;
    
    // Decompress TOC (it's gzip compressed containing tar with stargz.index.json)
    // For now, let's try to parse it directly in case it's already decompressed
    // A full implementation would handle the gzip + tar wrapping
    
    println!("TOC fetched ({} bytes)", toc_data.len());
    println!();
    println!("Note: Full TOC parsing from compressed stream not yet implemented.");
    println!("Use 'parse-toc' command with an extracted TOC JSON file.");

    Ok(())
}

async fn list_files(image: &str, layer_idx: usize, _long: bool) -> anyhow::Result<()> {
    println!("Listing files in layer {} of {}", layer_idx, image);
    println!();
    println!("Note: This requires TOC extraction which is not yet fully implemented.");
    println!("Use 'parse-toc' command with an extracted TOC JSON file for now.");
    
    // TODO: Implement full layer inspection with decompression
    Ok(())
}

fn parse_local_toc(file: &str) -> anyhow::Result<()> {
    println!("Parsing TOC from: {}", file);
    println!();

    let data = std::fs::read(file)?;
    let toc = Jtoc::from_json(&data)?;

    println!("TOC Version: {}", toc.version);
    println!("Entries: {}", toc.entries.len());
    println!();

    // Count by type
    let mut dirs = 0;
    let mut files = 0;
    let mut symlinks = 0;
    let mut chunks = 0;
    let mut other = 0;

    for entry in &toc.entries {
        match entry.entry_type {
            estargz::EntryType::Dir => dirs += 1,
            estargz::EntryType::Reg => files += 1,
            estargz::EntryType::Symlink => symlinks += 1,
            estargz::EntryType::Chunk => chunks += 1,
            _ => other += 1,
        }
    }

    println!("Directories: {}", dirs);
    println!("Regular files: {}", files);
    println!("Symlinks: {}", symlinks);
    println!("Chunks: {}", chunks);
    if other > 0 {
        println!("Other: {}", other);
    }
    println!();

    // List first 20 entries
    println!("First 20 entries:");
    println!("{:-<80}", "");
    for entry in toc.entries.iter().take(20) {
        let type_char = match entry.entry_type {
            estargz::EntryType::Dir => 'd',
            estargz::EntryType::Reg => '-',
            estargz::EntryType::Symlink => 'l',
            estargz::EntryType::Hardlink => 'h',
            estargz::EntryType::Chunk => 'c',
            _ => '?',
        };
        
        if entry.entry_type == estargz::EntryType::Symlink {
            println!("{} {} -> {}", type_char, entry.name, entry.link_name);
        } else if entry.size > 0 {
            println!("{} {} ({} bytes)", type_char, entry.name, entry.size);
        } else {
            println!("{} {}", type_char, entry.name);
        }
    }

    if toc.entries.len() > 20 {
        println!("... and {} more entries", toc.entries.len() - 20);
    }

    Ok(())
}
