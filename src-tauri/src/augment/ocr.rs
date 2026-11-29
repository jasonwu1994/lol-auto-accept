use crate::error::{AppError, AppResult};
use image::{RgbImage, imageops::FilterType};
use ort::{
    environment::Environment,
    session::{Session, builder::GraphOptimizationLevel},
    value::Tensor,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Instant,
};

static ORT_ENV: OnceLock<Environment> = OnceLock::new();

fn ort_environment() -> AppResult<&'static Environment> {
    if let Some(env) = ORT_ENV.get() {
        return Ok(env);
    }
    let created = ort::init()
        .with_name("lol-augment-ocr")
        .build()
        .map_err(|e| AppError::new("Io", &format!("Cannot initialize ONNX Runtime: {e}")))?;
    Ok(ORT_ENV.get_or_init(|| created))
}

pub const REC_INPUT_HEIGHT: u32 = 48;
pub const REC_MAX_WIDTH: u32 = 320;

#[derive(Clone, Debug)]
pub struct OcrPrediction {
    pub text: String,
    pub confidence: f32,
}

#[derive(Clone, Debug)]
pub struct BatchOcrResult {
    pub predictions: Vec<OcrPrediction>,
    pub elapsed_ms: f64,
}

/// PaddleOCR ONNX recognition-only engine (`rec` only, no `det`/`cls`).
/// Runs all 3 or 4 card title crops in a single batched ONNX Runtime forward pass.
pub struct OnnxRecEngine {
    session: Session,
    charset: Vec<String>,
    model_name: String,
}

impl OnnxRecEngine {
    pub fn load(model_path: &Path, dict_or_yml_path: &Path) -> AppResult<Self> {
        let charset = load_charset(dict_or_yml_path)?;
        if charset.is_empty() {
            return Err(AppError::new("Io", "OCR character dictionary is empty"));
        }
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(2);
        let env = ort_environment()?;
        let session = Session::builder(env)
            .map_err(|e| AppError::new("Io", &format!("Cannot create ONNX session builder: {e}")))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| AppError::new("Io", &format!("Cannot configure ONNX optimizer: {e}")))?
            .with_intra_threads(threads)
            .map_err(|e| AppError::new("Io", &format!("Cannot configure ONNX threads: {e}")))?
            .commit_from_file(model_path)
            .map_err(|e| {
                AppError::new(
                    "Io",
                    &format!("Cannot load OCR model {}: {e}", model_path.display()),
                )
            })?;
        let model_name = model_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "rec.onnx".into());
        Ok(Self {
            session,
            charset,
            model_name,
        })
    }

    pub fn model_name(&self) -> &str {
        &self.model_name
    }

    pub fn recognize_batch(&mut self, crops: &[RgbImage]) -> AppResult<BatchOcrResult> {
        let started = Instant::now();
        if crops.is_empty() {
            return Ok(BatchOcrResult {
                predictions: Vec::new(),
                elapsed_ms: 0.0,
            });
        }

        let (batch_n, batch_w, tensor_data) = build_rec_batch_tensor(crops);
        let input = Tensor::from_array((
            [batch_n, 3_usize, REC_INPUT_HEIGHT as usize, batch_w],
            tensor_data,
        ))
        .map_err(|e| AppError::new("Internal", &format!("Cannot build OCR input tensor: {e}")))?;

        let outputs = self
            .session
            .run(ort::inputs![input])
            .map_err(|e| AppError::new("Internal", &format!("OCR inference failed: {e}")))?;

        let (shape, logits) = outputs[0].try_extract_tensor::<f32>().map_err(|e| {
            AppError::new("Internal", &format!("Cannot read OCR output tensor: {e}"))
        })?;

        if shape.len() != 3 || shape[0] < 0 || shape[1] < 0 || shape[2] <= 0 {
            return Err(AppError::new(
                "Internal",
                &format!("Unexpected OCR output shape: {shape:?}"),
            ));
        }

        let n = shape[0] as usize;
        let timesteps = shape[1] as usize;
        let num_classes = shape[2] as usize;
        let sample_len = timesteps
            .checked_mul(num_classes)
            .ok_or_else(|| AppError::new("Internal", "OCR output shape overflow"))?;
        let total_len = n
            .checked_mul(sample_len)
            .ok_or_else(|| AppError::new("Internal", "OCR output size overflow"))?;
        if logits.len() < total_len {
            return Err(AppError::new(
                "Internal",
                "OCR output tensor shorter than reported shape",
            ));
        }

        let mut predictions = Vec::with_capacity(n);
        for b in 0..n {
            let offset = b * sample_len;
            let sample = &logits[offset..offset + sample_len];
            predictions.push(ctc_greedy_decode(
                sample,
                timesteps,
                num_classes,
                &self.charset,
            ));
        }

        Ok(BatchOcrResult {
            predictions,
            elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
        })
    }
}

