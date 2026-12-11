# Project Handoff

Last verified: 2026-12-11.

## Purpose

This is the standalone sidecar for manual DMM runtime mounting. It tracks
upstream `dmm-parser` as a pinned Git submodule and does not modify its source.

## Project boundary

- CLI implementation: `src/main.rs`
- Parser dependency: Git submodule `vendor/dmm-parser`
- Operations guide: `docs/OPERATIONS.md`
- Installed executable: `/var/home/jack/bin/dmm-mount`

## Verified compatibility

- Parser revision: `f6f1de31a9943dc8066f08ed48dc7b366c6e770d`
- Target schema: Crimson Desert 2.06.00/2.06.01
- Real projection: 138 item intents applied, comprising 133 base and 5 DLC
  intents, with no skips.
- Idempotence: a second application produced identical table hashes.

Upstream parser revision `809d8303b97d89ecb6691229475cdc18e348bb11`
compiles the CLI but fails safely against the installed 2.06 item table because
it contains the 2.07 item schema.

## Build constraint

All local Cargo commands must use exactly one compiler worker through
`CARGO_BUILD_JOBS=1` and `-j1` where supported.

## Safety boundary

Never patch the live projection directly during development. Use staging and
preserve a timestamped complete backup before swapping directories. Game launch
and gameplay verification are operator-run tasks.
