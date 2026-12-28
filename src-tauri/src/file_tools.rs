//! 100% offline Multi-Format File Converter & Compressor for the Gemini Island Tray.
//!
//! All heavy work runs on a background blocking thread (`spawn_blocking`) and releases
//! intermediate pixel/file buffers immediately so idle RAM stays well under baseline.
//! Optional `ffmpeg` integration checks system `PATH` once (never bundled).

use crate::gmail::{guess_mime_type, TrayFileItem, TrayProgressPayload};
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType as PngFilterType, PngEncoder};
use image::imageops::FilterType;
use image::{ColorType, DynamicImage, GenericImageView, ImageEncoder, ImageFormat, Rgba, RgbaImage};
use lopdf::dictionary;
use lopdf::{Document, Object, ObjectId, Stream};
use pulldown_cmark::{html as md_html, Options as MdOptions, Parser as MdParser};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

static FFMPEG_AVAILABLE: OnceLock<bool> = OnceLock::new();

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileToolsCapabilities {
    pub ffmpeg_available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertResult {
    pub ok: bool,
    pub output_file: Option<TrayFileItem>,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub saved_bytes: i64,
    pub saved_percent: f64,
    pub summary: String,
    pub error: Option<String>,
}

impl ConvertResult {
    fn err(msg: impl Into<String>, input_bytes: u64) -> Self {
        Self {
            ok: false,
            output_file: None,
            input_bytes,
            output_bytes: 0,
            saved_bytes: 0,
            saved_percent: 0.0,
            summary: String::new(),
            error: Some(msg.into()),
        }
    }

    fn ok(path: PathBuf, input_bytes: u64, summary_prefix: &str) -> Result<Self, String> {
        let meta = fs::metadata(&path).map_err(|e| format!("Failed to inspect output: {e}"))?;
        let output_bytes = meta.len();
        let saved_bytes = input_bytes as i64 - output_bytes as i64;
        let saved_percent = if input_bytes > 0 {
            ((saved_bytes as f64) / (input_bytes as f64)) * 100.0
        } else {
            0.0
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "output".into());
        let mime = guess_mime_type(&path).to_string();
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);

        let item = TrayFileItem {
            id: format!("conv-{now_ms}"),
            path: path.to_string_lossy().into_owned(),
            name,
            size_bytes: output_bytes,
            mime_type: mime,
            exists: true,
            added_at: now_secs,
        };

        Ok(Self {
            ok: true,
            output_file: Some(item),
            input_bytes,
            output_bytes,
            saved_bytes,
            saved_percent,
            summary: summary_prefix.to_string(),
            error: None,
        })
    }
}

fn find_ffmpeg_in_path() -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    let exe_name = if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    for dir in std::env::split_paths(&path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let candidate = dir.join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn check_ffmpeg() -> bool {
    *FFMPEG_AVAILABLE.get_or_init(|| {
        let Some(ffmpeg_path) = find_ffmpeg_in_path() else {
            return false;
        };
        let mut cmd = Command::new(ffmpeg_path);
        cmd.arg("-version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.status().map(|s| s.success()).unwrap_or(false)
    })
}

fn emit_progress(app: Option<&AppHandle>, percent: u8, label: &str) {
    if let Some(app) = app {
        let _ = app.emit(
            "tray_progress",
            TrayProgressPayload {
                phase: "stage".into(),
                percent: percent.min(100),
                label: label.to_string(),
            },
        );
    }
}

fn output_dir() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("gemini-island-converted");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create output folder: {e}"))?;
    Ok(dir)
}

fn timestamp_tag() -> String {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        let st: SYSTEMTIME = unsafe {
            let mut t = std::mem::zeroed();
            GetLocalTime(&mut t);
            t
        };
        return format!(
            "{:04}{:02}{:02}_{:02}{:02}{:02}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
        );
    }
    #[cfg(not(target_os = "windows"))]
    {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("{secs}")
    }
}

fn sanitize_output_stem(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|&c| c != '\0' && !c.is_control())
        .collect();
    let trimmed = cleaned.trim().trim_end_matches(|c| c == '.' || c == ' ');
    let replaced: String = trimmed
        .replace("..", "_")
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let mut base = replaced.trim().trim_end_matches(|c| c == '.' || c == ' ').to_string();
    if base.is_empty() || base == "." || base == ".." {
        base = "converted".to_string();
    }
    let first_seg = base.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    if matches!(
        first_seg.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    ) {
        base = format!("_{base}");
    }
    if base.chars().count() > 150 {
        base = base.chars().take(150).collect();
    }
    base
}

