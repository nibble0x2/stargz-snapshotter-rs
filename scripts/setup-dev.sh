#!/bin/bash
# Development environment setup script
# Run: ./scripts/setup-dev.sh

set -e

echo "=== stargz-snapshotter-rs Development Setup ==="

# Check podman
if ! command -v podman &> /dev/null; then
    echo "Installing podman..."
    brew install podman
fi

# Start podman machine if not running
if ! podman machine list --format "{{.Running}}" 2>/dev/null | grep -q "true"; then
    echo "Starting podman machine..."
    if ! podman machine list --format "{{.Name}}" 2>/dev/null | grep -q "podman-machine-default"; then
        podman machine init --cpus 2 --memory 4096 --disk-size 50
    fi
    podman machine start
fi

echo "Podman ready: $(podman --version)"

# Create persistent registry storage
REGISTRY_DIR="$HOME/.stargz-dev/registry"
mkdir -p "$REGISTRY_DIR"

# Run registry with persistence
if ! podman ps --format "{{.Names}}" | grep -q "stargz-registry"; then
    echo "Starting local registry..."
    podman run -d \
        --name stargz-registry \
        --restart always \
        -p 5000:5000 \
        -v "$REGISTRY_DIR:/var/lib/registry:Z" \
        docker.io/registry:2
    echo "Registry running at localhost:5000"
else
    echo "Registry already running"
fi

# Install ctr-remote (stargz tools) if not present
if ! command -v ctr-remote &> /dev/null; then
    echo ""
    echo "To build stargz images, you need ctr-remote from containerd/stargz-snapshotter."
    echo "Option 1: Build from source"
    echo "  git clone https://github.com/containerd/stargz-snapshotter.git"
    echo "  cd stargz-snapshotter && make ctr-remote"
    echo ""
    echo "Option 2: Use nerdctl (includes estargz support)"
    echo "  brew install nerdctl"
fi

# Check if nerdctl is available
if command -v nerdctl &> /dev/null; then
    echo "nerdctl available: $(nerdctl --version)"
else
    echo ""
    echo "Installing nerdctl..."
    brew install nerdctl || echo "nerdctl install failed - install manually"
fi

echo ""
echo "=== Setup Complete ==="
echo ""
echo "Next steps:"
echo "1. Build a test stargz image:"
echo "   nerdctl pull alpine"
echo "   nerdctl image convert --estargz alpine localhost:5000/alpine:estargz"
echo "   nerdctl push --insecure-registry localhost:5000/alpine:estargz"
echo ""
echo "2. Or use ctr-remote:"
echo "   ctr-remote images optimize alpine localhost:5000/alpine:estargz"
echo ""
echo "3. Test our parser:"
echo "   cargo run -- inspect localhost:5000/alpine:estargz"
