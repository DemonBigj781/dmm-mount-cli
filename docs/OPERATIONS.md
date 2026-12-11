<!-- markdownlint-disable MD013 -->

# Operations

## Runtime behavior

Crimson Desert 2.06 stores record names in `.staticinfoheader` and places a
`staticInfoIndex` in each `.staticinfobody` record. The CLI performs the same
conversion used by DMM:

1. Parse and convert the named runtime pair to the parser's legacy layout.
2. Apply ordered Field-JSON intents.
3. Rebuild sequential table offsets when record sizes change.
4. Convert the legacy result back to the named runtime layout.
5. Validate every target before writing any table output.

## Safe deployment

1. Close DMM.
2. Create a same-filesystem staging copy of `bin64/dmm`.
3. Run the CLI against staging with modules in DMM load order.
4. Run it a second time and confirm the affected hashes remain unchanged.
5. Rename the live projection to a timestamped backup.
6. Rename staging to `bin64/dmm`.

Hard-linked staging copies are supported because changed files are replaced by
temporary-file renames rather than modified in place.

The CLI updates table body/header pairs, `mod_items.json`, and
`manual_mount.json`. It does not alter DMM's external `config.json`,
`mounted.json`, or mount history. A later normal DMM mount can replace the
manual projection.

## Upstream parser updates

Updating the `vendor/dmm-parser` submodule changes the parser consumed by the
next build; no CLI source copy or merge is required. Before installing that new
binary:

1. Build and run unit tests.
2. Apply it to a disposable staging projection.
3. Require zero skipped intents.
4. Reapply and require identical table hashes.
5. Install only when the target game and parser table schema match.

Do not replace a working 2.06 binary with a 2.07-built binary merely because
the latter compiles. The table layouts differ.

The temporary 2.06.01 deployment is built with
`scripts/build-2.06.01.sh`. The script fails closed unless the parser submodule
is pinned to `f6f1de31a9943dc8066f08ed48dc7b366c6e770d`.

Advance the parser only when intentionally validating a new game schema:

`git -C vendor/dmm-parser fetch origin && git -C vendor/dmm-parser checkout <verified-commit> && git add vendor/dmm-parser`
