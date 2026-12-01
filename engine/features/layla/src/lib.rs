//! Layla, the local Skill router: a fine-tuned `laya` 0.3.20 decision model (ModernBERT-large encoder + a 2-layer
//! transformer head + a marker scorer), run in pure Rust with candle. Ports exactly the path Hwacha used,
//! `Agent(checkpoint).predict(state, questions)["answers"][skill]["noul"]` (laya/agent.py, laya/common.py),
//! on the fp32 forward the Python takes on CPU and, for Hwacha's < 5 question rows, on Apple's MPS too.
use candle_core::{DType, Device, IndexOp, Module, Tensor};
use candle_nn::{layer_norm, linear, LayerNorm, Linear, VarBuilder};
use candle_transformers::models::modernbert::{Config, ModernBert};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tokenizers::Tokenizer;

const MASK: &str = "[MASK]";

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// nn.TransformerEncoderLayer(d, 16 heads, 4d, relu, norm_first=True), in eval mode, on one unpadded row.
struct HeadLayer {
    in_proj: Linear,
    out_proj: Linear,
    linear1: Linear,
    linear2: Linear,
    norm1: LayerNorm,
    norm2: LayerNorm,
}

impl HeadLayer {
    fn load(vb: VarBuilder, d: usize) -> candle_core::Result<Self> {
        let a = vb.pp("self_attn");
        Ok(Self {
            in_proj: Linear::new(a.get((3 * d, d), "in_proj_weight")?, Some(a.get(3 * d, "in_proj_bias")?)),
            out_proj: linear(d, d, a.pp("out_proj"))?,
            linear1: linear(d, 4 * d, vb.pp("linear1"))?,
            linear2: linear(4 * d, d, vb.pp("linear2"))?,
            norm1: layer_norm(d, 1e-5, vb.pp("norm1"))?,
            norm2: layer_norm(d, 1e-5, vb.pp("norm2"))?,
        })
    }

    /// `pad`: [b, 1, 1, L], 0 for tokens and -inf for padding (src_key_padding_mask).
    fn forward(&self, x: &Tensor, pad: &Tensor) -> candle_core::Result<Tensor> {
        let (b, l, d) = x.dims3()?;
        let heads = d / 64;
        let qkv = self.norm1.forward(x)?.apply(&self.in_proj)?.reshape((b, l, 3, heads, 64))?.permute((2, 0, 3, 1, 4))?;
        let (q, k, v) = (qkv.get(0)?.contiguous()?, qkv.get(1)?.contiguous()?, qkv.get(2)?.contiguous()?);
        let att = candle_nn::ops::softmax_last_dim(&(q * 0.125)?.matmul(&k.t()?)?.broadcast_add(pad)?)?;
        let sa = att.matmul(&v)?.transpose(1, 2)?.reshape((b, l, d))?.apply(&self.out_proj)?;
        let x = (x + sa)?;
        let ff = self.norm2.forward(&x)?.apply(&self.linear1)?.relu()?.apply(&self.linear2)?;
        x + ff
    }
}

/// The loaded model. Warm: load once, call `predict` as often as needed, from any thread.
pub struct Layla {
    tok: Tokenizer,
    encoder: ModernBert,
    head: Vec<HeadLayer>,
    noul_type: Tensor,
    scorer: (LayerNorm, Linear, Linear),
    max_len: usize,
    head_max_len: usize,
    temperature: f64,
    cls: u32,
    sep: u32,
    mask: u32,
    pad: u32,
    dev: Device,
}

fn read_json(p: &Path) -> Result<Value, String> {
    serde_json::from_str(&std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?).map_err(err)
}

