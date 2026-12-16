#!/usr/bin/env sh
set -eu
if [ ! -x target/release/kai ]; then
  cargo build --release --bin kai
fi
exec target/release/kai "$@"
