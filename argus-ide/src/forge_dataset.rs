//! Prepare a private, versioned snapshot before the local worker touches data.
use crate::editor::{atomic, sha as digest, unique};
use anyhow::{bail, ensure, Context, Result};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
};

fn nonempty(v: &Value) -> bool {
    v.as_str().is_some_and(|s| !s.trim().is_empty())
}

pub(super) fn secret(v: &Value) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let re=PATTERN.get_or_init(||Regex::new(
        r"(?i)-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY-----|\b(?:gh[pousr]_[a-z0-9]{20,}|github_pat_[a-z0-9_]{20,}|hf_[a-z0-9]{20,}|sk-(?:proj-|ant-)?[a-z0-9_-]{20,})|\bAKIA[A-Z0-9]{16}|bearer\s+[a-z0-9._-]{16,}|(?:password|passwd|api[_-]?key|access[_-]?token|client[_-]?secret)\s*[:=]\s*\S{6,}"
    ).unwrap());
    match v {
        Value::String(s) => re.is_match(s),
        Value::Array(a) => a.iter().any(secret),
        Value::Object(o) => o.iter().any(|(k, v)| {
            (matches!(
                k.to_lowercase().as_str(),
                "password"
                    | "passwd"
                    | "api_key"
                    | "apikey"
                    | "client_secret"
                    | "access_token"
                    | "private_key"
            ) && nonempty(v))
                || secret(v)
        }),
        _ => false,
    }
}

pub(super) fn validate(v: &Value, line: usize) -> Result<()> {
    ensure!(v.is_object() && !secret(v),"Linia {line} nu este obiect JSON sau conține un posibil secret. Nu se afișează conținutul.");
    if let Some(messages) = v["messages"].as_array() {
        ensure!(!messages.is_empty(), "Conversație goală la linia {line}");
        let mut pending = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for m in messages {
            let role = m["role"].as_str().unwrap_or("");
            ensure!(
                pending.is_empty() || role == "tool",
                "Rezultat de instrument absent la linia {line}"
            );
            if role == "assistant" && m["tool_calls"].is_array() {
                let calls = m["tool_calls"].as_array().unwrap();
                ensure!(!calls.is_empty(), "Apel gol la linia {line}");
                for call in calls {
                    let id = call["id"].as_str().unwrap_or("");
                    let f = &call["function"];
                    let args = &f["arguments"];
                    ensure!(
                        !id.is_empty()
                            && ids.insert(id)
                            && pending.insert(id)
                            && nonempty(&f["name"])
                            && (args.is_object()
                                || args
                                    .as_str()
                                    .and_then(|s| serde_json::from_str::<Value>(s).ok())
                                    .is_some_and(|x| x.is_object() && !secret(&x))),
                        "Apel de instrument invalid la linia {line}"
                    );
                }
            } else {
                ensure!(
                    matches!(role, "user" | "system" | "assistant" | "tool")
                        && nonempty(&m["content"]),
                    "Mesaj sau rol invalid la linia {line}"
                );
                if role == "tool" {
                    ensure!(
                        pending.remove(m["tool_call_id"].as_str().unwrap_or("")),
                        "Rezultat fără apel la linia {line}"
                    );
                }
            }
        }
        ensure!(
            pending.is_empty(),
            "Conversație cu apeluri neîncheiate la linia {line}"
        );
    } else {
        ensure!(
            nonempty(&v["text"])
                || (nonempty(&v["prompt"])
                    && (nonempty(&v["completion"]) || nonempty(&v["expected"]))),
            "Linia {line} cere text, messages sau prompt și completion/expected"
        );
    }
    Ok(())
}

