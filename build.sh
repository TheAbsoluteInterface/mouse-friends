#!/usr/bin/env bash
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
cd "$root"
# Build only; do not touch either desktop service or any installed files.
cargo build --locked --release --workspace --exclude mouse-friends-portable --target-dir "$root/target" "$@"
cmake -S crates/mouse-friends-kwin/bindings -B target/kwin-bindings -U VULKAN_INCLUDE_DIR -U Vulkan_INCLUDE_DIR -DCMAKE_BUILD_TYPE=Release
cmake --build target/kwin-bindings --parallel 4
