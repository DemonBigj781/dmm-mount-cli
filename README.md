<!-- markdownlint-disable MD013 -->

# DMM Mount CLI

Standalone Linux CLI for applying Field-JSON v3 table modules to an existing
Definitive Mod Manager runtime projection.

This project keeps `dmm-parser` in `vendor/dmm-parser` as a Git submodule. The
parser can update from upstream without overwriting or requiring manual
reintegration of this CLI.

## Dependency model

`Cargo.toml` consumes `vendor/dmm-parser` as a path dependency. The parser's
public Rust API remains the source of truth for table parsing, intent handling,
2.06 named-index conversion, and serialization.

The parser checkout must match the target game's table schema. The currently
deployed binary was built from parser revision
`f6f1de31a9943dc8066f08ed48dc7b366c6e770d` for Crimson Desert 2.06. Current
upstream 2.07 source compiles this CLI but cannot parse the installed 2.06 item
table, so updating the parser checkout requires a staged compatibility test.

Initialize dependencies after cloning:

`git submodule update --init --recursive`

## Build and test

Use one local compiler worker:

`DMM_PARSER_GIT_REV=$(git -C vendor/dmm-parser rev-parse HEAD) DMM_MOUNT_SOURCE_SHA256=$(sha256sum src/main.rs | awk '{print $1}') CARGO_BUILD_JOBS=1 cargo test --release -j1`

Build the release executable:

`DMM_PARSER_GIT_REV=$(git -C vendor/dmm-parser rev-parse HEAD) DMM_MOUNT_SOURCE_SHA256=$(sha256sum src/main.rs | awk '{print $1}') CARGO_BUILD_JOBS=1 cargo build --release -j1`

The resulting binary is `target/release/dmm-mount-cli`.

For the temporary Crimson Desert 2.06.01 deployment, use the guarded versioned
builder:

`scripts/build-2.06.01.sh`

It refuses to build unless the parser submodule is exactly the verified 2.06
revision and writes `dist/2.06.01/dmm-mount-2.06.01` with a provenance file.

## Usage

`dmm-mount-cli --projection /path/to/bin64/dmm.stage --mod /path/to/first.field.json --mod /path/to/second.field.json`

Always operate on a staging projection. See `docs/OPERATIONS.md` for the safe
deployment and rollback procedure.