impl Layla {
    pub fn load(checkpoint_dir: &Path) -> Result<Layla, String> {
        let cfg = read_json(&checkpoint_dir.join("rl_agent_config.json"))?;
        let e = read_json(&checkpoint_dir.join("encoder/config.json"))?;
        let n = |k: &str| e[k].as_u64().map(|v| v as usize).ok_or(format!("encoder/config.json: no {k}"));
        let theta = |t: &str| e["rope_parameters"][t]["rope_theta"].as_f64().ok_or(format!("encoder/config.json: no {t} rope_theta"));
        let max_len = cfg["max_len"].as_u64().unwrap_or(512) as usize;
        let ecfg = Config {
            vocab_size: n("vocab_size")?,
            hidden_size: n("hidden_size")?,
            num_hidden_layers: n("num_hidden_layers")?,
            num_attention_heads: n("num_attention_heads")?,
            intermediate_size: n("intermediate_size")?,
            max_position_embeddings: max_len, // RoPE tables only need the positions a sequence can reach
            layer_norm_eps: e["norm_eps"].as_f64().unwrap_or(1e-5),
            pad_token_id: n("pad_token_id")? as u32,
            global_attn_every_n_layers: n("global_attn_every_n_layers")?,
            global_rope_theta: theta("full_attention")?,
            local_attention: n("local_attention")?,
            local_rope_theta: theta("sliding_attention")?,
            classifier_config: None,
        };
        let d = ecfg.hidden_size;
        // A head that is not 2 layers, a non-ModernBERT encoder, etc. is a different model: refuse it.
        if cfg["head_layers"].as_u64() != Some(2) || e["model_type"] != "modernbert" || d % 64 != 0 {
            return Err("unsupported Layla checkpoint (expected ModernBERT encoder, 2 head layers)".into());
        }
        // Apple GPU through Metal when there is one (a system framework, nothing to install); CPU otherwise.
        #[cfg(target_os = "macos")]
        let dev = Device::new_metal(0).unwrap_or(Device::Cpu);
        #[cfg(not(target_os = "macos"))]
        let dev = Device::Cpu;
        let weights = checkpoint_dir.join("model.safetensors");
        // SAFETY: the checkpoint is not modified while the app runs (install swaps whole folders).
        let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[&weights], DType::F32, &dev) }.map_err(err)?;
        let encoder = ModernBert::load(vb.clone().rename_f(|s| s.replacen("model.", "encoder.", 1)), &ecfg).map_err(err)?;
        let head = (0..2).map(|i| HeadLayer::load(vb.pp(format!("head.layers.{i}")), d)).collect::<Result<_, _>>().map_err(err)?;
        let noul_type = vb.get((3, d), "type_emb.weight").and_then(|t| t.i(2)).map_err(err)?;
        let s = vb.pp("scorer");
        let scorer = (layer_norm(d, 1e-5, s.pp("0")), linear(d, d, s.pp("1")), linear(d, 1, s.pp("3")));
        let scorer = (scorer.0.map_err(err)?, scorer.1.map_err(err)?, scorer.2.map_err(err)?);
        let tok = Tokenizer::from_file(checkpoint_dir.join("tokenizer/tokenizer.json")).map_err(err)?;
        let id = |t: &str| tok.token_to_id(t).ok_or(format!("tokenizer has no {t}"));
        let (cls, sep, mask) = (id("[CLS]")?, id("[SEP]")?, id(MASK)?);
        // clamp_temperature: [0.5, 5], 1.0 when not a number. Index 2 is noul.
        let temperature = cfg["temperature"][2].as_f64().map_or(1.0, |t| t.clamp(0.5, 5.0));
        let head_max_len = cfg["head_max_len"].as_u64().unwrap_or(192) as usize;
        let pad = n("pad_token_id")? as u32;
        let layla = Layla { tok, encoder, head, noul_type, scorer, max_len, head_max_len, temperature, cls, sep, mask, pad, dev };
        // Warm up: Metal compiles its kernels on first use (~4 s); pay that here, not on the user's first turn.
        layla.score(&[(vec![cls, mask, mask, sep], vec![1, 2])]).map_err(err)?;
        Ok(layla)
    }

    fn ids(&self, text: &str) -> Result<Vec<u32>, String> {
        Ok(self.tok.encode(text, false).map_err(err)?.get_ids().to_vec())
    }

    /// Same inputs as the Python worker's `state` and `questions`; returns skill -> P(needed) in 0..=1.
    /// Questions must be `{"type": "noul", "instructions": "<text>"}`, the only kind Hwacha asks.
    pub fn predict(&self, state: &Value, questions: &Value) -> Result<BTreeMap<String, f64>, String> {
        let questions = questions.as_object().ok_or("questions must be an object")?;
        let mut out = BTreeMap::new();
        if questions.is_empty() {
            return Ok(out);
        }
        let mut text = String::new();
        match state {
            Value::String(s) => text.push_str(s),
            v => py_json(v, &mut text),
        }
        let state_ids = self.ids(&text.replace(MASK, " "))?;
        // Options are [false, true] with the default criteria; tokenized once.
        let opts = ["false: no, the statement does not hold", "true: yes, the statement holds"]
            .map(|o| self.ids(&format!(" {o}")).map(|mut v| { v.truncate(48); v.insert(0, self.mask); v }));
        let mut opt_ids = vec![opts[0].clone()?, opts[1].clone()?];
        let mut rows = vec![];
        for (name, q) in questions {
            let ins = match (q["type"].as_str(), &q["instructions"], q.get("criteria"), q.get("labels")) {
                (Some("noul"), Value::String(s), None | Some(Value::Null), None) => s,
                _ => return Err(format!("question {name:?}: only {{type: noul, instructions: <text>}} is supported")),
            };
            // build_sequence: [CLS] <type> instructions [SEP] [MASK] opt0 [MASK] opt1 [SEP] state [SEP]
            let mut head_ids = self.ids(&format!("noul question: {}", ins.replace(MASK, " ")))?;
            let mut budget = self.head_max_len as isize - opt_ids.iter().map(|o| o.len() as isize).sum::<isize>();
            if budget < 16 {
                let per = 4.max((self.head_max_len as isize - 16) / 2) as usize;
                opt_ids.iter_mut().for_each(|o| o.truncate(per));
                budget = self.head_max_len as isize - opt_ids.iter().map(|o| o.len() as isize).sum::<isize>();
            }
            head_ids.truncate(8.max(budget) as usize);
            let mut ids = vec![self.cls];
            ids.extend(head_ids);
            ids.push(self.sep);
            let mut markers = vec![];
            for o in &opt_ids {
                markers.push(ids.len());
                ids.extend(o);
            }
            ids.push(self.sep);
            let room = self.max_len.saturating_sub(ids.len() + 1).min(state_ids.len());
            // A conversation list keeps its newest turns (truncate left); anything else keeps its start.
            let st = if state.is_array() { &state_ids[state_ids.len() - room..] } else { &state_ids[..room] };
            ids.extend(st);
            ids.push(self.sep);
            ids.truncate(self.max_len);
            if markers.iter().any(|&m| m >= self.max_len) {
                return Err(format!("question {name:?} options exceed max_len"));
            }
            rows.push((ids, markers));
        }
        let logits = self.score(&rows).map_err(err)?;
        for (name, z) in questions.keys().zip(logits) {
            let p1 = 1.0 / (1.0 + ((z[0] - z[1]) as f64 / self.temperature).exp()); // softmax over [false, true]: P(true)
            out.insert(name.clone(), (p1 * 1e4).round() / 1e4);
        }
        Ok(out)
    }

    /// DecisionModel.forward on all question rows in one right-padded batch, as collate_items builds it:
    /// encoder, + type_emb[noul], head, scorer at each row's two marker positions. -> [row][option] logits.
    fn score(&self, rows: &[(Vec<u32>, Vec<usize>)]) -> candle_core::Result<Vec<Vec<f32>>> {
        let (b, l) = (rows.len(), rows.iter().map(|r| r.0.len()).max().unwrap_or(0));
        let (mut ids, mut keep, mut pos) = (vec![self.pad; b * l], vec![0u8; b * l], vec![]);
        for (i, (r, m)) in rows.iter().enumerate() {
            ids[i * l..i * l + r.len()].copy_from_slice(r);
            keep[i * l..i * l + r.len()].fill(1);
            pos.extend(m.iter().map(|&m| (i * l + m) as u32));
        }
        let x = Tensor::from_vec(ids, (b, l), &self.dev)?;
        let keep = Tensor::from_vec(keep, (b, l), &self.dev)?;
        let pad = keep.ones_like()?.sub(&keep)?.to_dtype(DType::F32)?.affine(f32::MIN as f64, 0.)?.reshape((b, 1, 1, l))?;
        let mut h = self.encoder.forward(&x, &keep)?.broadcast_add(&self.noul_type)?;
        for layer in &self.head {
            h = layer.forward(&h, &pad)?;
        }
        let m = h.reshape((b * l, ()))?.index_select(&Tensor::new(pos, &self.dev)?, 0)?;
        let (norm, l1, l2) = &self.scorer;
        norm.forward(&m)?.apply(l1)?.gelu_erf()?.apply(l2)?.reshape((b, 2))?.to_vec2()
    }
}