fn unique_output_path(stem: &str, ext: &str) -> Result<PathBuf, String> {
    let dir = output_dir()?;
    let base = sanitize_output_stem(stem);
    let clean_ext = ext.trim_start_matches('.');
    for idx in 0..1000u32 {
        let name = if idx == 0 {
            format!("{base}.{clean_ext}")
        } else {
            format!("{base}_{idx}.{clean_ext}")
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err("Too many converted files with the same name.".into())
}

fn load_image_limited(path: &Path) -> Result<DynamicImage, String> {
    let mut reader = image::ImageReader::open(path)
        .map_err(|e| format!("Couldn't open image: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("Couldn't detect image format: {e}"))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|e| format!("Couldn't decode image: {e}"))
}

fn stem_of(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into())
}

fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Flattens an image with possible transparency onto a solid white RGB background.
fn flatten_to_rgb(img: &DynamicImage) -> image::RgbImage {
    if let Some(rgb) = img.as_rgb8() {
        return rgb.clone();
    }
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut rgb = image::RgbImage::new(w, h);
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = px[3] as u32;
        let inv = 255 - a;
        let r = ((px[0] as u32 * a + 255 * inv) / 255) as u8;
        let g = ((px[1] as u32 * a + 255 * inv) / 255) as u8;
        let b = ((px[2] as u32 * a + 255 * inv) / 255) as u8;
        rgb.put_pixel(x, y, image::Rgb([r, g, b]));
    }
    rgb
}

fn encode_jpeg_quality(img: &DynamicImage, out: &Path, quality: u8) -> Result<(), String> {
    let rgb = flatten_to_rgb(img);
    let (w, h) = rgb.dimensions();
    let file = File::create(out).map_err(|e| format!("Failed to create JPEG: {e}"))?;
    let mut writer = BufWriter::new(file);
    let encoder = JpegEncoder::new_with_quality(&mut writer, quality.clamp(1, 100));
    encoder
        .write_image(rgb.as_raw(), w, h, ColorType::Rgb8.into())
        .map_err(|e| format!("JPEG encode failed: {e}"))?;
    writer.flush().map_err(|e| format!("Flush failed: {e}"))?;
    Ok(())
}

fn encode_png_best(img: &DynamicImage, out: &Path) -> Result<(), String> {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    // Use RGB8 if all pixels are opaque (smaller file size!).
    let opaque = rgba.pixels().all(|p| p[3] == 255);
    let file = File::create(out).map_err(|e| format!("Failed to create PNG: {e}"))?;
    let mut writer = BufWriter::new(file);
    let encoder =
        PngEncoder::new_with_quality(&mut writer, CompressionType::Best, PngFilterType::Adaptive);
    if opaque {
        let rgb = img.to_rgb8();
        encoder
            .write_image(rgb.as_raw(), w, h, ColorType::Rgb8.into())
            .map_err(|e| format!("PNG encode failed: {e}"))?;
    } else {
        encoder
            .write_image(rgba.as_raw(), w, h, ColorType::Rgba8.into())
            .map_err(|e| format!("PNG encode failed: {e}"))?;
    }
    writer.flush().map_err(|e| format!("Flush failed: {e}"))?;
    Ok(())
}

fn encode_ico(img: &DynamicImage, out: &Path) -> Result<(), String> {
    let (w, h) = img.dimensions();
    let fitted = if w > 256 || h > 256 {
        img.resize(256, 256, FilterType::Lanczos3)
    } else {
        img.clone()
    };
    let (fw, fh) = fitted.dimensions();
    let side = fw.max(fh).clamp(16, 256);
    let mut canvas = RgbaImage::from_pixel(side, side, Rgba([0, 0, 0, 0]));
    let off_x = (side - fw) / 2;
    let off_y = (side - fh) / 2;
    image::imageops::overlay(&mut canvas, &fitted.to_rgba8(), off_x as i64, off_y as i64);

    let frame = IcoFrame::as_png(canvas.as_raw(), side, side, ColorType::Rgba8.into())
        .map_err(|e| format!("ICO frame error: {e}"))?;
    let file = File::create(out).map_err(|e| format!("Failed to create ICO: {e}"))?;
    let encoder = IcoEncoder::new(BufWriter::new(file));
    encoder
        .encode_images(&[frame])
        .map_err(|e| format!("ICO encode failed: {e}"))?;
    Ok(())
}

fn resize_if_larger(img: DynamicImage, max_side: u32) -> DynamicImage {
    let (w, h) = img.dimensions();
    if w > max_side || h > max_side {
        img.resize(max_side, max_side, FilterType::Lanczos3)
    } else {
        img
    }
}

fn convert_image(path: &Path, action: &str, app: Option<&AppHandle>) -> Result<(PathBuf, String), String> {
    emit_progress(app, 20, "Decoding image…");
    let img = load_image_limited(path)?;
    let stem = stem_of(path);
    let orig_ext = ext_lower(path);

    emit_progress(app, 55, "Encoding…");
    let (out, summary) = match action {
        "img_to_jpg" => {
            let p = unique_output_path(&stem, "jpg")?;
            encode_jpeg_quality(&img, &p, 88)?;
            (p, "Converted to JPG")
        }
        "img_to_png" => {
            let p = unique_output_path(&stem, "png")?;
            encode_png_best(&img, &p)?;
            (p, "Converted to PNG")
        }
        "img_to_webp" => {
            let p = unique_output_path(&stem, "webp")?;
            img.save_with_format(&p, ImageFormat::WebP)
                .map_err(|e| format!("WebP encode failed: {e}"))?;
            (p, "Converted to WebP")
        }
        "img_to_bmp" => {
            let p = unique_output_path(&stem, "bmp")?;
            let rgb = DynamicImage::ImageRgb8(flatten_to_rgb(&img));
            rgb.save_with_format(&p, ImageFormat::Bmp)
                .map_err(|e| format!("BMP encode failed: {e}"))?;
            (p, "Converted to BMP")
        }
        "img_to_ico" => {
            let p = unique_output_path(&stem, "ico")?;
            encode_ico(&img, &p)?;
            (p, "Converted to ICO")
        }
        "compress_img_balanced" | "compress_img_compact" | "compress_img_webmax" => {
            let (quality, resize_max, label, tag) = match action {
                "compress_img_compact" => (55u8, None, "Compressed (Compact)", "compact"),
                "compress_img_webmax" => (78u8, Some(1920u32), "Compressed (Web Max)", "web"),
                _ => (75u8, None, "Compressed (Balanced)", "compressed"),
            };
            let work = match resize_max {
                Some(m) => resize_if_larger(img, m),
                None => img,
            };
            let target_ext = match orig_ext.as_str() {
                "jpg" | "jpeg" => "jpg",
                "webp" => "webp",
                "png" => "png",
                _ => "jpg",
            };
            let p = unique_output_path(&format!("{stem}_{tag}"), target_ext)?;
            match target_ext {
                "jpg" => encode_jpeg_quality(&work, &p, quality)?,
                "png" => encode_png_best(&work, &p)?,
                "webp" => {
                    work.save_with_format(&p, ImageFormat::WebP)
                        .map_err(|e| format!("WebP compress failed: {e}"))?;
                }
                _ => unreachable!(),
            }
            drop(work);
            (p, label)
        }
        _ => return Err(format!("Unknown image action: {action}")),
    };
    emit_progress(app, 95, "Finalizing…");
    Ok((out, summary.to_string()))
}

fn images_to_pdf(paths: &[PathBuf], app: Option<&AppHandle>) -> Result<(PathBuf, String), String> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut page_ids: Vec<ObjectId> = Vec::with_capacity(paths.len());

    let total = paths.len().max(1);
    for (idx, path) in paths.iter().enumerate() {
        let pct = 15 + (((idx as f64) / (total as f64)) * 70.0) as u8;
        emit_progress(app, pct, &format!("Adding image {} of {}…", idx + 1, total));

        let img = load_image_limited(path)?;
        let rgb = flatten_to_rgb(&img);
        drop(img);
        let (pw, ph) = rgb.dimensions();

        // Encode cleanly as high-quality JPEG inside PDF XObject (tiny & universally supported).
        let mut jpeg_bytes = Vec::new();
        {
            let encoder = JpegEncoder::new_with_quality(&mut jpeg_bytes, 88);
            encoder
                .write_image(rgb.as_raw(), pw, ph, ColorType::Rgb8.into())
                .map_err(|e| format!("PDF image encode failed: {e}"))?;
        }
        drop(rgb);

        // Size page in points (fit cleanly inside A4/Letter proportion, 72 DPI baseline capped at 842pt).
        let max_pt = 842.0f32;
        let scale = (max_pt / pw.max(ph).max(1) as f32).min(1.0);
        let page_w = (pw as f32 * scale).max(72.0);
        let page_h = (ph as f32 * scale).max(72.0);

        let img_stream = Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => pw as i64,
                "Height" => ph as i64,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
                "Filter" => "DCTDecode",
            },
            jpeg_bytes,
        );
        let img_id = doc.add_object(img_stream);

        let content_bytes = format!("q {page_w:.2} 0 0 {page_h:.2} 0 0 cm /Im0 Do Q").into_bytes();
        let content_id = doc.add_object(Stream::new(dictionary! {}, content_bytes));

        let resources_id = doc.add_object(dictionary! {
            "XObject" => dictionary! {
                "Im0" => img_id,
            }
        });

        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), Object::Real(page_w), Object::Real(page_h)],
            "Resources" => resources_id,
            "Contents" => content_id,
        });
        page_ids.push(page_id);
    }

    let kids: Vec<Object> = page_ids.iter().copied().map(Object::Reference).collect();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => page_ids.len() as i64,
        }),
    );

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.compress();

    let stem = if paths.len() == 1 {
        stem_of(&paths[0])
    } else {
        format!("images_{}", timestamp_tag())
    };
    let out = unique_output_path(&stem, "pdf")?;
    emit_progress(app, 94, "Saving PDF…");
    doc.save(&out)
        .map_err(|e| format!("Failed to save PDF: {e}"))?;

    let summary = if paths.len() == 1 {
        "Converted to PDF".to_string()
    } else {
        format!("Combined {} images → PDF", paths.len())
    };
    Ok((out, summary))
}

