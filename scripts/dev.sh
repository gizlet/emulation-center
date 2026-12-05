#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
case ${1:-} in
    run) exec cargo run --locked --release ;;
    build) exec cargo build --locked --release ;;
    test) exec cargo test --locked --no-default-features ;;
    package)
        shift
        if [ "$#" -gt 1 ] || [ "${1:-aarch64-unknown-linux-gnu}" != aarch64-unknown-linux-gnu ]; then
            echo 'The Gizlet OS package target is aarch64-unknown-linux-gnu.' >&2
            exit 2
        fi
        exec ./scripts/package.sh ;;
    *) echo 'Usage: scripts/dev.sh run|build|test|package [aarch64-unknown-linux-gnu]' >&2; exit 2 ;;
esac