/// Preprocesses crops into a single NCHW BGR tensor normalized to `[-1.0, 1.0]`.
/// Tightly trims empty dark margins horizontally while preserving small padding so the
/// dynamic batch width stays minimal (faster inference!).
fn build_rec_batch_tensor(crops: &[RgbImage]) -> (usize, usize, Vec<f32>) {
    let mut prepared: Vec<RgbImage> = Vec::with_capacity(crops.len());
    let mut max_w = 48_u32;

    for crop in crops {
        let trimmed = trim_horizontal_dark_margins(crop);
        let aspect = trimmed.width() as f32 / trimmed.height().max(1) as f32;
        let resized_w = ((REC_INPUT_HEIGHT as f32 * aspect).ceil() as u32).clamp(24, REC_MAX_WIDTH);
        let resized =
            image::imageops::resize(&trimmed, resized_w, REC_INPUT_HEIGHT, FilterType::Triangle);
        max_w = max_w.max(resized_w);
        prepared.push(resized);
    }

    // Round width up to multiple of 8 for SIMD/Conv efficiency.
    let batch_w = (max_w.div_ceil(8) * 8).min(REC_MAX_WIDTH) as usize;
    let batch_n = prepared.len();
    let h = REC_INPUT_HEIGHT as usize;
    let plane = h * batch_w;
    let sample_stride = 3 * plane;
    // Right-padding with dark background (-0.9) matches LoL dark card background cleanly.
    let mut data = vec![-0.9_f32; batch_n * sample_stride];

    for (b, img) in prepared.iter().enumerate() {
        let base = b * sample_stride;
        let copy_w = (img.width() as usize).min(batch_w);
        for y in 0..h {
            let row_off = y * batch_w;
            for x in 0..copy_w {
                let p = img.get_pixel(x as u32, y as u32).0;
                // PaddleOCR Rec expects BGR order normalized via (v/255 - 0.5) / 0.5
                let b_val = (p[2] as f32 / 255.0 - 0.5) * 2.0;
                let g_val = (p[1] as f32 / 255.0 - 0.5) * 2.0;
                let r_val = (p[0] as f32 / 255.0 - 0.5) * 2.0;
                data[base + row_off + x] = b_val;
                data[base + plane + row_off + x] = g_val;
                data[base + 2 * plane + row_off + x] = r_val;
            }
        }
    }

    (batch_n, batch_w, data)
}

fn trim_horizontal_dark_margins(crop: &RgbImage) -> RgbImage {
    let w = crop.width();
    let h = crop.height();
    if w <= 16 || h == 0 {
        return crop.clone();
    }
    let mut min_x = w;
    let mut max_x = 0_u32;
    for x in 0..w {
        let mut col_bright = false;
        for y in 0..h {
            let p = crop.get_pixel(x, y).0;
            if p[0].max(p[1]).max(p[2]) >= 85 {
                col_bright = true;
                break;
            }
        }
        if col_bright {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
        }
    }
    if min_x >= max_x {
        return crop.clone();
    }
    let pad = (h / 2).max(6);
    let x0 = min_x.saturating_sub(pad);
    let x1 = (max_x + 1 + pad).min(w);
    let out_w = x1.saturating_sub(x0).max(1);
    let mut out = RgbImage::new(out_w, h);
    for y in 0..h {
        for dx in 0..out_w {
            out.put_pixel(dx, y, *crop.get_pixel(x0 + dx, y));
        }
    }
    out
}

fn ctc_greedy_decode(
    sample: &[f32],
    timesteps: usize,
    num_classes: usize,
    charset: &[String],
) -> OcrPrediction {
    let mut text = String::new();
    let mut conf_sum = 0.0_f32;
    let mut conf_cnt = 0_u32;
    let mut prev_idx = 0_usize;

    for t in 0..timesteps {
        let row = &sample[t * num_classes..(t + 1) * num_classes];
        let mut best_idx = 0_usize;
        let mut best_val = f32::NEG_INFINITY;
        for (i, &v) in row.iter().enumerate() {
            if v > best_val {
                best_val = v;
                best_idx = i;
            }
        }

        if best_idx != 0 && best_idx != prev_idx {
            // Index 0 is CTC blank; charset entries occupy 1..=charset.len(), trailing space after.
            if let Some(ch) = charset.get(best_idx - 1) {
                text.push_str(ch);
            } else if best_idx == charset.len() + 1 {
                text.push(' ');
            }
            // Output may already be softmax probabilities (0..1) or raw logits.
            let prob = if (0.0..=1.001).contains(&best_val) {
                best_val
            } else {
                1.0 / (1.0 + (-best_val).exp())
            };
            conf_sum += prob;
            conf_cnt += 1;
        }
        prev_idx = best_idx;
    }

    OcrPrediction {
        text: text.trim().to_string(),
        confidence: if conf_cnt > 0 {
            conf_sum / conf_cnt as f32
        } else {
            0.0
        },
    }
}

