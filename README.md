# stargz-snapshotter-rs

A Rust implementation of [stargz-snapshotter](https://github.com/containerd/stargz-snapshotter) for Podman.

## Overview

This project enables **lazy-pulling** of container images using the [eStargz](https://github.com/containerd/stargz-snapshotter/blob/main/docs/estargz.md) (extended Stargz) format. Instead of downloading an entire image before starting a container, only the necessary file chunks are fetched on-demand via HTTP range requests.

### Features

| Feature | Status |
|---------|--------|
| 📦 eStargz TOC parsing | ✅ Complete |
| 🌐 Registry client (auth, manifests) | ✅ Complete |
| 📥 HTTP range requests | ✅ Complete |
| 💾 Disk cache | ✅ Complete |
| 🧠 Memory cache (LRU) | ✅ Complete |
| 📖 Stargz reader (gzip, tar) | ✅ Complete |
| 🔌 FUSE filesystem | ⚠️ Stub (needs macFUSE) |
| 🐋 Podman integration | 🚧 Planned |

## Architecture

```
┌─────────────────────────────────────────────────────────┐
│                     Container Runtime                    │
│                        (Podman)                          │
└─────────────────────────┬───────────────────────────────┘
                          │
┌─────────────────────────▼───────────────────────────────┐
│                   stargz-snapshotter-rs                  │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────────┐  │
│  │ FUSE Layer  │  │   Cache     │  │  Remote Fetch   │  │
│  │             │◄─┤   Manager   │◄─┤  (HTTP Range)   │  │
│  └─────────────┘  └─────────────┘  └─────────────────┘  │
│  ┌─────────────────────────────────────────────────────┐│
│  │              eStargz TOC Parser                     ││
│  └─────────────────────────────────────────────────────┘│
└─────────────────────────────────────────────────────────┘
```

## Installation

### Prerequisites

```bash
# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# For FUSE support (optional)
# macOS:
brew install macfuse
# Then approve in System Settings → Privacy & Security

# Linux:
apt install libfuse-dev  # Debian/Ubuntu
dnf install fuse-devel   # Fedora
```

### Building

```bash
# Clone
git clone https://github.com/nibble0x2/stargz-snapshotter-rs.git
cd stargz-snapshotter-rs

# Build (without FUSE)
cargo build --release

# Build with FUSE support
cargo build --release --features fuse
```

## Usage

### Parse a TOC file

```bash
# Parse a local TOC JSON file
cargo run -- parse-toc testdata/sample-toc.json
```

Output:
```
Parsing TOC from: testdata/sample-toc.json

TOC Version: 1
Entries: 13

Directories: 5
Regular files: 5
Symlinks: 1
Chunks: 2
```

### Inspect a remote layer

```bash
# Inspect an eStargz layer from a registry
cargo run -- inspect ghcr.io/stargz-containers/alpine:esgz
```

## Library Usage

```rust
use stargz_snapshotter::{
    estargz::{Jtoc, StargzReader},
    cache::{DiskCache, CacheConfig},
    remote::{ImageReference, RegistryClient},
};

// Parse a TOC
let toc = Jtoc::from_json(toc_bytes)?;
println!("Found {} entries", toc.entries.len());

// Read from local stargz file
let file = File::open("layer.stargz")?;
let mut reader = StargzReader::new(file)?;
let toc = reader.read_toc()?;

// Use the cache
let cache = DiskCache::new(CacheConfig::with_root("/tmp/stargz-cache"))?;
cache.put("sha256:abc123", &chunk_data)?;
let data = cache.get("sha256:abc123")?;
```

## Project Structure

```
src/
├── main.rs           # CLI entry point
├── estargz/
│   ├── mod.rs
│   ├── toc.rs        # TOC/entry parsing
│   └── reader.rs     # Stargz file reader
├── cache/
│   ├── mod.rs
│   ├── store.rs      # Disk cache
│   └── memory.rs     # LRU memory cache
├── fuse/
│   ├── mod.rs
│   ├── stub.rs       # Stub when FUSE unavailable
│   └── filesystem.rs # FUSE implementation
└── remote/
    ├── mod.rs
    ├── client.rs     # HTTP blob client
    └── registry.rs   # Registry auth/manifests
```

## Testing

```bash
cargo test
```

Currently: **17 tests passing**

## References

- [containerd/stargz-snapshotter](https://github.com/containerd/stargz-snapshotter)
- [eStargz: Standard-Compatible Extensions](https://github.com/containerd/stargz-snapshotter/blob/main/docs/estargz.md)
- [Google CRFS (Container Registry Filesystem)](https://github.com/google/crfs)
- [Slacker: Fast Distribution with Lazy Docker Containers (FAST 2016)](https://www.usenix.org/conference/fast16/technical-sessions/presentation/harter)

## License

Apache-2.0, same as the original stargz-snapshotter project.
