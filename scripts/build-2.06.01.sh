#!/usr/bin/env sh
set -eu

root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
parser="$root/vendor/dmm-parser"
expected_revision=f6f1de31a9943dc8066f08ed48dc7b366c6e770d
actual_revision=$(git -C "$parser" rev-parse HEAD)

if [ "$actual_revision" != "$expected_revision" ]; then
	printf '%s\n' \
		"refusing 2.06.01 build: parser is $actual_revision, expected $expected_revision" >&2
	exit 1
fi

source_sha=$(sha256sum "$root/src/main.rs" | awk '{print $1}')
target="$root/target/2.06.01"
dist="$root/dist/2.06.01"
binary="$dist/dmm-mount-2.06.01"

mkdir -p "$dist"
DMM_PARSER_GIT_REV="$actual_revision" \
	DMM_MOUNT_SOURCE_SHA256="$source_sha" \
	CARGO_TARGET_DIR="$target" \
	CARGO_BUILD_JOBS=1 \
	cargo build --manifest-path "$root/Cargo.toml" --release --locked -j1

install -m 0755 "$target/release/dmm-mount-cli" "$binary"
binary_sha=$(sha256sum "$binary" | awk '{print $1}')

cat >"$dist/provenance.json" <<EOF
{
  "artifact": "dmm-mount-2.06.01",
  "target_schema": "Crimson Desert 2.06.00/2.06.01",
  "parser_revision": "$actual_revision",
  "mount_cli_source_sha256": "$source_sha",
  "binary_sha256": "$binary_sha"
}
EOF

printf '%s\n' "$binary"
printf '%s\n' "$dist/provenance.json"