/// Python's `json.dumps(v, ensure_ascii=False)`: ", " and ": " separators, keys in insertion order.
// ponytail: floats use serde's shortest form (1e-7, not Python's 1e-07); Hwacha's state holds only ints.
fn py_json(v: &Value, out: &mut String) {
    match v {
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                py_json(x, out);
            }
            out.push(']');
        }
        Value::Object(o) => {
            out.push('{');
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&Value::String(k.clone()).to_string());
                out.push_str(": ");
                py_json(x, out);
            }
            out.push('}');
        }
        x => out.push_str(&x.to_string()),
    }
}

/// `<user data dir>/Hwacha/layla` (macOS: ~/Library/Application Support/Hwacha/layla), overridable by env HWACHA_LAYLA.
pub fn home() -> PathBuf {
    let user = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    if let Some(p) = std::env::var_os("HWACHA_LAYLA").filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        return p.strip_prefix("~").map(|rest| user.join(rest)).unwrap_or(p);
    }
    let data = if cfg!(target_os = "macos") {
        user.join("Library/Application Support")
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or(user.join("AppData/Local"))
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or(user.join(".local/share"))
    };
    data.join("Hwacha").join("layla")
}

const FILES: [&str; 4] = ["model.safetensors", "rl_agent_config.json", "encoder/config.json", "tokenizer/tokenizer.json"];

