//! Lazy, cached SVG/PNG icon loader for `.desktop` applications.
//!
//! Resolves icon names against `breeze-dark`, `hicolor`, and `pixmaps` in `XDG_DATA_DIRS`,
//! decoding only visible rows on demand into ARGB32 Cairo ImageSurfaces.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use cairo::{Format, ImageSurface};

pub struct IconCache {
    search_dirs: Vec<PathBuf>,
    cache: HashMap<String, Option<ImageSurface>>,
}

impl IconCache {
    pub fn new() -> Self {
        let mut search_dirs = Vec::new();
        let home = PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()));
        let mut data_roots = vec![
            env::var("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| home.join(".local/share")),
        ];
        let xdg_dirs = env::var("XDG_DATA_DIRS")
            .unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
        for p in xdg_dirs.split(':') {
            if !p.is_empty() {
                data_roots.push(PathBuf::from(p));
            }
        }

        let subdirs = [
            "icons/breeze-dark/apps/48",
            "icons/breeze-dark/apps/32",
            "icons/breeze-dark/apps/64",
            "icons/breeze-dark/actions/32",
            "icons/breeze-dark/preferences/32",
            "icons/breeze-dark/preferences/22",
            "icons/breeze-dark/devices/32",
            "icons/hicolor/scalable/apps",
            "icons/hicolor/48x48/apps",
            "icons/hicolor/64x64/apps",
            "icons/hicolor/32x32/apps",
            "icons/hicolor/128x128/apps",
            "icons/hicolor/256x256/apps",
            "icons/Adwaita/scalable/apps",
            "pixmaps",
        ];

        for root in &data_roots {
            for sub in &subdirs {
                let d = root.join(sub);
                if d.is_dir() {
                    search_dirs.push(d);
                }
            }
        }

        Self {
            search_dirs,
            cache: HashMap::new(),
        }
    }

    pub fn get(&mut self, name: &str, size: i32) -> Option<&ImageSurface> {
        if name.is_empty() {
            return None;
        }
        if !self.cache.contains_key(name) {
            let surf = self.resolve_path(name).and_then(|p| decode_icon(&p, size));
            self.cache.insert(name.to_string(), surf);
        }
        self.cache.get(name).and_then(|o| o.as_ref())
    }

    fn resolve_path(&self, name: &str) -> Option<PathBuf> {
        let direct = Path::new(name);
        if direct.is_absolute() && direct.is_file() {
            return Some(direct.to_path_buf());
        }
        for dir in &self.search_dirs {
            for ext in ["svg", "png"] {
                let cand = dir.join(format!("{name}.{ext}"));
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
        None
    }
}

fn decode_icon(path: &Path, size: i32) -> Option<ImageSurface> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "svg" => decode_svg(path, size),
        "png" => decode_png(path, size),
        _ => None,
    }
}

fn decode_svg(path: &Path, size: i32) -> Option<ImageSurface> {
    let data = fs::read(path).ok()?;
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(&data, &opt).ok()?;
    let sz = tree.size();
    if sz.width() <= 0.0 || sz.height() <= 0.0 {
        return None;
    }
    let scale = (size as f32 / sz.width()).min(size as f32 / sz.height());
    let w = size as u32;
    let h = size as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let dx = (size as f32 - sz.width() * scale) * 0.5;
    let dy = (size as f32 - sz.height() * scale) * 0.5;
    let xf = resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy);
    resvg::render(&tree, xf, &mut pixmap.as_mut());

    // Convert premultiplied RGBA (tiny-skia) -> premultiplied BGRA (Cairo ARGB32 on little-endian)
    let mut buf = pixmap.take();
    for px in buf.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let stride = Format::ARgb32.stride_for_width(w).ok()?;
    ImageSurface::create_for_data(buf, Format::ARgb32, size, size, stride).ok()
}

fn decode_png(path: &Path, size: i32) -> Option<ImageSurface> {
    let file = fs::File::open(path).ok()?;
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut raw = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut raw).ok()?;
    let src_w = info.width as i32;
    let src_h = info.height as i32;
    if src_w <= 0 || src_h <= 0 {
        return None;
    }

    let mut argb = vec![0u8; (src_w * src_h * 4) as usize];
    match info.color_type {
        png::ColorType::Rgba => {
            for (s, d) in raw[..info.buffer_size()]
                .chunks_exact(4)
                .zip(argb.chunks_exact_mut(4))
            {
                let a = s[3] as u16;
                d[0] = ((s[2] as u16 * a) / 255) as u8;
                d[1] = ((s[1] as u16 * a) / 255) as u8;
                d[2] = ((s[0] as u16 * a) / 255) as u8;
                d[3] = s[3];
            }
        }
        png::ColorType::Rgb => {
            for (s, d) in raw[..info.buffer_size()]
                .chunks_exact(3)
                .zip(argb.chunks_exact_mut(4))
            {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = 255;
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for (s, d) in raw[..info.buffer_size()]
                .chunks_exact(2)
                .zip(argb.chunks_exact_mut(4))
            {
                let a = s[1] as u16;
                let g = ((s[0] as u16 * a) / 255) as u8;
                d[0] = g;
                d[1] = g;
                d[2] = g;
                d[3] = s[1];
            }
        }
        png::ColorType::Grayscale => {
            for (&g, d) in raw[..info.buffer_size()].iter().zip(argb.chunks_exact_mut(4)) {
                d[0] = g;
                d[1] = g;
                d[2] = g;
                d[3] = 255;
            }
        }
        _ => return None,
    }

    let stride = Format::ARgb32.stride_for_width(src_w as u32).ok()?;
    let src_surf = ImageSurface::create_for_data(argb, Format::ARgb32, src_w, src_h, stride).ok()?;

    if src_w == size && src_h == size {
        return Some(src_surf);
    }

    let dst = ImageSurface::create(Format::ARgb32, size, size).ok()?;
    let cr = cairo::Context::new(&dst).ok()?;
    let scale = (size as f64 / src_w as f64).min(size as f64 / src_h as f64);
    let dx = (size as f64 - src_w as f64 * scale) * 0.5;
    let dy = (size as f64 - src_h as f64 * scale) * 0.5;
    cr.translate(dx, dy);
    cr.scale(scale, scale);
    let _ = cr.set_source_surface(&src_surf, 0.0, 0.0);
    let _ = cr.paint();
    drop(cr);
    Some(dst)
}
