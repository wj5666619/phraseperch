//! 视频封面抽帧：复用系统 Shell 缩略图工厂生成惰性缓存封面。
//!
//! 对齐行为：按需（列表渲染时）拉取，不阻塞采集链路；封面按
//! (规范路径, 大小, 修改时间) 哈希缓存，长边 <= 320px，PNG 落盘；
//! 系统无法预览的视频写 `.none` 标记，避免每次刷新重复尝试 COM 抽帧。

use crate::state::AppState;
use image::imageops::FilterType;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::State;

/// 封面长边上限（px）。
const LONG_EDGE: u32 = 320;
/// 缓存格式版本：输出格式变更时递增以失效旧缓存。
const CACHE_VERSION: &str = "v1";
/// 封面缓存最长保留时间（30 天），超期在启动时清掉。
const MAX_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// 封面缓存容量上限（300MB），超出按最旧先删。
const MAX_BYTES: u64 = 300 * 1024 * 1024;

/// 缓存目录（相对数据目录）。
fn cache_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("thumb_video")
}

/// 缓存键：规范路径 + 文件大小 + 修改时间，内容变动即换键。
fn cache_key(canon: &Path, size: u64, mtime_ns: u128) -> String {
    let mut hasher = Sha256::new();
    hasher.update(CACHE_VERSION.as_bytes());
    hasher.update(canon.to_string_lossy().as_bytes());
    hasher.update([0u8]);
    hasher.update(size.to_le_bytes());
    hasher.update(mtime_ns.to_le_bytes());
    format!("{:x}", hasher.finalize())
}

