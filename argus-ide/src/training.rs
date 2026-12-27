//! Forge local. Only the small byte predictor is trainable here.
//! Chat weights, model selection and generation are never modified.
use super::*;
use argus_core::predictor::{Model, PARAMETERS, STEPS};
use serde_json::{json, Value};
use std::ffi::{c_char, CString};
use std::sync::atomic::{AtomicBool, Ordering};
unsafe extern "C" {
    fn arg_save_predictor(path: *const c_char, weights: *const f32, bits: i32) -> i32;
    fn arg_load_predictor(bytes: *const u8, len: usize, out: *mut f32, bits: i32) -> i32;
}

type Pairs = Vec<(u8, u8)>;
fn parse(raw: &str) -> Result<[Pairs; 3]> {
    let mut groups = [vec![], vec![], vec![]];
    let mut seen = BTreeSet::new();
    let mut owners = std::collections::BTreeMap::new();
    for (i, line) in raw.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        ensure!(i < 10000 && line.len() < 131072, "Set de date prea mare");
        let v: Value = serde_json::from_str(line)?;
        forge_dataset::validate(&v, i + 1)?;
        let text = v["text"].as_str().context("Lipsește câmpul text")?;
        let source = v["repository"]
            .as_str()
            .context("Lipsește repository")?
            .trim()
            .trim_end_matches('/')
            .trim_end_matches(".git")
            .to_lowercase();
        ensure!(
            !source.is_empty() && v["license"].as_str().is_some_and(|s| !s.trim().is_empty()),
            "Specifică proveniența și licența"
        );
        let which = match v["split"].as_str() {
            Some("train") => 0,
            Some("validation") => 1,
            Some("test") => 2,
            _ => bail!("split trebuie să fie train, validation sau test"),
        };
        ensure!(
            owners.insert(source, which).is_none_or(|k| k == which),
            "Aceeași sursă în grupuri diferite"
        );
        ensure!(
            seen.insert(sha(text.trim())),
            "Text duplicat · linia {}",
            i + 1
        );
        groups[which].extend(text.as_bytes().windows(2).map(|p| (p[0], p[1])));
    }
    ensure!(
        groups.iter().all(|pairs| pairs.len() >= 8),
        "Sunt necesare minimum opt perechi pe fiecare grup"
    );
    Ok(groups)
}
fn preflight(available: u64, free: u64) -> Result<()> {
    ensure!(
        available >= hardware::RESERVE + 128 * hardware::MIB && free >= 64 * hardware::MIB,
        "RAM sau disc insuficient pentru Forge CPU"
    );
    Ok(())
}
fn check(stop: &AtomicBool) -> Result<()> {
    ensure!(
        !stop.load(Ordering::Acquire),
        "Antrenare oprită. Reia din ultimul checkpoint."
    );
    Ok(())
}
fn safetensors(w: &[f32]) -> Vec<u8> {
    let half = PARAMETERS * 2;
    let mut meta = json!({
        "__metadata__":{"format":"argus-byte-v1"},
        "byte.in.weight":{"dtype":"F32","shape":[256,32],"data_offsets":[0,half]},
        "byte.out.weight":{"dtype":"F32","shape":[256,32],"data_offsets":[half,half*2]}
    })
    .to_string();
    while meta.len() % 8 != 0 {
        meta.push(' ')
    }
    let mut b = (meta.len() as u64).to_le_bytes().to_vec();
    b.extend_from_slice(meta.as_bytes());
    for x in w {
        b.extend_from_slice(&x.to_le_bytes())
    }
    b
}
fn tokenizer() -> Value {
    let mut vocab = serde_json::Map::new();
    let mut extra = 256;
    for byte in 0u32..256 {
        let code = if matches!(byte,33..=126|161..=172|174..=255) {
            byte
        } else {
            extra += 1;
            extra - 1
        };
        vocab.insert(char::from_u32(code).unwrap().to_string(), byte.into());
    }
    let bytes =
        json!({"type":"ByteLevel","add_prefix_space":false,"trim_offsets":false,"use_regex":false});
    json!({"version":"1.0","truncation":null,"padding":null,"added_tokens":[],"normalizer":null,
        "pre_tokenizer":bytes,"post_processor":null,"decoder":bytes,
        "model":{"type":"BPE","dropout":null,"unk_token":null,"continuing_subword_prefix":null,
        "end_of_word_suffix":null,"fuse_unk":false,"byte_fallback":false,"vocab":vocab,"merges":[]}})
}
fn reload(raw: &[u8], bits: i32, digest: &str) -> Result<Vec<f32>> {
    ensure!(
        sha(raw) == digest && raw.starts_with(b"GGUF"),
        "Export modificat"
    );
    let mut out = vec![0.; PARAMETERS];
    ensure!(
        unsafe { arg_load_predictor(raw.as_ptr(), raw.len(), out.as_mut_ptr(), bits) } == 0,
        "Citire GGUF eșuată"
    );
    Ok(out)
}
pub(super) fn train(
    input: &Path,
    dir: &Path,
    id: &str,
    stop: &AtomicBool,
    mut event: impl FnMut(&str) -> Result<()>,
) -> Result<Value> {
    preflight(hardware::available().1, hardware::disk(dir)?)?;
    check(stop)?;
    let raw = read(input)?;
    let source = sha(&raw);
    let [train, validation, test] = parse(&raw)?;
    let base = dir.parent().context("Lipsește spațiul Forge")?;
    let ck = base.join("predictor.bin");
    let series = base.join("progress.jsonl");
    let baseline = Model::seeded();
    let initial = Model::evaluate(&baseline.weights, &validation)?.0;
    let reference = Model::evaluate(&baseline.weights, &test)?.0;
    let mut model = if ck.try_exists()? {
        ensure!(ck.metadata()?.len() < 300_000, "Checkpoint nevalid");
        Model::resume(&fs::read(&ck)?, &source)?
    } else {
        Model::seeded()
    };
    let resume = model.step;
    let created = hardware::now();
    let mut records = String::new();
    let mut sample = |m: &Model, status: &str| -> Result<f64> {
        let loss = Model::evaluate(&m.weights, &validation)?.0;
        atomic(&ck, &m.checkpoint(&source)?)?;
        let ms = hardware::now();
        records.push_str(&format!("{}\n",json!({"kind":"forge","id":id,"created":created,"updated":ms,
            "status":status,"progress":{"step":m.step,"total_steps":STEPS,"phase":"training",
            "time":ms as f64/1000.,"loss":loss,"checkpoint":"predictor.bin","detail":"CPU · validare"}})));
        atomic(&series, records.as_bytes())?;
        atomic(&dir.join("metrics.jsonl"), records.as_bytes())?;
        Ok(loss)
    };
    event(&format!(
        "Forge · 16.384 parametri · Adam FP32 · CPU · pas {resume}/{STEPS}"
    ))?;
    let mut loss = sample(&model, "running")?;
    while model.step < STEPS {
        if stop.load(Ordering::Acquire) {
            sample(&model, "cancelled")?;
            check(stop)?
        }
        model.optimize(&train)?;
        if model.step % 16 == 0 {
            loss = sample(&model, "running")?;
            event(&format!(
                "Checkpoint {} · pierdere pe validare {loss:.5}",
                model.step
            ))?;
        }
    }
    check(stop)?;
    let eval = Model::evaluate(&model.weights, &test)?;
    let out = dir.join("predictor");
    directory(&out)?;
    let safes = safetensors(&model.weights);
    let tok = serde_json::to_vec_pretty(&tokenizer())?;
    atomic(&out.join("model.safetensors"), &safes)?;
    atomic(&out.join("tokenizer.json"), &tok)?;
    let mut variants = vec![];
    for bits in [16, 8, 4] {
        check(stop)?;
        let filename = format!("predictor-{bits}.gguf");
        let dest = out.join(&filename);
        let tmp = out.join(format!(".{}", unique()));
        let path = CString::new(tmp.as_os_str().as_encoded_bytes())?;
        ensure!(
            unsafe { arg_save_predictor(path.as_ptr(), model.weights.as_ptr(), bits) } == 0,
            "Export GGUF {bits} eșuat"
        );
        let bytes = fs::read(&tmp)?;
        fs::remove_file(tmp)?;
        let hash = sha(&bytes);
        atomic(&dest, &bytes)?;
        let weights = reload(&fs::read(dest)?, bits, &hash)?;
        let (after, hits) = Model::evaluate(&weights, &test)?;
        let val = Model::evaluate(&weights, &validation)?.0;
        let passed = val < initial && after <= reference && loss < initial && eval.0 <= reference;
        variants.push(json!({"path":filename,"sha256":hash,"bits":bits,"validation_loss":val,"test_loss":after,"correct":hits,"eligible":passed}));
        event(&format!(
            "GGUF {bits} · reîncărcat · test {after:.5} · {hits}/{} corecte",
            test.len()
        ))?;
    }
    let manifest = json!({"architecture":"argus-byte-v1","steps":model.step,"resumed_at":resume,"source":source,
        "train_pairs":train.len(),"validation_pairs":validation.len(),"test_pairs":test.len(),"initial_validation_loss":initial,
        "validation_loss":loss,"initial_test_loss":reference,"test_loss":eval.0,"test_correct":eval.1,
        "optimizer":"Adam FP32","batch":32,"seed":0x5a5a2468,"variants":variants,"safetensors_sha256":sha(&safes),"tokenizer_sha256":sha(&tok),
        "chat_compatible":false,"auto_promotion":false});
    atomic(
        &out.join("manifest.json"),
        &serde_json::to_vec_pretty(&manifest)?,
    )?;
    sample(&model, "completed")?;
    Ok(manifest)
}
pub fn verify(dir: &Path) -> Result<String> {
    let dir = dir.join("predictor");
    let raw = read(&dir.join("manifest.json"))?;
    let v: Value = serde_json::from_str(&raw)?;
    for (key, name) in [
        ("safetensors_sha256", "model.safetensors"),
        ("tokenizer_sha256", "tokenizer.json"),
    ] {
        ensure!(
            sha(fs::read(dir.join(name))?) == v[key],
            "Fișier de model modificat"
        );
    }
    let mut report = String::new();
    for (i, bits) in [16, 8, 4].into_iter().enumerate() {
        let item = &v["variants"][i];
        let raw = fs::read(dir.join(format!("predictor-{bits}.gguf")))?;
        let w = reload(&raw, bits, item["sha256"].as_str().context("SHA lipsă")?)?;
        let probe = Model::evaluate(&w, &[(b'a', b'b')])?.0;
        report.push_str(&format!(
            "GGUF {bits} · SHA verificat · probă de inferență {probe:.4} · {}\n",
            if item["eligible"] == true {
                "fără regresie măsurată"
            } else {
                "regresie sau lipsă de progres"
            }
        ));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn native_resume_export_and_inference() -> Result<()> {
        let tmp = Temp(std::env::temp_dir().join(format!("argus-predictor-{}", unique())));
        let one = tmp.0.join("run/1");
        let two = tmp.0.join("run/2");
        let other = tmp.0.join("other/1");
        for p in [&one, &two, &other] {
            directory(p)?
        }
        let source = tmp.0.join("fixture.jsonl");
        let text = ["train", "validation", "test"]
            .iter()
            .enumerate()
            .map(|(i, group)| {
                json!({
            "text":"abc".repeat(75+i*5),"repository":format!("synthetic-{i}"),
            "split":group,"license":"synthetic"})
                .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n");
        atomic(&source, text.as_bytes())?;
        let stop = AtomicBool::new(false);
        let aborted = train(&source, &one, "test", &stop, |s| {
            if s.starts_with("Checkpoint 32 ") {
                stop.store(true, Ordering::Release)
            }
            Ok(())
        });
        assert!(aborted.is_err() && stop.load(Ordering::Acquire));
        let path = tmp.0.join("run/predictor.bin");
        let mut bytes = fs::read(&path)?;
        assert_eq!(Model::resume(&bytes, &sha(&text))?.step, 32);
        assert!(Model::resume(&bytes, &sha("other")).is_err());
        bytes[363] ^= 1;
        assert!(Model::resume(&bytes, &sha(&text)).is_err());
        stop.store(false, Ordering::Release);
        let metrics = train(&source, &two, "test", &stop, |_| Ok(()))?;
        let uninterrupted = train(&source, &other, "reference", &stop, |_| Ok(()))?;
        assert_eq!(metrics["resumed_at"], 32);
        assert_eq!(metrics["steps"], 256);
        assert_eq!(
            fs::read(path)?,
            fs::read(tmp.0.join("other/predictor.bin"))?
        );
        assert_eq!(metrics["variants"], uninterrupted["variants"]);
        assert!(metrics["variants"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["eligible"] == true));
        let sf = fs::read(two.join("predictor/model.safetensors"))?;
        let n = u64::from_le_bytes(sf[..8].try_into()?) as usize;
        assert_eq!(sf.len(), n + 8 + PARAMETERS * 4);
        let header: Value = serde_json::from_slice(&sf[8..n + 8])?;
        assert_eq!(header["byte.in.weight"]["shape"], json!([256, 32]));
        assert_eq!(
            tokenizer()["model"]["vocab"].as_object().unwrap().len(),
            256
        );
        println!("FORGE_PROBE {metrics}");
        println!("{}", verify(&two)?);
        atomic(&two.join("predictor/predictor-8.gguf"), b"tamper")?;
        assert!(verify(&two).is_err());
        Ok(())
    }
    #[test]
    fn resource_and_split_guards() {
        assert!(preflight(0, u64::MAX).is_err());
        assert!(preflight(u64::MAX, 0).is_err());
        let s =
            r#"{"split":"train","repository":"fixture","license":"private","text":"0123456789"}"#;
        assert!(parse(s).is_err());
        let mixed = format!(
            "{s}\n{}\n{}",
            s.replace("train", "validation").replace("6789", "1234"),
            s.replace("train", "test").replace("6789", "5432")
        );
        assert!(parse(&mixed).is_err());
    }
}