/// Parses either a PaddleOCR `inference.yml` (`character_dict:` list) or a plain one-char-per-line `.txt`.
pub fn load_charset(path: &Path) -> AppResult<Vec<String>> {
    let content = fs::read_to_string(path).map_err(|e| {
        AppError::new(
            "Io",
            &format!("Cannot read OCR dictionary {}: {e}", path.display()),
        )
    })?;

    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("yml") || ext.eq_ignore_ascii_case("yaml"))
    {
        return Ok(parse_paddle_yml_charset(&content));
    }

    Ok(content
        .lines()
        .map(|l| l.trim_end_matches('\r').to_string())
        .filter(|l| !l.is_empty())
        .collect())
}

fn parse_paddle_yml_charset(content: &str) -> Vec<String> {
    let mut in_dict = false;
    let mut dict_indent = 0usize;
    let mut chars = Vec::with_capacity(18_500);

    for raw_line in content.lines() {
        let line = raw_line.trim_end_matches('\r');
        if !in_dict {
            if line.trim() == "character_dict:" {
                in_dict = true;
                dict_indent = line.len() - line.trim_start().len();
            }
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        if !trimmed.starts_with("- ") && trimmed != "-" {
            if indent <= dict_indent {
                break;
            }
            continue;
        }
        let val = trimmed.strip_prefix("- ").unwrap_or("");
        chars.push(unescape_yaml_scalar(val));
    }
    chars
}

fn unescape_yaml_scalar(val: &str) -> String {
    if val.len() >= 2 && val.starts_with('\'') && val.ends_with('\'') {
        return val[1..val.len() - 1].replace("''", "'");
    }
    if val.len() >= 2 && val.starts_with('"') && val.ends_with('"') {
        let inner = &val[1..val.len() - 1];
        return inner
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
            .replace("\\t", "\t");
    }
    val.to_string()
}

pub fn default_model_paths(models_dir: &Path) -> (PathBuf, PathBuf) {
    (
        models_dir.join("ppocrv5_mobile_rec.onnx"),
        models_dir.join("ppocrv5_mobile_rec.yml"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::augment::geometry::{CardLayout, crop_rgb, title_rects};

    #[test]
    fn benchmark_both_onnx_models_on_real_zh_tw_screenshot() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata/augment-ocr");
        let img_path = root.join("zh-tw-prismatic-3cards.jpg");
        if !img_path.is_file() {
            return;
        }
        let img = image::open(&img_path).unwrap().to_rgb8();
        let rects = title_rects(img.width(), img.height(), CardLayout::Three, 0);
        let crops: Vec<RgbImage> = rects.iter().map(|&r| crop_rgb(&img, r)).collect();

        for (model_file, yml_file) in [
            ("ppocrv5_mobile_rec.onnx", "ppocrv5_mobile_rec.yml"),
            ("cht_ppocrv3_mobile_rec.onnx", "cht_ppocrv3_mobile_rec.yml"),
        ] {
            let mp = root.join("models").join(model_file);
            let yp = root.join("models").join(yml_file);
            if !mp.is_file() || !yp.is_file() {
                continue;
            }
            let mut engine = OnnxRecEngine::load(&mp, &yp).unwrap();
            // Warmup + 3 timed runs
            let warm = engine.recognize_batch(&crops).unwrap();
            let run1 = engine.recognize_batch(&crops).unwrap();
            let run2 = engine.recognize_batch(&crops).unwrap();
            eprintln!(
                "=== {} (charset={}) === warmup={:.1}ms, run1={:.1}ms, run2={:.1}ms",
                model_file,
                engine.charset.len(),
                warm.elapsed_ms,
                run1.elapsed_ms,
                run2.elapsed_ms
            );
            for (i, p) in run1.predictions.iter().enumerate() {
                eprintln!("  Card {i}: '{}' (conf={:.3})", p.text, p.confidence);
            }
        }
    }
}