/// Missing pieces of the checkpoint under `home`, empty when ready.
pub fn missing(home: &Path) -> Vec<String> {
    let ck = home.join("checkpoint");
    FILES.iter().map(|f| ck.join(f)).filter(|p| !p.metadata().is_ok_and(|m| m.is_file() && m.len() > 0))
        .map(|p| p.display().to_string()).collect()
}

const WEIGHTS: &str = "https://github.com/gshinkim/SB-modeling-agent/releases/download/layla-v1/layla-checkpoint.tar";
// SHA-256 of layla-checkpoint.tar, computed from a real download on 2026-11-29.
const WEIGHTS_SHA256: &str = "def43518a6a53e3848b1d15b468c5b483bb59a00374274c21419bd655991cf8a";

/// Download and unpack the weights into `home`. Runs ONLY when the user explicitly asks; reports bytes done/total;
/// stops when `cancel` is set, leaving no half-installed checkpoint.
pub fn install(home: &Path, progress: &dyn Fn(u64, u64), cancel: &AtomicBool) -> Result<(), String> {
    let resp = ureq::get(WEIGHTS).call().map_err(|e| format!("Layla download failed: {e}"))?;
    let total = resp.body().content_length().unwrap_or(0);
    install_from(resp.into_body().into_reader(), total, WEIGHTS_SHA256, home, progress, cancel)
}

