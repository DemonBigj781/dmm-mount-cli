// SPDX-License-Identifier: LicenseRef-CDMTL-1.0
// Copyright (c) 2026 RicePaddySoftware. All Rights Reserved.
// Licensed under CDMTL v1.0 - see LICENSE.txt
// https://github.com/exodiaprivate-eng/dmm-parser
//
// Reading this file (directly or via AI/agent) constitutes acceptance
// of CDMTL v1.0 §4.9 (No Competing Implementation) and §4.10
// (AI-Mediated Access). CMI removal violates 17 U.S.C. §1202.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use dmm_parser::binary::named_index;
use dmm_parser::binary::pabgh::{Pabgh, PabghEntry};
use dmm_parser::dispatch::apply_intents_to_table_body;
use dmm_parser::intents::{ApplyStatus, Intent, IntentDoc};
use dmm_parser::tracked::parse_table_tracked;
use serde_json::{Map, Value, json};

const BODY_ROOT: &str = "files/gamedata/binarystaticinfo__/bin";

#[derive(Debug)]
struct Args {
    projection: PathBuf,
    mods: Vec<PathBuf>,
}

#[derive(Debug)]
struct SourcedIntent {
    intent: Intent,
    mod_title: String,
    mod_path: PathBuf,
}

#[derive(Debug)]
struct TargetPaths {
    table_name: String,
    body: PathBuf,
    header: PathBuf,
}

#[derive(Debug)]
struct PreparedTarget {
    target: String,
    paths: TargetPaths,
    body_bytes_before: usize,
    body: Vec<u8>,
    header: Vec<u8>,
    intents_applied: usize,
    named_runtime_layout: bool,
}

fn usage() -> &'static str {
    "usage: dmm_mount --projection PATH --mod FIELD_JSON [--mod FIELD_JSON ...]"
}

fn parse_args() -> io::Result<Args> {
    let mut projection = None;
    let mut mods = Vec::new();
    let mut args = env::args_os().skip(1);

    while let Some(arg) = args.next() {
        match arg.to_string_lossy().as_ref() {
            "--projection" => {
                projection =
                    Some(PathBuf::from(args.next().ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, usage())
                    })?));
            }
            "--mod" => {
                mods.push(PathBuf::from(args.next().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, usage())
                })?));
            }
            "--help" | "-h" => {
                println!("{}", usage());
                std::process::exit(0);
            }
            other => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("unknown argument '{other}'\n{}", usage()),
                ));
            }
        }
    }

    let projection =
        projection.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, usage()))?;
    if mods.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, usage()));
    }
    Ok(Args { projection, mods })
}

fn target_paths(projection: &Path, target: &str) -> io::Result<TargetPaths> {
    let normalized = target.replace('\\', "/");
    let file_name = normalized.rsplit('/').next().unwrap_or(&normalized);
    let stem = file_name.strip_suffix(".pabgb").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("unsupported runtime target '{target}': expected a .pabgb table"),
        )
    })?;
    if stem.is_empty() || stem.contains("..") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("unsafe runtime target '{target}'"),
        ));
    }

    let root = projection.join(BODY_ROOT);
    let table_name = stem.strip_suffix(".dlc_01").unwrap_or(stem).to_string();
    Ok(TargetPaths {
        table_name,
        body: root.join(format!("{stem}.staticinfobody")),
        header: root.join(format!("{stem}.staticinfoheader")),
    })
}

fn read_docs(mod_paths: &[PathBuf]) -> io::Result<BTreeMap<String, Vec<SourcedIntent>>> {
    let mut by_target: BTreeMap<String, Vec<SourcedIntent>> = BTreeMap::new();
    for path in mod_paths {
        let bytes = fs::read(path)?;
        let doc = IntentDoc::from_slice(&bytes)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        if !doc.is_field_json_v3() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} is not an active Field-JSON v3 document", path.display()),
            ));
        }
        let title = doc.modinfo.title.clone().unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
        for (target, intents) in doc.flatten_targets() {
            let entries = by_target.entry(target).or_default();
            entries.extend(intents.into_iter().map(|intent| SourcedIntent {
                intent,
                mod_title: title.clone(),
                mod_path: path.clone(),
            }));
        }
    }
    Ok(by_target)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} has no parent", path.display()),
        )
    })?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = parent.join(format!(".{name}.dmm-mount.tmp"));
    fs::write(&temp, bytes)?;
    fs::rename(&temp, path).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}

fn load_mod_items(projection: &Path) -> io::Result<Map<String, Value>> {
    let path = projection.join("mod_items.json");
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<Value>(&bytes)
            .map_err(|e| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{}: {e}", path.display()),
                )
            })?
            .as_object()
            .cloned()
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "mod_items.json is not an object",
                )
            }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(e),
    }
}

