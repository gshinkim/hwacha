#!/bin/sh
# Run Hwacha from source.
exec cargo run --release --manifest-path "$(dirname "$0")/../app/Cargo.toml" -- "$@"
