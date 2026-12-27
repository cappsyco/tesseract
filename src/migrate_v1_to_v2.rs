// SPDX-License-Identifier: GPL-3.0
//
// ========================================================================
// ONE-TIME MIGRATION: legacy RON (cosmic_config) solve history -> SQLite.
// ========================================================================

use crate::records::Records;
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const KEY_MAP: [(&str, &str); 6] = [
    ("record_two", "E222"),
    ("record_three", "E333"),
    ("record_four", "E444"),
    ("record_five", "E555"),
    ("record_six", "E666"),
    ("record_seven", "E777"),
];

const OLD_APP_ID: &str = "uk.co.cappsy.Tesseract";

#[derive(Debug, Deserialize)]
struct OldSolve {
    time: u32,
    timestamp: Option<u64>,
    scramble: Vec<String>,
    #[serde(alias = "_dnf", default)]
    dnf: bool,
    #[serde(default)]
    _plus_two: bool,
}

#[derive(Debug, Deserialize)]
struct OldRecord {
    #[serde(default)]
    solves: Vec<OldSolve>,
}

struct PendingSolve {
    event_id: &'static str,
    time_ms: i64,
    scramble: String,
    penalty_ms: i64,
    solved_at: i64,
}

pub fn run(records: &mut Records) {
    let Some(legacy_dir) = legacy_config_dir() else {
        return;
    };

    let pending_files: Vec<(&'static str, PathBuf)> = KEY_MAP
        .iter()
        .filter_map(|&(old_key, new_event_id)| {
            let ron_path = legacy_dir.join(old_key);
            let bak_path = legacy_dir.join(format!("{old_key}.bak"));
            (ron_path.is_file() && !bak_path.exists()).then_some((new_event_id, ron_path))
        })
        .collect();

    if pending_files.is_empty() {
        return;
    }

    let mut all_solves: Vec<PendingSolve> = Vec::new();
    let mut migrated_paths: Vec<PathBuf> = Vec::new();

    for (event_id, path) in &pending_files {
        let contents = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(err) => {
                eprintln!(
                    "tesseract: migrate_v1_to_v2: failed to read `{}`, leaving it in place: {err}",
                    path.display()
                );
                continue;
            }
        };

        let old_record: OldRecord = match ron::de::from_str(&contents) {
            Ok(r) => r,
            Err(err) => {
                eprintln!(
                    "tesseract: migrate_v1_to_v2: failed to parse `{}`, leaving it in place: {err}",
                    path.display()
                );
                continue;
            }
        };

        // The RON list is newest-first, and timestamps only exist since 0.3.1, so
        // undated solves are always older than every dated one in the same file.
        // Anchor them just before the oldest dated solve (or "now" if none is dated).
        let base = old_record
            .solves
            .iter()
            .filter_map(|s| s.timestamp)
            .min()
            .map(|t| t as i64)
            .unwrap_or_else(now_unix);
        let mut undated: i64 = 0;

        for solve in old_record.solves {
            let solved_at = match solve.timestamp {
                Some(t) => t as i64,
                None => {
                    undated += 1;
                    base - undated
                }
            };
            let penalty_ms: i64 = if solve.dnf {
                -1
            } else if solve._plus_two {
                2000
            } else {
                0
            };
            all_solves.push(PendingSolve {
                event_id,
                time_ms: solve.time as i64,
                scramble: solve.scramble.join(" "),
                penalty_ms,
                solved_at,
            });
        }

        if undated > 0 {
            eprintln!(
                "tesseract: migrate_v1_to_v2: {undated} solve(s) in `{}` have no timestamp; \
                 assigned synthetic ones that keep their original order",
                path.display()
            );
        }

        migrated_paths.push(path.clone());
    }
    if all_solves.is_empty() {
        return;
    }

    all_solves.sort_by_key(|s| s.solved_at);

    match insert_all(records, &all_solves) {
        Ok(()) => {
            eprintln!(
                "tesseract: migrate_v1_to_v2: migrated {} solve(s) from {} legacy file(s)",
                all_solves.len(),
                migrated_paths.len()
            );
            for path in migrated_paths {
                let bak_path = path.with_file_name(format!(
                    "{}.bak",
                    path.file_name().unwrap().to_string_lossy()
                ));
                if let Err(err) = fs::rename(&path, &bak_path) {
                    eprintln!(
                        "tesseract: migrate_v1_to_v2: migrated `{}` but failed to rename it to \
                         `.bak` ({err}); it will be re-migrated (and its solves duplicated) on \
                         the next launch unless renamed manually",
                        path.display()
                    );
                }
            }
        }
        Err(err) => {
            eprintln!(
                "tesseract: migrate_v1_to_v2: batch insert failed, no files renamed, \
                 will retry next launch: {err}"
            );
        }
    }
}

fn insert_all(records: &mut Records, solves: &[PendingSolve]) -> rusqlite::Result<()> {
    let tx = records.conn_mut().transaction()?;
    for s in solves {
        tx.execute(
            "INSERT INTO solves (event_id, time_ms, scramble, penalty_ms, solved_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![s.event_id, s.time_ms, s.scramble, s.penalty_ms, s.solved_at],
        )?;
    }
    tx.commit()
}

fn legacy_config_dir() -> Option<PathBuf> {
    let base_dirs = directories::BaseDirs::new()?;
    Some(
        base_dirs
            .config_dir()
            .join("cosmic")
            .join(OLD_APP_ID)
            .join("v1"),
    )
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
