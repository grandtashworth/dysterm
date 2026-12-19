#!/usr/bin/env bash
# Build the .deb and the .rpm into dist/. Needs cargo-deb and cargo-generate-rpm.
# The packages run on any glibc at least as new as the one they are built on, so
# releases are built in an old container: see .github/workflows/build.yml.
set -euo pipefail
cd "$(dirname "$0")/.."
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || date +%s)}
cargo build --release --locked
python3 packaging/notices.py > target/THIRD-PARTY.txt
mkdir -p dist
cargo deb --no-build --locked --output dist/
cargo generate-rpm --output dist/
(cd dist && sha256sum -- *.deb *.rpm > SHA256SUMS)
ls -l dist
