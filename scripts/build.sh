#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build --remap-path-prefix=$PWD=mac-taskline"
host=$(rustc -vV | sed -n "s@^host: @@p")
cargo build --target "$host" --release --locked -j 3
if [[ ${1:-} == universal ]]; then
    case $(uname -m) in
        arm64) other=x86_64-apple-darwin ;;
        x86_64) other=aarch64-apple-darwin ;;
        *) echo 'Unsupported host architecture' >&2; exit 1 ;;
    esac
    cargo build --release --locked --target "$other" -j 3
fi
exec scripts/package.sh "$host" "${other:-}"