fn compress_pdf(path: &Path, app: Option<&AppHandle>) -> Result<(PathBuf, String), String> {
    emit_progress(app, 25, "Reading PDF structure…");
    let mut doc = Document::load(path).map_err(|e| format!("Couldn't open PDF: {e}"))?;
    emit_progress(app, 55, "Optimizing streams & pruning…");
    doc.prune_objects();
    doc.delete_zero_length_streams();
    doc.compress();
    doc.renumber_objects();

    let out = unique_output_path(&format!("{}_compressed", stem_of(path)), "pdf")?;
    emit_progress(app, 90, "Writing compressed PDF…");
    doc.save(&out)
        .map_err(|e| format!("Failed to save compressed PDF: {e}"))?;
    Ok((out, "Compressed PDF".to_string()))
}

fn collect_inherited_page_attrs(
    doc: &Document,
    page_id: ObjectId,
) -> Vec<(Vec<u8>, Object)> {
    const INHERITABLE: &[&[u8]] = &[b"MediaBox", b"CropBox", b"Resources", b"Rotate"];
    let mut found: Vec<(Vec<u8>, Object)> = Vec::new();
    let mut seen_keys: HashSet<Vec<u8>> = HashSet::new();
    let mut cur_id = Some(page_id);
    let mut depth = 0usize;
    while let Some(id) = cur_id {
        if depth > 64 {
            break;
        }
        depth += 1;
        let Ok(dict) = doc.get_dictionary(id) else {
            break;
        };
        for &key in INHERITABLE {
            if !seen_keys.contains(key) {
                if let Ok(val) = dict.get(key) {
                    seen_keys.insert(key.to_vec());
                    found.push((key.to_vec(), val.clone()));
                }
            }
        }
        cur_id = dict.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    }
    found
}

fn merge_pdfs(paths: &[PathBuf], app: Option<&AppHandle>) -> Result<(PathBuf, String), String> {
    if paths.len() < 2 {
        return Err("Drop at least 2 PDFs to merge.".into());
    }
    let mut max_id = 1u32;
    let mut doc_objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    // Preserve exact document & page order (never rely on BTreeMap<ObjectId> order).
    let mut all_pages: Vec<(ObjectId, lopdf::Dictionary)> = Vec::new();

    let total = paths.len();
    for (idx, path) in paths.iter().enumerate() {
        let pct = 10 + (((idx as f64) / (total as f64)) * 65.0) as u8;
        emit_progress(app, pct, &format!("Loading PDF {} of {}…", idx + 1, total));

        let mut doc = Document::load(path)
            .map_err(|e| format!("Couldn't load {}: {e}", path.display()))?;
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;

        let pages = doc.get_pages(); // BTreeMap<page_num, ObjectId>
        for (_, page_id) in pages {
            if let Ok(mut dict) = doc.get_dictionary(page_id).cloned() {
                for (k, v) in collect_inherited_page_attrs(&doc, page_id) {
                    if !dict.has(&k) {
                        dict.set(k, v);
                    }
                }
                all_pages.push((page_id, dict));
            }
        }
        doc_objects.extend(doc.objects);
    }

    emit_progress(app, 82, "Merging pages…");
    let mut merged = Document::with_version("1.5");
    let mut catalog_object: Option<(ObjectId, Object)> = None;
    let mut pages_id_opt: Option<ObjectId> = None;

    for (object_id, object) in doc_objects {
        match object.type_name().unwrap_or(b"") {
            b"Catalog" => {
                if catalog_object.is_none() {
                    catalog_object = Some((object_id, object));
                }
            }
            b"Pages" => {
                if pages_id_opt.is_none() {
                    pages_id_opt = Some(object_id);
                }
            }
            b"Page" | b"Outlines" | b"Outline" => {}
            _ => {
                merged.objects.insert(object_id, object);
            }
        }
    }

    let Some(pages_id) = pages_id_opt else {
        return Err("Failed to locate PDF Pages root.".into());
    };
    let Some((catalog_id, catalog_obj)) = catalog_object else {
        return Err("Failed to locate PDF Catalog root.".into());
    };

    let mut page_refs: Vec<Object> = Vec::with_capacity(all_pages.len());
    for (page_id, mut dict) in all_pages {
        dict.set("Parent", pages_id);
        merged.objects.insert(page_id, Object::Dictionary(dict));
        page_refs.push(Object::Reference(page_id));
    }

    let mut pages_dict = lopdf::Dictionary::new();
    pages_dict.set("Type", "Pages");
    pages_dict.set("Count", page_refs.len() as i64);
    pages_dict.set("Kids", page_refs);
    merged
        .objects
        .insert(pages_id, Object::Dictionary(pages_dict));

    let mut catalog_dict = catalog_obj
        .as_dict()
        .cloned()
        .map_err(|_| "Invalid PDF Catalog dictionary.".to_string())?;
    catalog_dict.set("Pages", pages_id);
    catalog_dict.remove(b"Outlines");
    merged
        .objects
        .insert(catalog_id, Object::Dictionary(catalog_dict));

    merged.trailer.set("Root", catalog_id);
    merged.max_id = merged.objects.keys().map(|(id, _)| *id).max().unwrap_or(1);
    merged.renumber_objects();
    merged.compress();

    let out = unique_output_path(&format!("merged_{}", timestamp_tag()), "pdf")?;
    emit_progress(app, 95, "Saving merged PDF…");
    merged
        .save(&out)
        .map_err(|e| format!("Failed to save merged PDF: {e}"))?;
    Ok((out, format!("Merged {} PDFs", paths.len())))
}

