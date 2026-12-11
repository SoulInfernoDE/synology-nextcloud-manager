#!/bin/sh
# Static programs for the three DSM processor families, into OUT_DIR.
set -eu
out=${1:-target/spk-bin}
mkdir -p "$out"
for pair in x86_64:x86_64-unknown-linux-musl aarch64:aarch64-unknown-linux-musl armv7:armv7-unknown-linux-musleabihf; do
  arch=${pair%%:*}
  triple=${pair#*:}
  cargo build --locked --release -p ncm-agent --target "$triple"
  cp "target/$triple/release/ncmanager" "$out/ncmanager-$arch"
done
ls -l "$out"
