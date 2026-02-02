# Podman Integration Design

## Overview

Integrating lazy-pulling with Podman requires understanding how Podman handles container images. Unlike containerd (which uses snapshotters), Podman uses the `containers/storage` library with graph drivers.

## Integration Approaches

### Approach 1: Additional Image Store (Recommended)

Podman supports `additionalImageStores` in `/etc/containers/storage.conf`. We can:

1. Run stargz-snapshotter-rs as a daemon
2. Expose layers via FUSE at a known path (e.g., `/var/lib/stargz/layers`)
3. Configure Podman to use this as an additional image store

**Pros:** Non-invasive, works with existing Podman
**Cons:** Still need FUSE, overlay driver complexity

### Approach 2: Proxy/OCI Hook

Create an OCI runtime hook that:
1. Intercepts container creation
2. Fetches required layers on-demand
3. Presents them to the container

**Pros:** Works at OCI layer, runtime-agnostic
**Cons:** Complex, timing issues

### Approach 3: Storage Driver Plugin

Implement a custom storage driver for containers/storage:
1. Write a Go package implementing the driver interface
2. Have it call out to our Rust daemon for layer access

**Pros:** Proper integration
**Cons:** Requires Go wrapper, containers/storage changes

## Recommended Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                         Podman                               │
│                    (unmodified)                              │
└─────────────────────┬────────────────────────────────────────┘
                      │ Uses additionalImageStores
┌─────────────────────▼────────────────────────────────────────┐
│              /var/lib/stargz/layers                          │
│                   (FUSE mount)                               │
└─────────────────────┬────────────────────────────────────────┘
                      │
┌─────────────────────▼────────────────────────────────────────┐
│                stargz-snapshotter-rs                         │
│  ┌─────────────────────────────────────────────────────────┐ │
│  │                 Layer Manager                           │ │
│  │  - Tracks which layers are mounted                      │ │
│  │  - Handles layer lifecycle                              │ │
│  └─────────────────────────────────────────────────────────┘ │
│  ┌─────────────────────────────────────────────────────────┐ │
│  │                 FUSE Daemon                              │ │
│  │  - Serves file requests                                  │ │
│  │  - Fetches chunks on-demand                              │ │
│  └─────────────────────────────────────────────────────────┘ │
│  ┌─────────────────────────────────────────────────────────┐ │
│  │                 Cache + Registry Client                  │ │
│  │  - HTTP range requests                                   │ │
│  │  - Local chunk cache                                     │ │
│  └─────────────────────────────────────────────────────────┘ │
└─────────────────────────────────────────────────────────────┘
```

## Implementation Steps

### Phase 1: Daemon Mode (Current Target)

1. ✅ Core library (TOC parsing, cache, registry client)
2. ✅ FUSE filesystem (feature-gated)
3. ⬜ Daemon with gRPC/HTTP API
4. ⬜ Layer lifecycle management
5. ⬜ Systemd service file

### Phase 2: Podman Integration

1. ⬜ Storage directory structure compatible with containers/storage
2. ⬜ Image metadata generation (manifest, config)
3. ⬜ Documentation for additionalImageStores setup
4. ⬜ Integration tests with Podman

### Phase 3: Advanced Features

1. ⬜ Prefetch scheduling
2. ⬜ P2P distribution
3. ⬜ Metrics and monitoring
4. ⬜ Multi-registry support

## Configuration

### stargz-snapshotter-rs config (TOML)

```toml
[daemon]
socket = "/run/stargz-snapshotter/snapshotter.sock"
root = "/var/lib/stargz"
log_level = "info"

[fuse]
mount_point = "/var/lib/stargz/layers"
allow_other = true

[cache]
root = "/var/lib/stargz/cache"
max_size = "10G"
memory_size = "256M"

[registry]
# Registry-specific configs
[registry."docker.io"]
mirrors = ["mirror.gcr.io"]

[registry."ghcr.io"]
# Uses default settings
```

### Podman storage.conf

```toml
[storage]
driver = "overlay"
additionalImageStores = ["/var/lib/stargz/layers"]

[storage.options.overlay]
mount_program = "/usr/bin/fuse-overlayfs"
```

## API Design

### gRPC Service (for containerd compatibility)

```protobuf
service Snapshotter {
  rpc Prepare(PrepareRequest) returns (PrepareResponse);
  rpc View(ViewRequest) returns (ViewResponse);
  rpc Mounts(MountsRequest) returns (MountsResponse);
  rpc Commit(CommitRequest) returns (CommitResponse);
  rpc Remove(RemoveRequest) returns (RemoveResponse);
  rpc Stat(StatRequest) returns (StatResponse);
  rpc List(ListRequest) returns (stream ListResponse);
}
```

### HTTP API (for simpler clients)

```
GET  /v1/layers                 # List layers
POST /v1/layers                 # Prepare layer
GET  /v1/layers/{digest}        # Get layer info
DELETE /v1/layers/{digest}      # Remove layer
GET  /v1/layers/{digest}/mount  # Get mount path
GET  /v1/health                 # Health check
GET  /v1/metrics                # Prometheus metrics
```

## References

- [containers/storage](https://github.com/containers/storage)
- [Podman additionalImageStores](https://github.com/containers/podman/blob/main/docs/tutorials/rootless_tutorial.md)
- [nydus-snapshotter](https://github.com/containerd/nydus-snapshotter)
- [stargz-snapshotter](https://github.com/containerd/stargz-snapshotter)
