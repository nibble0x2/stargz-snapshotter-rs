# stargz-snapshotter-rs

A Rust implementation of [stargz-snapshotter](https://github.com/containerd/stargz-snapshotter) for Podman.

## Overview

This project enables **lazy-pulling** of container images using the [eStargz](https://github.com/containerd/stargz-snapshotter/blob/main/docs/estargz.md) (extended Stargz) format. Instead of downloading an entire image before starting a container, only the necessary file chunks are fetched on-demand via HTTP range requests.

### Key Features (Planned)

- 📦 **eStargz format support** - Parse and serve stargz/estargz layers
- 🚀 **Lazy pulling** - Fetch file contents on-demand via FUSE
- 💾 **Local caching** - Cache fetched chunks to disk
- 🔌 **Podman integration** - Work as an additional image store for Podman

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

## Building

```bash
cargo build --release
```

## Status

🚧 **Early development** - Not yet functional.

## License

Apache-2.0, same as the original stargz-snapshotter project.

## References

- [containerd/stargz-snapshotter](https://github.com/containerd/stargz-snapshotter)
- [eStargz: Standard-Compatible Extensions](https://github.com/containerd/stargz-snapshotter/blob/main/docs/estargz.md)
- [CRFS (Container Registry Filesystem)](https://github.com/google/crfs)
- [Stargz format by CRFS](https://github.com/google/crfs/blob/master/README.md#stargz)