// ============================================================================
// RFC 4180 CSV <-> JSON Helpers (Zero Extra Crates)
// ============================================================================

fn parse_csv(input: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' if field.is_empty() => in_quotes = true,
                ',' => {
                    row.push(std::mem::take(&mut field));
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    if !(row.len() == 1 && row[0].is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    if !(row.len() == 1 && row[0].is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                _ => field.push(c),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn csv_escape(val: &str) -> String {
    if val.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", val.replace('"', "\"\""))
    } else {
        val.to_string()
    }
}

fn csv_to_json(path: &Path, app: Option<&AppHandle>) -> Result<(PathBuf, String), String> {
    emit_progress(app, 30, "Parsing CSV…");
    let raw = fs::read_to_string(path).map_err(|e| format!("Couldn't read CSV: {e}"))?;
    let rows = parse_csv(raw.strip_prefix('\u{feff}').unwrap_or(&raw));
    if rows.is_empty() {
        return Err("CSV file is empty.".into());
    }
    let headers = &rows[0];
    let mut records: Vec<serde_json::Map<String, serde_json::Value>> =
        Vec::with_capacity(rows.len().saturating_sub(1));

    for r in rows.iter().skip(1) {
        let mut obj = serde_json::Map::new();
        let mut header_counts: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        for (i, h) in headers.iter().enumerate() {
            let base_key = if h.trim().is_empty() {
                format!("column_{}", i + 1)
            } else {
                h.trim().to_string()
            };
            let count = header_counts.entry(base_key.clone()).or_insert(0);
            *count += 1;
            let key = if *count > 1 {
                format!("{base_key}_{count}")
            } else {
                base_key
            };
            let cell = r.get(i).map(|s| s.as_str()).unwrap_or("");
            // Preserve leading-zero strings (e.g. ZIP codes `"01234"` / IDs `"007"`) as strings.
            let is_leading_zero = cell.len() > 1
                && (cell.starts_with('0') && !cell.starts_with("0.")
                    || (cell.starts_with("-0") && !cell.starts_with("-0.")));
            let val = if is_leading_zero {
                serde_json::Value::String(cell.to_string())
            } else if let Ok(n) = cell.parse::<i64>() {
                serde_json::Value::Number(n.into())
            } else if let Ok(f) = cell.parse::<f64>() {
                serde_json::Number::from_f64(f)
                    .map(serde_json::Value::Number)
                    .unwrap_or_else(|| serde_json::Value::String(cell.to_string()))
            } else if cell.eq_ignore_ascii_case("true") {
                serde_json::Value::Bool(true)
            } else if cell.eq_ignore_ascii_case("false") {
                serde_json::Value::Bool(false)
            } else {
                serde_json::Value::String(cell.to_string())
            };
            obj.insert(key, val);
        }
        records.push(obj);
    }

    emit_progress(app, 78, "Writing JSON…");
    let json = serde_json::to_string_pretty(&records)
        .map_err(|e| format!("JSON serialize failed: {e}"))?;
    let out = unique_output_path(&stem_of(path), "json")?;
    fs::write(&out, json).map_err(|e| format!("Failed to save JSON: {e}"))?;
    Ok((out, "Converted CSV → JSON".to_string()))
}

fn json_to_csv(path: &Path, app: Option<&AppHandle>) -> Result<(PathBuf, String), String> {
    emit_progress(app, 30, "Parsing JSON…");
    let raw = fs::read_to_string(path).map_err(|e| format!("Couldn't read JSON: {e}"))?;
    let value: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid JSON: {e}"))?;

    let arr = match value {
        serde_json::Value::Array(a) => a,
        serde_json::Value::Object(_) => vec![value],
        _ => return Err("JSON must be an array of objects (or a single object).".into()),
    };

    let mut headers: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for item in &arr {
        if let Some(obj) = item.as_object() {
            for k in obj.keys() {
                if seen.insert(k.clone()) {
                    headers.push(k.clone());
                }
            }
        }
    }
    if headers.is_empty() {
        return Err("No object keys found in JSON to convert to CSV columns.".into());
    }

    emit_progress(app, 75, "Writing CSV…");
    let mut out_str = String::new();
    out_str.push_str(
        &headers
            .iter()
            .map(|h| csv_escape(h))
            .collect::<Vec<_>>()
            .join(","),
    );
    out_str.push('\n');

    for item in &arr {
        if let Some(obj) = item.as_object() {
            let line = headers
                .iter()
                .map(|h| match obj.get(h) {
                    Some(serde_json::Value::String(s)) => csv_escape(s),
                    Some(serde_json::Value::Null) | None => String::new(),
                    Some(v) => csv_escape(&v.to_string()),
                })
                .collect::<Vec<_>>()
                .join(",");
            out_str.push_str(&line);
            out_str.push('\n');
        }
    }

    let out = unique_output_path(&stem_of(path), "csv")?;
    fs::write(&out, out_str).map_err(|e| format!("Failed to save CSV: {e}"))?;
    Ok((out, "Converted JSON → CSV".to_string()))
}

fn json_format(path: &Path, pretty: bool, app: Option<&AppHandle>) -> Result<(PathBuf, String), String> {
    emit_progress(app, 35, "Parsing JSON…");
    let raw = fs::read_to_string(path).map_err(|e| format!("Couldn't read JSON: {e}"))?;
    let val: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid JSON: {e}"))?;
    emit_progress(app, 80, if pretty { "Formatting…" } else { "Minifying…" });
    let formatted = if pretty {
        serde_json::to_string_pretty(&val).map_err(|e| format!("Format failed: {e}"))?
    } else {
        serde_json::to_string(&val).map_err(|e| format!("Minify failed: {e}"))?
    };
    let tag = if pretty { "pretty" } else { "min" };
    let out = unique_output_path(&format!("{}_{tag}", stem_of(path)), "json")?;
    fs::write(&out, formatted).map_err(|e| format!("Failed to write JSON: {e}"))?;
    Ok((
        out,
        if pretty {
            "Pretty-printed JSON"
        } else {
            "Minified JSON"
        }
        .to_string(),
    ))
}

fn html_escape_basic(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn md_to_styled_html(path: &Path, app: Option<&AppHandle>) -> Result<(PathBuf, String), String> {
    emit_progress(app, 30, "Rendering Markdown…");
    let raw = fs::read_to_string(path).map_err(|e| format!("Couldn't read Markdown: {e}"))?;
    let mut opts = MdOptions::empty();
    opts.insert(MdOptions::ENABLE_TABLES);
    opts.insert(MdOptions::ENABLE_STRIKETHROUGH);
    opts.insert(MdOptions::ENABLE_TASKLISTS);
    opts.insert(MdOptions::ENABLE_FOOTNOTES);
    // Strip/escape raw inline HTML blocks so converted documents cannot inject scripts.
    let parser = MdParser::new_ext(&raw, opts).filter_map(|ev| match ev {
        pulldown_cmark::Event::Html(html) | pulldown_cmark::Event::InlineHtml(html) => {
            Some(pulldown_cmark::Event::Text(html))
        }
        other => Some(other),
    });
    let mut body = String::new();
    md_html::push_html(&mut body, parser);

    let title_raw = stem_of(path);
    let title = html_escape_basic(&title_raw);
    let doc = format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src https: http: data:; style-src 'unsafe-inline';" />
<title>{title}</title>
<style>
  :root {{ color-scheme: light dark; }}
  body {{
    max-width: 780px; margin: 48px auto; padding: 0 24px 64px;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    line-height: 1.65; color: #1a1d24; background: #fafbfc;
  }}
  h1, h2, h3 {{ line-height: 1.25; margin-top: 1.6em; letter-spacing: -0.02em; }}
  h1 {{ border-bottom: 1px solid #e2e6ec; padding-bottom: 0.3em; }}
  code {{ background: #eef1f5; padding: 0.15em 0.38em; border-radius: 5px; font-size: 0.9em; }}
  pre {{ background: #14171f; color: #eef2f8; padding: 16px; border-radius: 10px; overflow-x: auto; }}
  pre code {{ background: none; padding: 0; color: inherit; }}
  blockquote {{ margin: 1em 0; padding: 0.3em 1em; border-left: 3px solid #6366f1; color: #4b5563; background: #f3f4f8; border-radius: 0 6px 6px 0; }}
  table {{ border-collapse: collapse; width: 100%; margin: 1.2em 0; }}
  th, td {{ border: 1px solid #dce1e8; padding: 8px 12px; text-align: left; }}
  th {{ background: #f0f3f7; }}
  a {{ color: #4f46e5; }}
  img {{ max-width: 100%; border-radius: 8px; }}
  @media (prefers-color-scheme: dark) {{
    body {{ background: #0f1116; color: #e6e9ef; }}
    h1 {{ border-color: #272c38; }}
    code {{ background: #1f2430; }}
    blockquote {{ background: #171a22; color: #b6bdcc; }}
    th, td {{ border-color: #2a303d; }}
    th {{ background: #1a1f29; }}
    a {{ color: #93a4ff; }}
  }}
</style>
</head>
<body>
{body}
</body>
</html>
"#
    );

    emit_progress(app, 85, "Saving HTML…");
    let out = unique_output_path(&title_raw, "html")?;
    fs::write(&out, doc).map_err(|e| format!("Failed to save HTML: {e}"))?;
    Ok((out, "Converted MD → Styled HTML".to_string()))
}

fn pdf_escape_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        // Helvetica WinAnsi safe printable ASCII fallback for non-ASCII chars.
        let c = if ch.is_ascii() && !ch.is_control() {
            ch
        } else if matches!(ch, '—' | '–') {
            '-'
        } else if matches!(ch, '“' | '”') {
            '"'
        } else if matches!(ch, '‘' | '’') {
            '\''
        } else if ch == '•' {
            '*'
        } else {
            '?'
        };
        match c {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            _ => out.push(c),
        }
    }
    out
}

fn wrap_text_lines(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for raw_line in text.lines() {
        if raw_line.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut cur = String::new();
        let mut cur_len = 0usize;
        for word in raw_line.split_whitespace() {
            let word_len = word.chars().count();
            if word_len > max_chars {
                if !cur.is_empty() {
                    lines.push(std::mem::take(&mut cur));
                    cur_len = 0;
                }
                let mut chunk = String::new();
                let mut chunk_len = 0usize;
                for ch in word.chars() {
                    chunk.push(ch);
                    chunk_len += 1;
                    if chunk_len >= max_chars {
                        lines.push(std::mem::take(&mut chunk));
                        chunk_len = 0;
                    }
                }
                if !chunk.is_empty() {
                    cur = chunk;
                    cur_len = chunk_len;
                }
                continue;
            }
            if cur.is_empty() {
                cur.push_str(word);
                cur_len = word_len;
            } else if cur_len + 1 + word_len <= max_chars {
                cur.push(' ');
                cur.push_str(word);
                cur_len += 1 + word_len;
            } else {
                lines.push(std::mem::take(&mut cur));
                cur.push_str(word);
                cur_len = word_len;
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn txt_to_pdf(path: &Path, app: Option<&AppHandle>) -> Result<(PathBuf, String), String> {
    emit_progress(app, 25, "Reading text…");
    let raw = fs::read_to_string(path).map_err(|e| format!("Couldn't read TXT: {e}"))?;
    let wrapped = wrap_text_lines(&raw, 90);

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });

    const PAGE_W: i64 = 612; // US Letter width pt
    const PAGE_H: i64 = 792; // US Letter height pt
    const MARGIN_X: i64 = 54;
    const MARGIN_TOP: i64 = 54;
    const LINE_H: i64 = 15;
    const LINES_PER_PAGE: usize = 45;

    let mut page_ids = Vec::new();
    let chunks: Vec<&[String]> = wrapped.chunks(LINES_PER_PAGE).collect();
    let total = chunks.len().max(1);

    for (idx, chunk) in chunks.iter().enumerate() {
        emit_progress(
            app,
            35 + (((idx as f64) / (total as f64)) * 50.0) as u8,
            &format!("Laying out page {} of {}…", idx + 1, total),
        );
        let mut ops = String::new();
        ops.push_str("BT\n/F1 10.5 Tf\n");
        let start_y = PAGE_H - MARGIN_TOP;
        ops.push_str(&format!("{MARGIN_X} {start_y} Td\n{LINE_H} TL\n"));
        for line in *chunk {
            let escaped = pdf_escape_literal(line);
            ops.push_str(&format!("({escaped}) Tj T*\n"));
        }
        ops.push_str("ET\n");

        let content_id = doc.add_object(Stream::new(dictionary! {}, ops.into_bytes()));
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! {
                "F1" => font_id,
            }
        });
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), PAGE_W.into(), PAGE_H.into()],
            "Resources" => resources_id,
            "Contents" => content_id,
        });
        page_ids.push(page_id);
    }

    let kids: Vec<Object> = page_ids.iter().copied().map(Object::Reference).collect();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => page_ids.len() as i64,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.compress();

    let out = unique_output_path(&stem_of(path), "pdf")?;
    emit_progress(app, 95, "Saving PDF…");
    doc.save(&out)
        .map_err(|e| format!("Failed to save PDF: {e}"))?;
    Ok((out, "Converted TXT → PDF".to_string()))
}

fn zip_files(paths: &[PathBuf], app: Option<&AppHandle>) -> Result<(PathBuf, String), String> {
    let stem = if paths.len() == 1 {
        stem_of(&paths[0])
    } else {
        format!("archive_{}", timestamp_tag())
    };
    let out = unique_output_path(&stem, "zip")?;
    let file = File::create(&out).map_err(|e| format!("Failed to create ZIP: {e}"))?;
    let mut zip = ZipWriter::new(BufWriter::new(file));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(6));

    let mut used_names: HashSet<String> = HashSet::new();
    let mut buf = vec![0u8; 64 * 1024];
    let total = paths.len().max(1);

    for (idx, path) in paths.iter().enumerate() {
        let base_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("file_{idx}"));
        let mut entry_name = base_name.clone();
        let mut dup = 1u32;
        while !used_names.insert(entry_name.to_ascii_lowercase()) {
            let s = stem_of(Path::new(&base_name));
            let e = ext_lower(Path::new(&base_name));
            entry_name = if e.is_empty() {
                format!("{s}_{dup}")
            } else {
                format!("{s}_{dup}.{e}")
            };
            dup += 1;
        }

        emit_progress(
            app,
            10 + (((idx as f64) / (total as f64)) * 80.0) as u8,
            &format!("Zipping {entry_name}…"),
        );
        zip.start_file(&entry_name, options)
            .map_err(|e| format!("ZIP entry error: {e}"))?;
        let mut src = File::open(path).map_err(|e| format!("Couldn't read {entry_name}: {e}"))?;
        loop {
            let n = src
                .read(&mut buf)
                .map_err(|e| format!("Read failed for {entry_name}: {e}"))?;
            if n == 0 {
                break;
            }
            zip.write_all(&buf[..n])
                .map_err(|e| format!("ZIP write failed: {e}"))?;
        }
    }
    zip.finish().map_err(|e| format!("ZIP finish failed: {e}"))?;
    emit_progress(app, 98, "Done");
    let summary = if paths.len() == 1 {
        "Zipped file".to_string()
    } else {
        format!("Zipped {} files", paths.len())
    };
    Ok((out, summary))
}

fn run_ffmpeg_action(path: &Path, action: &str, app: Option<&AppHandle>) -> Result<(PathBuf, String), String> {
    let Some(ffmpeg_path) = find_ffmpeg_in_path() else {
        return Err("ffmpeg is not installed on PATH.".into());
    };
    if !check_ffmpeg() {
        return Err("ffmpeg is not available.".into());
    }
    let stem = stem_of(path);
    let mut cmd = Command::new(ffmpeg_path);
    cmd.arg("-y").arg("-i").arg(path);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let (out, summary) = match action {
        "video_to_mp3" => {
            let p = unique_output_path(&stem, "mp3")?;
            cmd.args(["-vn", "-codec:a", "libmp3lame", "-q:a", "2"]).arg(&p);
            (p, "Extracted MP3 audio")
        }
        "audio_to_mp3" => {
            let p = unique_output_path(&stem, "mp3")?;
            cmd.args(["-codec:a", "libmp3lame", "-q:a", "2"]).arg(&p);
            (p, "Converted to MP3")
        }
        "video_to_gif" => {
            let p = unique_output_path(&stem, "gif")?;
            cmd.args(["-vf", "fps=12,scale=640:-1:flags=lanczos", "-loop", "0"])
                .arg(&p);
            (p, "Converted to GIF")
        }
        "compress_video" => {
            let p = unique_output_path(&format!("{stem}_compressed"), "mp4")?;
            cmd.args([
                "-vcodec",
                "libx264",
                "-crf",
                "28",
                "-preset",
                "faster",
                "-acodec",
                "aac",
                "-b:a",
                "128k",
            ])
            .arg(&p);
            (p, "Compressed video")
        }
        _ => return Err(format!("Unknown ffmpeg action: {action}")),
    };

    emit_progress(app, 45, "Running ffmpeg…");
    let output = cmd
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|e| format!("Failed to launch ffmpeg: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail = stderr
            .lines()
            .rev()
            .take(2)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" ");
        return Err(if tail.is_empty() {
            "ffmpeg conversion failed.".into()
        } else {
            format!("ffmpeg error: {tail}")
        });
    }

    emit_progress(app, 95, "Finalizing…");
    Ok((out, summary.to_string()))
}

// ============================================================================
// Tauri Commands
// ============================================================================

#[tauri::command]
pub fn detect_file_tools_capabilities() -> FileToolsCapabilities {
    FileToolsCapabilities {
        ffmpeg_available: check_ffmpeg(),
    }
}

#[tauri::command]
pub async fn convert_tray_files(
    paths: Vec<String>,
    action: String,
    app: AppHandle,
) -> Result<ConvertResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let valid_paths: Vec<PathBuf> = paths
            .iter()
            .map(|p| PathBuf::from(p.trim()))
            .filter(|p| p.is_file())
            .collect();

        if valid_paths.is_empty() {
            return Ok(ConvertResult::err("No readable input files found.", 0));
        }

        let input_bytes: u64 = valid_paths
            .iter()
            .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
            .sum();

        let res = match action.as_str() {
            "img_to_jpg"
            | "img_to_png"
            | "img_to_webp"
            | "img_to_bmp"
            | "img_to_ico"
            | "compress_img_balanced"
            | "compress_img_compact"
            | "compress_img_webmax" => convert_image(&valid_paths[0], &action, Some(&app)),
            "img_to_pdf" => images_to_pdf(&valid_paths, Some(&app)),
            "compress_pdf" => compress_pdf(&valid_paths[0], Some(&app)),
            "merge_pdfs" => merge_pdfs(&valid_paths, Some(&app)),
            "csv_to_json" => csv_to_json(&valid_paths[0], Some(&app)),
            "json_to_csv" => json_to_csv(&valid_paths[0], Some(&app)),
            "json_pretty" => json_format(&valid_paths[0], true, Some(&app)),
            "json_minify" => json_format(&valid_paths[0], false, Some(&app)),
            "md_to_html" => md_to_styled_html(&valid_paths[0], Some(&app)),
            "txt_to_pdf" => txt_to_pdf(&valid_paths[0], Some(&app)),
            "zip" => zip_files(&valid_paths, Some(&app)),
            "video_to_mp3" | "video_to_gif" | "audio_to_mp3" | "compress_video" => {
                run_ffmpeg_action(&valid_paths[0], &action, Some(&app))
            }
            other => Err(format!("Unsupported action: {other}")),
        };

        match res {
            Ok((out_path, summary)) => {
                emit_progress(Some(&app), 100, "Done");
                match ConvertResult::ok(out_path, input_bytes, &summary) {
                    Ok(ok_res) => Ok(ok_res),
                    Err(e) => Ok(ConvertResult::err(e, input_bytes)),
                }
            }
            Err(err) => Ok(ConvertResult::err(err, input_bytes)),
        }
    })
    .await
    .map_err(|e| format!("Converter task join error: {e}"))?
}

#[tauri::command]
pub fn save_file_to_desktop(path: String) -> Result<String, String> {
    if crate::is_demo_mode() {
        return Ok("Desktop (demo)".into());
    }
    let src = Path::new(path.trim());
    if !src.is_file() {
        return Err("Source file no longer exists.".into());
    }
    // Restrict Desktop exports to app-owned output/receive/snip temp folders.
    let canon_src = fs::canonicalize(src)
        .map_err(|e| format!("Could not resolve source file: {e}"))?;
    let allowed_roots = [
        std::env::temp_dir().join("gemini-island-converted"),
        std::env::temp_dir().join("gemini-island-received"),
        std::env::temp_dir().join("gemini-island-snips"),
    ];
    let allowed = allowed_roots.iter().any(|root| {
        fs::canonicalize(root)
            .map(|r| canon_src.starts_with(&r))
            .unwrap_or(false)
    });
    if !allowed {
        return Err("Only Tray converted, snipped, or received files can be saved directly to Desktop.".into());
    }

    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .ok_or_else(|| "Could not locate user Desktop folder.".to_string())?;
    let od_desktop = std::env::var_os("OneDrive")
        .map(PathBuf::from)
        .map(|od| od.join("Desktop"))
        .filter(|p| p.is_dir());
    let local_desktop = home.join("Desktop");
    let target_dir = if let Some(d) = od_desktop {
        d
    } else if local_desktop.is_dir() {
        local_desktop
    } else {
        let od = home.join("OneDrive").join("Desktop");
        if od.is_dir() {
            od
        } else {
            return Err("Could not locate Desktop folder.".into());
        }
    };

    let file_name = canon_src
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".into());
    let (stem, ext) = match file_name.rfind('.') {
        Some(i) if i > 0 => (&file_name[..i], &file_name[i..]),
        _ => (file_name.as_str(), ""),
    };

    let src_bytes = fs::File::open(&canon_src)
        .map_err(|e| format!("Failed to open source file: {e}"))?;
    for idx in 1..1000u32 {
        let next_name = if idx == 1 {
            file_name.clone()
        } else {
            format!("{stem} ({idx}){ext}")
        };
        let dest = target_dir.join(next_name);
        match fs::OpenOptions::new().write(true).create_new(true).open(&dest) {
            Ok(mut out_f) => {
                let mut reader = std::io::BufReader::new(src_bytes);
                if let Err(e) = std::io::copy(&mut reader, &mut out_f) {
                    drop(out_f);
                    let _ = fs::remove_file(&dest);
                    return Err(format!("Failed to save to Desktop: {e}"));
                }
                out_f.flush().map_err(|e| format!("Failed to flush file: {e}"))?;
                return Ok(dest.to_string_lossy().into_owned());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Failed to save to Desktop: {e}")),
        }
    }
    Err("Too many duplicate files on Desktop.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gi_test_{}_{}", tag, timestamp_tag()));
        let _ = fs::create_dir_all(&d);
        d
    }

    #[test]
    fn test_image_conversions_and_compression() {
        let dir = temp_dir("img");
        let src = dir.join("sample.png");
        let mut img = RgbaImage::new(2200, 1200);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = Rgba([(x % 256) as u8, (y % 256) as u8, ((x ^ y) % 256) as u8, 255]);
        }
        img.save_with_format(&src, ImageFormat::Png).unwrap();
        let src_len = fs::metadata(&src).unwrap().len();

        let (jpg, _) = convert_image(&src, "img_to_jpg", None).unwrap();
        let (webp, _) = convert_image(&src, "img_to_webp", None).unwrap();
        let (bmp, _) = convert_image(&src, "img_to_bmp", None).unwrap();
        let (ico, _) = convert_image(&src, "img_to_ico", None).unwrap();
        let (webmax, _) = convert_image(&src, "compress_img_webmax", None).unwrap();
        let (pdf, _) = images_to_pdf(&[src.clone(), jpg.clone()], None).unwrap();

        assert!(jpg.exists() && fs::metadata(&jpg).unwrap().len() > 0);
        assert!(webp.exists() && fs::metadata(&webp).unwrap().len() > 0);
        assert!(bmp.exists() && fs::metadata(&bmp).unwrap().len() > 0);
        assert!(ico.exists() && fs::metadata(&ico).unwrap().len() > 0);
        assert!(pdf.exists() && fs::metadata(&pdf).unwrap().len() > 0);
        let wm_img = image::open(&webmax).unwrap();
        assert!(wm_img.width() <= 1920 && wm_img.height() <= 1920);

        let jpg_len = fs::metadata(&jpg).unwrap().len();
        let (comp, _) = convert_image(&jpg, "compress_img_compact", None).unwrap();
        let comp_len = fs::metadata(&comp).unwrap().len();
        assert!(comp_len < jpg_len, "compact JPEG {comp_len} should be smaller than {jpg_len}");

        let doc = Document::load(&pdf).unwrap();
        assert_eq!(doc.get_pages().len(), 2);

        println!(
            "IMG OK: png={src_len}B jpg={jpg_len}B compact_jpg={comp_len}B webp={}B pdf={}B",
            fs::metadata(&webp).unwrap().len(),
            fs::metadata(&pdf).unwrap().len(),
        );

        for p in [jpg, webp, bmp, ico, webmax, comp, pdf] {
            let _ = fs::remove_file(p);
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_pdf_txt_csv_json_md_zip() {
        let dir = temp_dir("docs");

        // TXT -> PDF (x2) -> Merge PDFs -> Compress PDF
        let t1 = dir.join("one.txt");
        let t2 = dir.join("two.txt");
        fs::write(&t1, "Hello Gemini Island.\nThis is page one of our offline TXT to PDF test.").unwrap();
        fs::write(&t2, "Second document content.\nMerged offline with lopdf.").unwrap();
        let (p1, _) = txt_to_pdf(&t1, None).unwrap();
        let (p2, _) = txt_to_pdf(&t2, None).unwrap();
        let (merged, _) = merge_pdfs(&[p1.clone(), p2.clone()], None).unwrap();
        let merged_doc = Document::load(&merged).unwrap();
        assert_eq!(merged_doc.get_pages().len(), 2);
        let (cpdf, _) = compress_pdf(&merged, None).unwrap();
        assert!(cpdf.exists() && fs::metadata(&cpdf).unwrap().len() > 0);

        // CSV <-> JSON + Pretty / Minify
        let csv_in = dir.join("people.csv");
        fs::write(&csv_in, "name,age,active\n\"Ada, L.\",36,true\nBob,29,false\n").unwrap();
        let (json_out, _) = csv_to_json(&csv_in, None).unwrap();
        let json_txt = fs::read_to_string(&json_out).unwrap();
        assert!(json_txt.contains("Ada, L.") && json_txt.contains("36"));
        let (min_out, _) = json_format(&json_out, false, None).unwrap();
        assert!(fs::metadata(&min_out).unwrap().len() < fs::metadata(&json_out).unwrap().len());
        let (pretty_out, _) = json_format(&min_out, true, None).unwrap();
        assert!(fs::read_to_string(&pretty_out).unwrap().contains('\n'));
        let (csv_out, _) = json_to_csv(&json_out, None).unwrap();
        let csv_txt = fs::read_to_string(&csv_out).unwrap();
        assert!(csv_txt.contains("\"Ada, L.\"") && csv_txt.contains("Bob"));

        // MD -> Styled HTML
        let md_in = dir.join("notes.md");
        fs::write(&md_in, "# Title\n\n- **Bold** item\n- [x] Done\n\n| A | B |\n|---|---|\n| 1 | 2 |\n").unwrap();
        let (html_out, _) = md_to_styled_html(&md_in, None).unwrap();
        let html_txt = fs::read_to_string(&html_out).unwrap();
        assert!(html_txt.contains("<h1>Title</h1>") && html_txt.contains("<table>"));

        // Multi-file Zip & Compress
        let (zip_out, _) = zip_files(&[t1.clone(), t2.clone(), csv_in.clone(), md_in.clone()], None).unwrap();
        assert!(zip_out.exists() && fs::metadata(&zip_out).unwrap().len() > 0);
        let zf = File::open(&zip_out).unwrap();
        let archive = zip::ZipArchive::new(zf).unwrap();
        assert_eq!(archive.len(), 4);

        println!(
            "DOCS OK: merged_pdf={}B compressed_pdf={}B csv_json={}B min_json={}B html={}B zip={}B",
            fs::metadata(&merged).unwrap().len(),
            fs::metadata(&cpdf).unwrap().len(),
            fs::metadata(&json_out).unwrap().len(),
            fs::metadata(&min_out).unwrap().len(),
            fs::metadata(&html_out).unwrap().len(),
            fs::metadata(&zip_out).unwrap().len(),
        );

        for p in [p1, p2, merged, cpdf, json_out, min_out, pretty_out, csv_out, html_out, zip_out] {
            let _ = fs::remove_file(p);
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_hardened_output_sanitization_and_md_xss_escape() {
        assert_eq!(sanitize_output_stem("CON.tar.gz"), "_CON.tar.gz");
        assert_eq!(sanitize_output_stem("nul .txt"), "_nul .txt");
        assert_eq!(sanitize_output_stem("report...   "), "report");
        assert_eq!(sanitize_output_stem("a..b:<>|?*"), "a_b______");
        assert_eq!(sanitize_output_stem("   "), "converted");

        let dir = temp_dir("md_xss");
        let md_in = dir.join("evil<script>.md");
        let md_in = if fs::write(&md_in, "hello").is_ok() {
            md_in
        } else {
            let alt = dir.join("xss_test.md");
            fs::write(&alt, "# Heading\n\n<script>alert(1)</script>\n\n<img src=x onerror=alert(2)>").unwrap();
            alt
        };
        if md_in.file_name().unwrap() != "xss_test.md" {
            fs::write(&md_in, "# Heading\n\n<script>alert(1)</script>\n\n<img src=x onerror=alert(2)>").unwrap();
        }
        let (html_out, _) = md_to_styled_html(&md_in, None).unwrap();
        let html = fs::read_to_string(&html_out).unwrap();
        assert!(html.contains("Content-Security-Policy"));
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(!html.contains("<img src=x onerror=alert(2)>"));
        let _ = fs::remove_file(&html_out);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_csv_preserves_leading_zeros_and_duplicate_headers() {
        let dir = temp_dir("csv_edge");
        let csv_in = dir.join("zips.csv");
        fs::write(&csv_in, "zip,id,id\n01234,007,42\n0,99,100\n").unwrap();
        let (json_out, _) = csv_to_json(&csv_in, None).unwrap();
        let parsed: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&json_out).unwrap()).unwrap();
        assert_eq!(parsed[0]["zip"], "01234");
        assert_eq!(parsed[0]["id"], "007");
        assert_eq!(parsed[0]["id_2"], 42);
        assert_eq!(parsed[1]["zip"], 0);
        let _ = fs::remove_file(&json_out);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_wrap_text_handles_long_words_and_unicode() {
        let wrapped = wrap_text_lines("abcdefghij klm", 4);
        assert_eq!(wrapped, vec!["abcd", "efgh", "ij", "klm"]);
        let uni = wrap_text_lines("— — — — —", 5);
        assert!(uni.iter().all(|l| l.chars().count() <= 5));
    }

    #[test]
    fn test_save_file_to_desktop_rejects_outside_temp_roots() {
        let outside = temp_dir("outside").join("secret.txt");
        fs::write(&outside, b"nope").unwrap();
        let res = save_file_to_desktop(outside.to_string_lossy().into_owned());
        assert!(res.is_err());
        let _ = fs::remove_file(&outside);
        let _ = fs::remove_dir_all(outside.parent().unwrap());
    }
}
