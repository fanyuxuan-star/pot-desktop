//! Small CPU painter for Pot's egui meshes. Pixel centers and half-open spans
//! ensure that two adjacent triangles never double-blend a shared edge.
use eframe::egui::{
    epaint::{ClippedPrimitive, Primitive, Vertex, WHITE_UV},
    Color32, ImageData, TextureId, TexturesDelta,
};
use std::collections::HashMap;
type Rgba = [f32; 4];
struct Texture {
    width: usize,
    pixels: Vec<Color32>,
}
fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
}
fn channels(c: Color32) -> Rgba {
    c.to_array().map(f32::from)
}
impl Texture {
    fn sample(&self, u: f32, v: f32) -> Rgba {
        let w = self.width;
        let h = self.pixels.len() / w;
        let x = (u * w as f32 - 0.5).clamp(0., (w - 1) as f32);
        let y = (v * h as f32 - 0.5).clamp(0., (h - 1) as f32);
        let i = x as usize;
        let j = y as usize;
        let row = |k: usize| {
            let a = channels(self.pixels[k * w + i]);
            let b = channels(self.pixels[k * w + (i + 1).min(w - 1)]);
            mix(a, b, x - i as f32)
        };
        mix(row(j), row((j + 1).min(h - 1)), y - j as f32)
    }
}
#[derive(Default)]
pub struct Painter {
    textures: HashMap<TextureId, Texture>,
    pub pixels: Vec<u32>,
}
fn bgr([r, g, b, _]: [u8; 4]) -> u32 {
    u32::from_le_bytes([b, g, r, 0])
}
fn over(dst: &mut u32, c: Rgba) {
    let f = 1. - c[3] / 255.;
    let [b, g, r, _] = dst.to_le_bytes();
    *dst = bgr([
        (c[0] + f * r as f32 + 0.5) as u8,
        (c[1] + f * g as f32 + 0.5) as u8,
        (c[2] + f * b as f32 + 0.5) as u8,
        255,
    ]);
}
fn first(x: f32) -> usize {
    (x - 0.5).ceil() as usize
}
fn triangle(
    buf: &mut [u32],
    stride: usize,
    clip: [usize; 4],
    tex: &Texture,
    mut vertices: [Vertex; 3],
    scale: f32,
) {
    for v in &mut vertices {
        v.pos.x *= scale;
        v.pos.y *= scale;
    }
    vertices.sort_unstable_by(|a, b| a.pos.y.total_cmp(&b.pos.y));
    let [a, b, c] = vertices;
    let ab = b.pos - a.pos;
    let ac = c.pos - a.pos;
    let area = ab.x * ac.y - ab.y * ac.x;
    if area.abs() < 1e-6 {
        return;
    }
    let uniform = a.color == b.color && a.color == c.color;
    let solid = a.uv == WHITE_UV && b.uv == WHITE_UV && c.uv == WHITE_UV;
    let fill = solid && uniform && a.color.a() == 255;
    let [ca, cb, cc] = vertices.map(|v| channels(v.color));
    let uvb = b.uv - a.uv;
    let uvc = c.uv - a.uv;
    for y in first(a.pos.y).max(clip[1])..first(c.pos.y).min(clip[3]) {
        let py = y as f32 + 0.5;
        let dy = py - a.pos.y;
        let x0 = a.pos.x + ac.x * (dy / ac.y);
        let x1 = if py < b.pos.y {
            a.pos.x + ab.x * (dy / ab.y)
        } else {
            b.pos.x + (c.pos.x - b.pos.x) * ((py - b.pos.y) / (c.pos.y - b.pos.y))
        };
        let start = first(x0.min(x1)).max(clip[0]);
        let end = first(x0.max(x1)).min(clip[2]);
        if start >= end {
            continue;
        }
        let span = &mut buf[y * stride + start..y * stride + end];
        if fill {
            span.fill(bgr(a.color.to_array()));
            continue;
        }
        for (x, dst) in (start..end).zip(span) {
            let dx = x as f32 + 0.5 - a.pos.x;
            let wb = (dx * ac.y - dy * ac.x) / area;
            let wc = (dy * ab.x - dx * ab.y) / area;
            let mut color = if uniform {
                ca
            } else {
                std::array::from_fn(|i| ca[i] + wb * (cb[i] - ca[i]) + wc * (cc[i] - ca[i]))
            };
            if !solid {
                let uv = a.uv + uvb * wb + uvc * wc;
                let mask = tex.sample(uv.x, uv.y);
                for i in 0..4 {
                    color[i] *= mask[i] / 255.;
                }
            }
            over(dst, color);
        }
    }
}
impl Painter {
    pub fn paint(
        &mut self,
        width: usize,
        height: usize,
        scale: f32,
        delta: TexturesDelta,
        shapes: Vec<ClippedPrimitive>,
    ) {
        for (id, change) in delta.set {
            let w = change.image.width();
            let pixels = match change.image {
                ImageData::Color(c) => c.pixels.clone(),
                ImageData::Font(f) => f.srgba_pixels(None).collect(),
            };
            if let Some([x, y]) = change.pos {
                if let Some(t) = self.textures.get_mut(&id) {
                    for (j, row) in pixels.chunks_exact(w).enumerate() {
                        let off = (y + j) * t.width + x;
                        t.pixels[off..off + w].copy_from_slice(row);
                    }
                }
            } else {
                self.textures.insert(id, Texture { width: w, pixels });
            }
        }
        self.pixels.resize(width * height, 0);
        self.pixels.fill(0);
        for shape in shapes {
            let Primitive::Mesh(mesh) = shape.primitive else {
                continue;
            };
            let Some(t) = self.textures.get(&mesh.texture_id) else {
                continue;
            };
            let r = shape.clip_rect;
            let clip = [
                (r.min.x * scale).round() as usize,
                (r.min.y * scale).round() as usize,
                ((r.max.x * scale).round() as usize).min(width),
                ((r.max.y * scale).round() as usize).min(height),
            ];
            for face in mesh.indices.chunks_exact(3) {
                let v = std::array::from_fn(|i| mesh.vertices[face[i] as usize]);
                triangle(&mut self.pixels, width, clip, t, v, scale);
            }
        }
        for id in delta.free {
            self.textures.remove(&id);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_edge_and_clip() {
        let mut buf = [0; 16];
        let tex = Texture {
            width: 1,
            pixels: vec![Color32::WHITE],
        };
        let v = |x, y| Vertex {
            pos: eframe::egui::pos2(x, y),
            uv: WHITE_UV,
            color: Color32::from_rgba_premultiplied(128, 0, 0, 128),
        };
        let (a, b, c, d) = (v(0., 0.), v(4., 0.), v(4., 4.), v(0., 4.));
        for tri in [[a, b, c], [a, d, c]] {
            triangle(&mut buf, 4, [1, 1, 3, 3], &tex, tri, 1.);
        }
        assert_eq!(buf.iter().filter(|&&p| p == 0x800000).count(), 4);
        assert_eq!(buf.iter().filter(|&&p| p == 0).count(), 12);
    }
}
