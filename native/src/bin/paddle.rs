//! On-demand PP-OCRv5 mobile (English). WinML and both graphs live only in this worker.
use image::{
    imageops::{crop_imm, resize, FilterType::Triangle},
    RgbImage,
};
use serde_json::{json, Value};
use std::{fs, path::Path};
use windows::{
    core::{Interface, HSTRING},
    Win32::System::WinRT::*,
    AI::MachineLearning::*,
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
struct Graph {
    session: LearningModelSession,
    input: HSTRING,
    output: HSTRING,
}
impl Graph {
    fn load(file: &str) -> R<Self> {
        let path = std::env::current_dir()?.join(file);
        let m = LearningModel::LoadFromFilePath(&HSTRING::from(path.as_os_str()))?;
        let input = m.InputFeatures()?.GetAt(0)?.Name()?;
        let output = m.OutputFeatures()?.GetAt(0)?.Name()?;
        Ok(Self {
            session: LearningModelSession::CreateFromModel(&m)?,
            input,
            output,
        })
    }
    fn run(&self, image: &RgbImage, width: u32, det: bool) -> R<Vec<f32>> {
        let h = image.height();
        let mut data = vec![0f32; (3 * h * width) as usize];
        for (x, y, p) in image.enumerate_pixels() {
            for c in 0..3 {
                let v = p[2 - c] as f32 / 255.;
                data[(c * h as usize + y as usize) * width as usize + x as usize] = if det {
                    (v - [0.485, 0.456, 0.406][c]) / [0.229, 0.224, 0.225][c]
                } else {
                    2. * v - 1.
                };
            }
        }
        let b = LearningModelBinding::CreateFromSession(&self.session)?;
        let t =
            TensorFloat::CreateFromShapeArrayAndDataArray(&[1, 3, h as i64, width as i64], &data)?;
        b.Bind(&self.input, &t)?;
        let r = self.session.Evaluate(&b, &HSTRING::new())?;
        let out: TensorFloat = r.Outputs()?.Lookup(&self.output)?.cast()?;
        let view = out.GetAsVectorView()?;
        let mut v = vec![0.; view.Size()? as usize];
        view.GetMany(0, &mut v)?;
        Ok(v)
    }
}
// Connected components of the DB probability map. Axis-aligned crops for desktop text.
fn regions(mut map: Vec<f32>, w: usize, h: usize) -> Vec<[usize; 4]> {
    let mut boxes = Vec::new();
    for i in 0..w * h {
        if map[i] < 0.30 {
            continue;
        }
        let (mut l, mut r, mut t, mut b) = (i % w, i % w, i / w, i / w);
        let mut todo = vec![i];
        let mut sum = map[i];
        let mut count = 1;
        map[i] = 0.;
        while let Some(pos) = todo.pop() {
            let (x, y) = (pos % w, pos / w);
            l = l.min(x);
            r = r.max(x);
            t = t.min(y);
            b = b.max(y);
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let at = yy * w + xx;
                    if map[at] >= 0.3 {
                        sum += map[at];
                        count += 1;
                        map[at] = 0.;
                        todo.push(at)
                    }
                }
            }
        }
        if r - l < 3 || b - t < 2 || count < 12 || sum / (count as f32) < 0.55 {
            continue;
        }
        let pad = ((b - t + 1) * 2 / 3).max(2);
        boxes.push([
            l.saturating_sub(pad),
            t.saturating_sub(pad),
            (r + pad + 1).min(w),
            (b + pad + 1).min(h),
        ]);
    }
    boxes.sort_by_key(|a| (a[1], a[0]));
    boxes
}
fn read_text(path: &Path) -> R<String> {
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode()?.to_rgb8();
    let (iw, ih) = image.dimensions();
    let ratio = (960. / iw.max(ih) as f32).min(2.);
    let dim = |n: u32| ((n as f32 * ratio / 32.).round() as u32).max(1) * 32;
    let (w, h) = (dim(iw), dim(ih));
    let probs = Graph::load("det.onnx")?.run(&resize(&image, w, h, Triangle), w, true)?;
    if probs.len() != (w * h) as usize {
        return Err("unexpected detector output".into());
    }
    let mut boxes = regions(probs, w as usize, h as usize);
    if boxes.is_empty() && iw > ih * 2 {
        boxes.push([0, 0, w as usize, h as usize])
    }
    let yml = fs::read_to_string("rec.yml")?;
    let mut alphabet = vec![String::new()];
    for line in yml
        .split_once("character_dict:")
        .ok_or("missing dictionary")?
        .1
        .lines()
    {
        if let Some(c) = line.strip_prefix("  - ") {
            alphabet.push(if c.starts_with('\'') {
                c[1..c.len() - 1].replace("''", "'")
            } else {
                c.into()
            });
        }
    }
    alphabet.push(" ".into());
    let model = Graph::load("rec.onnx")?;
    let mut lines = vec![];
    for [l, t, r, b] in boxes.into_iter().take(160) {
        let sx = |x: usize| x as u32 * iw / w;
        let sy = |y: usize| y as u32 * ih / h;
        let (cw, ch) = (sx(r) - sx(l), sy(b) - sy(t));
        if cw == 0 || ch == 0 {
            continue;
        }
        let line = crop_imm(&image, sx(l), sy(t), cw, ch).to_image();
        let width = (cw * 48 / ch).clamp(8, 2048);
        let out = model.run(
            &resize(&line, width, 48, Triangle),
            width.max(320).next_multiple_of(8),
            false,
        )?;
        if out.len() % alphabet.len() != 0 {
            return Err(format!("CTC shape: {} / {}", out.len(), alphabet.len()).into());
        }
        let mut prev = 0;
        let mut s = String::new();
        let mut score = 0.;
        let mut n = 0;
        for row in out.chunks_exact(alphabet.len()) {
            let (k, &val) = row
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            if k != 0 && k != prev {
                s.push_str(&alphabet[k]);
                score += val;
                n += 1;
            }
            prev = k;
        }
        if n > 0 && score / n as f32 > 0.52 && !s.trim().is_empty() {
            lines.push(s.trim().to_owned())
        }
    }
    if lines.is_empty() {
        return Err("没有检测到英文，请缩小截图范围或改用 Windows OCR".into());
    }
    Ok(lines.join("\n"))
}
fn main() {
    let run = || -> R<String> {
        let msg: Value = serde_json::from_reader(std::io::stdin())?;
        if msg["version"] != 1 || msg["kind"] != "ocr" {
            return Err("expected OCR v1".into());
        }
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        let result = read_text(Path::new(msg["input"].as_str().ok_or("missing input")?));
        unsafe { RoUninitialize() }
        result
    };
    println!(
        "{}",
        match run() {
            Ok(text) => json!({"text":text}),
            Err(e) => json!({"error":format!("Paddle OCR: {e}")}),
        }
    );
}