pub(super) fn prepare(src: &Path, root: &Path, mode: &str, cancel: &AtomicBool) -> Result<Value> {
    let split = mode == "prepare";
    let dest = root.join("dataset");
    let temp = root.join(format!(".dataset-{}", unique()));
    fs::create_dir_all(root)?;
    fs::create_dir(&temp)?;
    fs::set_permissions(&temp, fs::Permissions::from_mode(0o700))?;
    let result = (|| -> Result<Value> {
        let input = File::open(src)?;
        ensure!(
            input.metadata()?.is_file(),
            "Sursa trebuie să fie un fișier local"
        );
        let mut reader = BufReader::new(input);
        let mut seen = BTreeSet::new();
        let mut files = BTreeMap::<String, File>::new();
        let mut counts = BTreeMap::<String, usize>::new();
        let mut source_hash = Sha256::new();
        let mut bytes = 0;
        let mut n = 0;
        let mut duplicates = 0;
        let mut missing = 0;
        let mut rows = 0;
        let mut line = String::new();
        let mut provenance = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(temp.join("provenance.jsonl"))?;
        loop {
            if cancel.load(Ordering::Relaxed) {
                bail!("Pregătire anulată");
            }
            line.clear();
            let read = reader
                .by_ref()
                .take(8 * 1024 * 1024 + 1)
                .read_line(&mut line)?;
            if read == 0 {
                break;
            }
            n += 1;
            bytes += read;
            ensure!(
                read <= 8 * 1024 * 1024 && bytes <= 512 * 1024 * 1024,
                "Sursa depășește 8 MiB pe linie sau 512 MiB în total"
            );
            source_hash.update(line.as_bytes());
            if line.trim().is_empty() {
                continue;
            }
            rows += 1;
            ensure!(rows <= 100_000, "Maximum 100.000 de exemple");
            let v: Value = serde_json::from_str(&line)
                .with_context(|| format!("JSON invalid la linia {n}"))?;
            validate(&v, n)?;
            if matches!(mode, "compare" | "evaluate") {
                ensure!(
                    (nonempty(&v["prompt"]) || nonempty(&v["text"]))
                        && (nonempty(&v["expected"]) || nonempty(&v["completion"])),
                    "Pentru evaluare lipsește răspunsul sau intrarea la linia {n}"
                );
            }
            if mode == "train" {
                ensure!(
                    nonempty(&v["text"]) || v["messages"].is_array() || nonempty(&v["completion"]),
                    "Pentru antrenare lipsește completion la linia {n}"
                );
            }
            let field = |k: &str| {
                v[k].as_str()
                    .or_else(|| v["metadata"][k].as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            };
            let project = field("repository").or_else(|| field("repo"));
            let source = field("source").or(project);
            let license = field("license");
            if source.is_none() || license.is_none() {
                missing += 1;
            }
            ensure!(
                !split || (project.is_some() && license.is_some()),
                "Pregătirea pe proiecte cere repository și license la linia {n}"
            );
            let key = if v["messages"].is_array() {
                json!({"messages":v["messages"],"tools":v["tools"]})
            } else if nonempty(&v["text"]) {
                json!({"text":v["text"],"expected":v["expected"]})
            } else {
                json!({"prompt":v["prompt"],"answer":v.get("completion").unwrap_or(&v["expected"])})
            };
            let key = digest(&serde_json::to_vec(&key)?);
            let duplicate = !seen.insert(key.clone());
            let shard = if split {
                let group = project
                    .unwrap()
                    .trim_end_matches('/')
                    .trim_end_matches(".git")
                    .to_lowercase();
                let hash = Sha256::digest(group.as_bytes());
                match u16::from_be_bytes([hash[0], hash[1]]) % 100 {
                    0..=79 => "train",
                    80..=89 => "validation",
                    _ => "test",
                }
            } else {
                "input"
            };
            writeln!(
                provenance,
                "{}",
                json!({"line":n,"example_sha256":key,"repository":project,"source":source,
                "license":license,"duplicate":duplicate,"split":if duplicate {None} else {Some(shard)}})
            )?;
            if duplicate {
                duplicates += 1;
                continue;
            }
            if !files.contains_key(shard) {
                let f = OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(temp.join(format!("{shard}.jsonl")))?;
                files.insert(shard.into(), f);
            }
            writeln!(files.get_mut(shard).unwrap(), "{v}")?;
            *counts.entry(shard.into()).or_default() += 1;
        }
        ensure!(!seen.is_empty(), "Dataset gol");
        provenance.sync_all()?;
        let mut hashes = BTreeMap::new();
        for (shard, f) in files {
            f.sync_all()?;
            let mut sha = Sha256::new();
            std::io::copy(
                &mut File::open(temp.join(format!("{shard}.jsonl")))?,
                &mut sha,
            )?;
            hashes.insert(shard, hex::encode(sha.finalize()));
        }
        let manifest = json!({"schema":1,"source_path":src,"source_sha256":hex::encode(source_hash.finalize()),
            "input_rows":rows,"bytes":bytes,"unique":seen.len(),"duplicates":duplicates,"missing_source_or_license":missing,
            "splits":counts,"sha256":hashes,"split_by_repository":split,"rights_verified":false,
            "secret_scan":"heuristic-v1","provenance":"provenance.jsonl"});
        atomic(
            &temp.join("manifest.json"),
            &serde_json::to_vec_pretty(&manifest)?,
        )?;
        fs::rename(&temp, &dest)?;
        Ok(manifest)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&temp);
    }
    result
}