/// 启动时后台清扫封面缓存：超期删除，总量超限时按最旧先删到上限。
pub fn prune_video_cache(data_dir: &Path) {
    let dir = cache_dir(data_dir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, SystemTime, u64)> = entries
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            meta.is_file()
                .then(|| (e.path(), meta.modified().unwrap_or(UNIX_EPOCH), meta.len()))
        })
        .collect();

    let now = SystemTime::now();
    files.retain(|(path, modified, _)| {
        let stale = now
            .duration_since(*modified)
            .map_or(false, |age| age > MAX_AGE);
        if stale {
            let _ = std::fs::remove_file(path);
        }
        !stale
    });

    let mut total: u64 = files.iter().map(|(_, _, size)| *size).sum();
    files.sort_by_key(|(_, modified, _)| *modified);
    for (path, _, size) in files {
        if total <= MAX_BYTES {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

/// 长边超限才缩放，保持宽高比；极端比例不塌缩到 0 px。
fn fit_long_edge(img: image::DynamicImage, max: u32) -> image::DynamicImage {
    let (w, h) = (img.width(), img.height());
    if w.max(h) <= max {
        return img;
    }
    let scale = max as f32 / w.max(h) as f32;
    let tw = (w as f32 * scale).round().clamp(1.0, max as f32) as u32;
    let th = (h as f32 * scale).round().clamp(1.0, max as f32) as u32;
    img.resize(tw, th, FilterType::Lanczos3)
}

/// 取视频封面缓存路径；命中现有封面直接返回，系统无预览返回错误。
#[tauri::command]
pub fn get_video_thumbnail(
    state: State<'_, Arc<AppState>>,
    path: String,
) -> Result<String, String> {
    let data_dir = state.data_dir.clone();
    let dir = cache_dir(&data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let canon = std::fs::canonicalize(&path)
        .map_err(|e| format!("video not accessible: {e}"))?;
    let meta = std::fs::metadata(&canon)
        .map_err(|e| format!("video not accessible: {e}"))?;
    if !meta.is_file() {
        return Err("video path is not a file".to_string());
    }
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let key = cache_key(&canon, meta.len(), mtime_ns);

    let png = dir.join(format!("video-{key}.png"));
    if png.is_file() {
        return Ok(png.to_string_lossy().into_owned());
    }
    let none = dir.join(format!("video-{key}.none"));
    if none.is_file() {
        return Err("system has no thumbnail for this video".to_string());
    }

    match extract_frame(&canon) {
        Ok(img) => {
            let img = fit_long_edge(image::DynamicImage::ImageRgba8(img), LONG_EDGE);
            img.save(&png)
                .map_err(|e| format!("video thumbnail encode failed: {e}"))?;
            Ok(png.to_string_lossy().into_owned())
        }
        Err(e) => {
            let _ = std::fs::write(&none, b"");
            Err(e)
        }
    }
}

/// 经 Shell 缩略图工厂抽取一帧，读 BGRA 并交换 R/B，alpha 置不透明。
#[cfg(windows)]
fn extract_frame(path: &Path) -> Result<image::RgbaImage, String> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
        SIIGBF_THUMBNAILONLY,
    };

    unsafe {
        let com_ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = (|| -> Result<image::RgbaImage, String> {
            let wide = HSTRING::from(path.as_os_str());
            let factory: IShellItemImageFactory =
                SHCreateItemFromParsingName(&wide, None)
                    .map_err(|e| format!("shell item failed: {e}"))?;
            let side = (LONG_EDGE * 2) as i32;
            let bitmap = factory
                .GetImage(
                    SIZE { cx: side, cy: side },
                    SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK,
                )
                .map_err(|e| format!("no shell thumbnail: {e}"))?;

            let out = (|| -> Result<image::RgbaImage, String> {
                let mut info = BITMAP::default();
                let info_size = size_of::<BITMAP>() as i32;
                if GetObjectW(HGDIOBJ(bitmap.0), info_size, Some(&mut info as *mut _ as *mut _))
                    == 0
                {
                    return Err("unreadable shell thumbnail".to_string());
                }
                let width = info.bmWidth;
                let height = info.bmHeight.abs();
                if width <= 0 || height <= 0 {
                    return Err("empty shell thumbnail".to_string());
                }

                let mut header = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: width,
                        biHeight: -height, // top-down rows
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bgra = vec![0u8; width as usize * height as usize * 4];
                let dc = CreateCompatibleDC(None);
                let lines = GetDIBits(
                    dc,
                    bitmap,
                    0,
                    height as u32,
                    Some(bgra.as_mut_ptr() as *mut _),
                    &mut header,
                    DIB_RGB_COLORS,
                );
                let _ = DeleteDC(dc);
                if lines == 0 {
                    return Err("unreadable shell thumbnail".to_string());
                }
                for pixel in bgra.chunks_exact_mut(4) {
                    pixel.swap(0, 2);
                    pixel[3] = 255; // 视频帧不透明，alpha 字节不可靠
                }
                image::RgbaImage::from_raw(width as u32, height as u32, bgra)
                    .ok_or_else(|| "decode failed".to_string())
            })();

            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            out
        })();
        if com_ready {
            CoUninitialize();
        }
        result
    }
}

#[cfg(not(windows))]
fn extract_frame(_path: &Path) -> Result<image::RgbaImage, String> {
    Err("no system video thumbnailer".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_changes_with_size_and_mtime() {
        let path = Path::new("/tmp/clip.mp4");
        let base = cache_key(path, 1024, 1_700_000_000_000_000_000);
        assert_eq!(base, cache_key(path, 1024, 1_700_000_000_000_000_000));
        assert_ne!(base, cache_key(path, 1025, 1_700_000_000_000_000_000));
        assert_ne!(base, cache_key(path, 1024, 1_700_000_000_000_000_001));
        assert_eq!(base.len(), 64);
    }

    #[test]
    fn fit_keeps_aspect_ratio() {
        let small = image::RgbImage::new(100, 50);
        let img = image::DynamicImage::ImageRgb8(small);
        let out = fit_long_edge(img, LONG_EDGE);
        assert_eq!((out.width(), out.height()), (100, 50));

        let big = image::RgbImage::new(3840, 2160);
        let img = image::DynamicImage::ImageRgb8(big);
        let out = fit_long_edge(img, LONG_EDGE);
        assert_eq!((out.width(), out.height()), (320, 180));
    }
}