fn install_from(src: impl Read, total: u64, sha256: &str, home: &Path, progress: &dyn Fn(u64, u64), cancel: &AtomicBool) -> Result<(), String> {
    let parent = home.parent().ok_or("Layla home has no parent folder")?;
    let name = home.file_name().ok_or("Layla home has no name")?.to_string_lossy();
    let staging = parent.join(format!(".{name}-install"));
    // ponytail: no cross-process lock; the app runs one install at a time, a stale staging folder is just removed.
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(err)?;
    let r = (|| {
        let tar = staging.join("weights.tar");
        let mut f = std::fs::File::create(&tar).map_err(err)?;
        let (mut src, mut hash, mut done, mut buf) = (src, Sha256::new(), 0u64, vec![0u8; 1 << 20]);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Layla install cancelled".to_string());
            }
            let n = src.read(&mut buf).map_err(|e| format!("Layla download failed: {e}"))?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            std::io::Write::write_all(&mut f, &buf[..n]).map_err(err)?;
            done += n as u64;
            progress(done, total.max(done));
        }
        drop(f);
        let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != sha256 {
            return Err(format!("Layla download is corrupt (SHA-256 {got})"));
        }
        // tar's unpack refuses entries that would land outside `staging`.
        tar::Archive::new(std::fs::File::open(&tar).map_err(err)?).unpack(&staging).map_err(err)?;
        let gaps = missing(&staging);
        if !gaps.is_empty() {
            return Err(format!("Layla archive is incomplete: {}", gaps.join(", ")));
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("Layla install cancelled".to_string());
        }
        std::fs::create_dir_all(home).map_err(err)?;
        let _ = std::fs::remove_dir_all(home.join("checkpoint"));
        std::fs::rename(staging.join("checkpoint"), home.join("checkpoint")).map_err(err)
    })();
    let _ = std::fs::remove_dir_all(&staging);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tar_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        for (p, data) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            b.append_data(&mut h, p, *data).unwrap();
        }
        b.into_inner().unwrap()
    }

    fn sha(b: &[u8]) -> String {
        Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn install_unpacks_verifies_and_cancels() {
        let root = std::env::temp_dir().join(format!("layla-install-test-{}", std::process::id()));
        let home = root.join("layla");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let files: Vec<(String, &[u8])> = FILES.iter().map(|f| (format!("checkpoint/{f}"), &b"x"[..])).collect();
        let files: Vec<(&str, &[u8])> = files.iter().map(|(p, d)| (p.as_str(), *d)).collect();
        let good = tar_of(&files);
        let (no, yes) = (AtomicBool::new(false), AtomicBool::new(true));
        let seen = std::cell::Cell::new(0);
        let progress = |d: u64, t: u64| { assert!(d <= t); seen.set(d) };

        // wrong hash, cancelled, incomplete archive: nothing installed, no staging left behind
        assert!(install_from(&good[..], good.len() as u64, "00", &home, &progress, &no).unwrap_err().contains("corrupt"));
        assert!(install_from(&good[..], 0, &sha(&good), &home, &progress, &yes).unwrap_err().contains("cancelled"));
        let partial = tar_of(&files[..2]);
        assert!(install_from(&partial[..], 0, &sha(&partial), &home, &progress, &no).unwrap_err().contains("incomplete"));
        assert_eq!(missing(&home).len(), 4);

        install_from(&good[..], good.len() as u64, &sha(&good), &home, &progress, &no).unwrap();
        assert!(missing(&home).is_empty());
        assert_eq!(seen.get(), good.len() as u64);
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1, "staging folder was removed");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The real HTTPS download (GitHub redirects), cancelled after the first MB: nothing is left behind.
    /// `cargo test -p hwacha-layla -- --ignored` (network)
    #[test]
    #[ignore]
    fn real_download_cancels_cleanly() {
        let _ = rustls_rustcrypto::provider().install_default(); // the app does this in main
        let root = std::env::temp_dir().join(format!("layla-net-test-{}", std::process::id()));
        let home = root.join("layla");
        std::fs::create_dir_all(&root).unwrap();
        let cancel = AtomicBool::new(false);
        let total = std::cell::Cell::new(0);
        let r = install(&home, &|d, t| { total.set(t); if d > 1 << 20 { cancel.store(true, Ordering::Relaxed) } }, &cancel);
        assert_eq!(r.unwrap_err(), "Layla install cancelled");
        assert_eq!(total.get(), 846_218_240, "archive size");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn python_json() {
        let v: Value = serde_json::from_str(r#"{"request": "é\n\"x\"", "loaded": [], "recent": ["user", "assistant"], "model": "empty", "step": 3}"#).unwrap();
        let mut s = String::new();
        py_json(&v, &mut s);
        assert_eq!(s, r#"{"request": "é\n\"x\"", "loaded": [], "recent": ["user", "assistant"], "model": "empty", "step": 3}"#);
    }
}