fn rebuild_sequential_header(
    table_name: &str,
    body: &[u8],
    original_header: &[u8],
) -> io::Result<Vec<u8>> {
    let original = Pabgh::parse(original_header)?;
    let records = parse_table_tracked(table_name, body, None)?;
    let entries = records
        .into_iter()
        .map(|record| {
            let key = record.key().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("table '{table_name}' record has no numeric key"),
                )
            })?;
            let key = u32::try_from(key).map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("table '{table_name}' key {key} does not fit u32"),
                )
            })?;
            let offset = u32::try_from(record.record_start).map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("table '{table_name}' body offset does not fit u32"),
                )
            })?;
            Ok(PabghEntry {
                key,
                offset,
                extra_bytes: Vec::new(),
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    Pabgh {
        format: original.format,
        entries,
    }
    .to_bytes()
}

fn main() -> io::Result<()> {
    let args = parse_args()?;
    let manifest = args.projection.join("manifest.tsv");
    if !manifest.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "{} is not a DMM runtime projection (manifest.tsv missing)",
                args.projection.display()
            ),
        ));
    }

    let targets = read_docs(&args.mods)?;
    let mut mod_items = load_mod_items(&args.projection)?;
    let mut report_targets = Vec::new();
    let mut prepared_targets = Vec::new();
    let mut applied_mods = BTreeSet::new();

    for (target, sourced) in targets {
        let paths = target_paths(&args.projection, &target)?;
        let body = fs::read(&paths.body)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", paths.body.display())))?;
        let header = match fs::read(&paths.header) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let intents: Vec<Intent> = sourced.iter().map(|entry| entry.intent.clone()).collect();
        let named_layout = header
            .as_deref()
            .and_then(|header| named_index::NamedIndex::parse(header, &body));
        let (input_header, input_body, sidecar) = if named_layout.is_some() {
            let (legacy_header, legacy_body, sidecar) =
                named_index::to_legacy(header.as_deref().unwrap(), &body)?;
            (Some(legacy_header), legacy_body, Some(sidecar))
        } else {
            (header.clone(), body.clone(), None)
        };
        let (legacy_body, mut legacy_header, outcomes) = apply_intents_to_table_body(
            &paths.table_name,
            &input_body,
            input_header.as_deref(),
            &intents,
        )
        .map_err(|e| {
            io::Error::new(
                e.kind(),
                format!(
                    "target '{target}' (body {}, header {}): {e}",
                    paths.body.display(),
                    paths.header.display()
                ),
            )
        })?;
        if sidecar.is_some() && legacy_header.is_none() {
            legacy_header = Some(rebuild_sequential_header(
                &paths.table_name,
                &legacy_body,
                input_header.as_deref().unwrap(),
            )?);
        }
        let (new_header, new_body) = if let Some(sidecar) = sidecar {
            named_index::from_legacy(
                legacy_header.as_deref().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "missing rebuilt legacy header")
                })?,
                &legacy_body,
                &sidecar,
            )?
        } else {
            (legacy_header.unwrap_or_default(), legacy_body)
        };

        let mut applied = 0usize;
        let mut skipped = Vec::new();
        for (index, (source, outcome)) in sourced.iter().zip(outcomes.iter()).enumerate() {
            match &outcome.status {
                ApplyStatus::Applied => {
                    applied += 1;
                    applied_mods.insert(source.mod_path.display().to_string());
                    if let Some(key) = source.intent.key.or(source.intent.new_key) {
                        mod_items.insert(key.to_string(), Value::String(source.mod_title.clone()));
                    }
                }
                ApplyStatus::Skipped(reason) => skipped.push(json!({
                    "index": index,
                    "op": outcome.op,
                    "mod": source.mod_path,
                    "reason": reason,
                })),
            }
        }
        if !skipped.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "target '{target}' skipped {} intent(s): {}",
                    skipped.len(),
                    Value::Array(skipped)
                ),
            ));
        }

        prepared_targets.push(PreparedTarget {
            target,
            paths,
            body_bytes_before: body.len(),
            body: new_body,
            header: new_header,
            intents_applied: applied,
            named_runtime_layout: named_layout.is_some(),
        });
    }

    for prepared in prepared_targets {
        atomic_write(&prepared.paths.body, &prepared.body)?;
        if !prepared.header.is_empty() {
            atomic_write(&prepared.paths.header, &prepared.header)?;
        }
        report_targets.push(json!({
            "target": prepared.target,
            "table": prepared.paths.table_name,
            "intents_applied": prepared.intents_applied,
            "body_bytes_before": prepared.body_bytes_before,
            "body_bytes_after": prepared.body.len(),
            "header_rebuilt": !prepared.header.is_empty(),
            "named_runtime_layout": prepared.named_runtime_layout,
        }));
    }

    let mod_items_bytes = serde_json::to_vec_pretty(&Value::Object(mod_items))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    atomic_write(&args.projection.join("mod_items.json"), &mod_items_bytes)?;

    let report = json!({
        "tool": "dmm_mount",
        "mount_cli_package_version": env!("CARGO_PKG_VERSION"),
        "parser_git_revision": option_env!("DMM_PARSER_GIT_REV").unwrap_or("unknown"),
        "mount_cli_source_sha256": option_env!("DMM_MOUNT_SOURCE_SHA256").unwrap_or("unknown"),
        "schema_compatibility": "Crimson Desert 2.06.00/2.06.01 table-compatible",
        "projection": args.projection,
        "mods": applied_mods,
        "targets": report_targets,
    });
    let report_bytes = serde_json::to_vec_pretty(&report)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    atomic_write(&args.projection.join("manual_mount.json"), &report_bytes)?;
    println!("{}", report);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_base_table_target_to_runtime_projection() {
        let paths = target_paths(Path::new("/tmp/dmm"), "iteminfo.pabgb").unwrap();
        assert_eq!(paths.table_name, "iteminfo");
        assert_eq!(
            paths.body,
            Path::new("/tmp/dmm/files/gamedata/binarystaticinfo__/bin/iteminfo.staticinfobody")
        );
        assert_eq!(
            paths.header,
            Path::new("/tmp/dmm/files/gamedata/binarystaticinfo__/bin/iteminfo.staticinfoheader")
        );
    }

    #[test]
    fn maps_dlc_table_target_without_losing_suffix() {
        let paths = target_paths(Path::new("/tmp/dmm"), "iteminfo.dlc_01.pabgb").unwrap();
        assert_eq!(paths.table_name, "iteminfo");
        assert!(paths.body.ends_with("iteminfo.dlc_01.staticinfobody"));
    }

    #[test]
    fn rejects_non_table_targets() {
        assert!(target_paths(Path::new("/tmp/dmm"), "texture/foo.dds").is_err());
    }
}
