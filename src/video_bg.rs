use egui::{Color32, ColorImage, pos2, Rect, TextureHandle, TextureOptions};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

use windows::core::{Interface, HSTRING};
use windows::Foundation::Uri;
use windows::Graphics::DirectX::Direct3D11::IDirect3DSurface;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{MediaPlaybackItem, MediaPlayer};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::IDXGISurface;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11SurfaceFromDXGISurface;

struct SharedVideoState {
    latest_frame: Mutex<Option<ColorImage>>,
    status_error: Mutex<Option<String>>,
    loading: AtomicBool,
    has_audio: AtomicBool,
    stop_flag: AtomicBool,
    volume_pct: AtomicU32,
}

pub struct VideoBgPlayer {
    current_url: String,
    shared: Option<Arc<SharedVideoState>>,
    texture: Option<TextureHandle>,
}

impl VideoBgPlayer {
    pub fn new() -> Self {
        Self {
            current_url: String::new(),
            shared: None,
            texture: None,
        }
    }

    pub fn clean_url(raw: &str) -> &str {
        raw.trim().trim_matches('"').trim_matches('\'')
    }

    pub fn is_video_url(raw: &str) -> bool {
        let s = Self::clean_url(raw);
        if s.is_empty() {
            return false;
        }
        let path_part = if let Ok(u) = url::Url::parse(s) {
            u.path().to_lowercase()
        } else {
            s.split(['?', '#']).next().unwrap_or(s).to_lowercase()
        };
        path_part.ends_with(".mp4")
            || path_part.ends_with(".webm")
            || path_part.ends_with(".m4v")
            || path_part.ends_with(".mkv")
    }

    pub fn stop(&mut self) {
        if let Some(sh) = self.shared.take() {
            sh.stop_flag.store(true, Ordering::Relaxed);
        }
        self.current_url.clear();
        self.texture = None;
    }

    pub fn set_volume(&self, volume_pct: u32) {
        if let Some(sh) = &self.shared {
            sh.volume_pct.store(volume_pct.min(100), Ordering::Relaxed);
        }
    }

    pub fn has_audio(&self) -> bool {
        self.shared
            .as_ref()
            .is_some_and(|sh| sh.has_audio.load(Ordering::Relaxed))
    }

    pub fn is_loading(&self) -> bool {
        self.shared
            .as_ref()
            .is_some_and(|sh| sh.loading.load(Ordering::Relaxed))
    }

    pub fn last_error(&self) -> Option<String> {
        self.shared
            .as_ref()
            .and_then(|sh| sh.status_error.lock().ok().and_then(|g| g.clone()))
    }

    pub fn ensure_playing(&mut self, ctx: &egui::Context, raw_url: &str, volume_pct: u32) {
        let trimmed = Self::clean_url(raw_url);
        if trimmed.is_empty() || !Self::is_video_url(trimmed) {
            if !self.current_url.is_empty() {
                self.stop();
            }
            return;
        }

        if trimmed != self.current_url {
            self.stop();
            self.current_url = trimmed.to_string();

            let shared = Arc::new(SharedVideoState {
                latest_frame: Mutex::new(None),
                status_error: Mutex::new(None),
                loading: AtomicBool::new(true),
                has_audio: AtomicBool::new(false),
                stop_flag: AtomicBool::new(false),
                volume_pct: AtomicU32::new(volume_pct.min(100)),
            });
            self.shared = Some(shared.clone());

            let url_owned = trimmed.to_string();
            let ctx_clone = ctx.clone();
            std::thread::Builder::new()
                .name("skub-video-bg".into())
                .spawn(move || {
                    if let Err(err) = run_video_worker(ctx_clone.clone(), url_owned, shared.clone()) {
                        if !shared.stop_flag.load(Ordering::Relaxed) {
                            if let Ok(mut g) = shared.status_error.lock() {
                                *g = Some(err);
                            }
                        }
                    }
                    shared.loading.store(false, Ordering::Relaxed);
                    ctx_clone.request_repaint();
                })
                .ok();
        } else {
            self.set_volume(volume_pct);
        }
    }

    pub fn update_and_paint(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        raw_url: &str,
        volume_pct: u32,
        bg_alpha: u8,
    ) {
        self.ensure_playing(ctx, raw_url, volume_pct);

        if let Some(sh) = &self.shared {
            if let Ok(mut guard) = sh.latest_frame.lock() {
                if let Some(img) = guard.take() {
                    match &mut self.texture {
                        Some(tex) => tex.set(img, TextureOptions::LINEAR),
                        None => {
                            self.texture = Some(ctx.load_texture(
                                "video_bg_frame",
                                img,
                                TextureOptions::LINEAR,
                            ));
                        }
                    }
                }
            }
        }

        if let Some(tex) = &self.texture {
            let rect = ui.max_rect();
            let tex_size = tex.size_vec2();
            let tex_aspect = tex_size.x / tex_size.y.max(1.0);
            let rect_aspect = rect.width() / rect.height().max(1.0);
            let uv = if rect_aspect > tex_aspect {
                let visible_h = tex_aspect / rect_aspect;
                let pad = (1.0 - visible_h) * 0.5;
                Rect::from_min_max(pos2(0.0, pad), pos2(1.0, 1.0 - pad))
            } else {
                let visible_w = rect_aspect / tex_aspect;
                let pad = (1.0 - visible_w) * 0.5;
                Rect::from_min_max(pos2(pad, 0.0), pos2(1.0 - pad, 1.0))
            };
            ui.painter()
                .image(tex.id(), rect, uv, Color32::from_white_alpha(bg_alpha));
        }
    }
}

impl Drop for VideoBgPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn fnv1a_64(s: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn detect_extension(url_str: &str) -> &'static str {
    let lower = url_str.split(['?', '#']).next().unwrap_or(url_str).to_lowercase();
    if lower.ends_with(".webm") {
        "webm"
    } else if lower.ends_with(".mkv") {
        "mkv"
    } else if lower.ends_with(".m4v") {
        "m4v"
    } else {
        "mp4"
    }
}

fn resolve_to_local_file(url_str: &str, shared: &SharedVideoState) -> Result<PathBuf, String> {
    if url_str.starts_with("http://") || url_str.starts_with("https://") {
        let ext = detect_extension(url_str);
        let hash = fnv1a_64(url_str);
        let cache_dir = std::env::temp_dir().join("skub_chat_video_cache");
        std::fs::create_dir_all(&cache_dir).map_err(|e| format!("Temp dir error: {e}"))?;
        let final_path = cache_dir.join(format!("bg_{hash:016x}.{ext}"));

        if let Ok(meta) = std::fs::metadata(&final_path) {
            if meta.len() > 256 {
                return Ok(final_path);
            }
        }

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("Tokio init error: {e}"))?;

        let bytes = rt.block_on(async {
            let client = reqwest::Client::builder()
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Skub-Chat/1.01a")
                .timeout(Duration::from_secs(60))
                .build()
                .map_err(|e| format!("HTTP client error: {e}"))?;

            let resp = client
                .get(url_str)
                .send()
                .await
                .map_err(|e| format!("Download failed: {e}"))?;

            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status()));
            }

            resp.bytes()
                .await
                .map_err(|e| format!("Read failed: {e}"))
        })?;

        if shared.stop_flag.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }

        let part_path = cache_dir.join(format!("bg_{hash:016x}.{ext}.part"));
        std::fs::write(&part_path, &bytes).map_err(|e| format!("Cache write failed: {e}"))?;
        let _ = std::fs::rename(&part_path, &final_path);
        if final_path.exists() {
            Ok(final_path)
        } else {
            Ok(part_path)
        }
    } else if url_str.starts_with("file://") {
        let parsed = url::Url::parse(url_str).map_err(|e| format!("Invalid file URL: {e}"))?;
        parsed
            .to_file_path()
            .map_err(|_| "Cannot convert file:// URL to Windows path".to_string())
    } else {
        let p = PathBuf::from(url_str);
        if !p.exists() {
            return Err("File does not exist".to_string());
        }
        Ok(p)
    }
}

fn create_d3d11_device() -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        let res = unsafe {
            D3D11CreateDevice(
                None,
                driver,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        };
        if res.is_ok() {
            if let (Some(dev), Some(ctx)) = (device, context) {
                if let Ok(mt) = dev.cast::<ID3D11Multithread>() {
                    unsafe {
                        let _ = mt.SetMultithreadProtected(true);
                    }
                }
                return Ok((dev, ctx));
            }
        }
    }
    Err("Failed to create Direct3D11 device".into())
}

fn create_frame_textures(
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<(ID3D11Texture2D, IDirect3DSurface, ID3D11Texture2D), String> {
    let gpu_desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };

    let mut gpu_tex_opt: Option<ID3D11Texture2D> = None;
    unsafe {
        device
            .CreateTexture2D(&gpu_desc, None, Some(&mut gpu_tex_opt))
            .map_err(|e| format!("CreateTexture2D (GPU) failed: {e}"))?;
    }
    let gpu_tex = gpu_tex_opt.ok_or_else(|| "Missing GPU texture".to_string())?;
    let dxgi_surface: IDXGISurface = gpu_tex
        .cast()
        .map_err(|e| format!("Cast IDXGISurface failed: {e}"))?;
    let inspectable = unsafe {
        CreateDirect3D11SurfaceFromDXGISurface(&dxgi_surface)
            .map_err(|e| format!("CreateDirect3D11Surface failed: {e}"))?
    };
    let d3d_surface: IDirect3DSurface = inspectable
        .cast()
        .map_err(|e| format!("Cast IDirect3DSurface failed: {e}"))?;

    let staging_desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };

    let mut staging_opt: Option<ID3D11Texture2D> = None;
    unsafe {
        device
            .CreateTexture2D(&staging_desc, None, Some(&mut staging_opt))
            .map_err(|e| format!("CreateTexture2D (staging) failed: {e}"))?;
    }
    let staging_tex = staging_opt.ok_or_else(|| "Missing staging texture".to_string())?;

    Ok((gpu_tex, d3d_surface, staging_tex))
}

fn path_to_file_uri(path: &Path) -> Result<String, String> {
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // Strip WindowsVerbatim `\\?\` prefix if canonicalize added it so WinRT Uri accepts it cleanly
    let clean_str = abs.to_string_lossy();
    let clean_path = PathBuf::from(clean_str.strip_prefix(r"\\?\").unwrap_or(&clean_str));
    url::Url::from_file_path(&clean_path)
        .map(|u| u.to_string())
        .map_err(|_| "Failed to format local file URI".to_string())
}

fn run_video_worker(
    ctx: egui::Context,
    url_str: String,
    shared: Arc<SharedVideoState>,
) -> Result<(), String> {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }

    let local_path = resolve_to_local_file(&url_str, &shared)?;
    if shared.stop_flag.load(Ordering::Relaxed) {
        return Ok(());
    }

    let file_uri_str = path_to_file_uri(&local_path)?;
    let (device, d3d_ctx) = create_d3d11_device()?;

    let uri = Uri::CreateUri(&HSTRING::from(file_uri_str.as_str()))
        .map_err(|e| format!("WinRT Uri error: {e}"))?;
    let source = MediaSource::CreateFromUri(&uri)
        .map_err(|e| format!("MediaSource error: {e}"))?;
    let item = MediaPlaybackItem::Create(&source)
        .map_err(|e| format!("MediaPlaybackItem error: {e}"))?;

    let player = MediaPlayer::new().map_err(|e| format!("MediaPlayer init error: {e}"))?;
    player
        .SetIsLoopingEnabled(true)
        .map_err(|e| format!("SetIsLoopingEnabled error: {e}"))?;
    player
        .SetIsVideoFrameServerEnabled(true)
        .map_err(|e| format!("SetIsVideoFrameServerEnabled error: {e}"))?;

    let mut applied_vol = shared.volume_pct.load(Ordering::Relaxed).min(100);
    let _ = player.SetVolume(applied_vol as f64 / 100.0);

    player
        .SetSource(&item)
        .map_err(|e| format!("SetSource error: {e}"))?;
    player
        .Play()
        .map_err(|e| format!("Play error: {e}"))?;

    let session = player
        .PlaybackSession()
        .map_err(|e| format!("PlaybackSession error: {e}"))?;

    // Wait for video metadata / first decoded frame dimensions
    let start_wait = Instant::now();
    let (mut nat_w, mut nat_h) = (0u32, 0u32);
    while start_wait.elapsed() < Duration::from_secs(15) {
        if shared.stop_flag.load(Ordering::Relaxed) {
            let _ = player.Pause();
            let _ = player.Close();
            return Ok(());
        }
        nat_w = session.NaturalVideoWidth().unwrap_or(0);
        nat_h = session.NaturalVideoHeight().unwrap_or(0);
        if nat_w > 0 && nat_h > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    if nat_w == 0 || nat_h == 0 {
        let _ = player.Close();
        return Err("Unsupported video codec or empty video stream".into());
    }

    // Detect if the video actually has one or more audio tracks
    let audio_track_count = item
        .AudioTracks()
        .and_then(|tracks| tracks.Size())
        .unwrap_or(0);
    shared
        .has_audio
        .store(audio_track_count > 0, Ordering::Relaxed);
    shared.loading.store(false, Ordering::Relaxed);
    ctx.request_repaint();

    // Scale down large 1080p/4K frames to max 960px wide while keeping exact aspect ratio
    let max_w = 960.0_f32;
    let max_h = 540.0_f32;
    let scale = (max_w / nat_w as f32)
        .min(max_h / nat_h as f32)
        .min(1.0);
    let target_w = (((nat_w as f32 * scale) as u32) & !1).max(2);
    let target_h = (((nat_h as f32 * scale) as u32) & !1).max(2);

    let (gpu_tex, d3d_surface, staging_tex) = create_frame_textures(&device, target_w, target_h)?;
    let w_usize = target_w as usize;
    let h_usize = target_h as usize;
    let mut rgba_buf = vec![0u8; w_usize * h_usize * 4];

    let frame_interval = Duration::from_millis(33); // ~30 FPS

    while !shared.stop_flag.load(Ordering::Relaxed) {
        let tick_start = Instant::now();

        let desired_vol = shared.volume_pct.load(Ordering::Relaxed).min(100);
        if desired_vol != applied_vol {
            applied_vol = desired_vol;
            let _ = player.SetVolume(applied_vol as f64 / 100.0);
        }

        if player.CopyFrameToVideoSurface(&d3d_surface).is_ok() {
            unsafe {
                d3d_ctx.CopyResource(&staging_tex, &gpu_tex);
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                if d3d_ctx
                    .Map(&staging_tex, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                    .is_ok()
                {
                    let src_ptr = mapped.pData as *const u8;
                    let pitch = mapped.RowPitch as usize;
                    if !src_ptr.is_null() && pitch >= w_usize * 4 {
                        for y in 0..h_usize {
                            let row = std::slice::from_raw_parts(src_ptr.add(y * pitch), w_usize * 4);
                            let dst_row = &mut rgba_buf[y * w_usize * 4..(y + 1) * w_usize * 4];
                            for x in 0..w_usize {
                                let b = row[x * 4];
                                let g = row[x * 4 + 1];
                                let r = row[x * 4 + 2];
                                dst_row[x * 4] = r;
                                dst_row[x * 4 + 1] = g;
                                dst_row[x * 4 + 2] = b;
                                dst_row[x * 4 + 3] = 255;
                            }
                        }
                        d3d_ctx.Unmap(&staging_tex, 0);

                        let img = ColorImage::from_rgba_unmultiplied([w_usize, h_usize], &rgba_buf);
                        if let Ok(mut guard) = shared.latest_frame.lock() {
                            *guard = Some(img);
                        }
                        ctx.request_repaint();
                    } else {
                        d3d_ctx.Unmap(&staging_tex, 0);
                    }
                }
            }
        }

        let elapsed = tick_start.elapsed();
        if elapsed < frame_interval {
            std::thread::sleep(frame_interval - elapsed);
        }
    }

    let _ = player.Pause();
    let _ = player.Close();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_mp4_and_webm_urls() {
        assert!(VideoBgPlayer::is_video_url("https://example.com/bg.webm"));
        assert!(VideoBgPlayer::is_video_url("https://example.com/bg.MP4?token=123#loop"));
        assert!(VideoBgPlayer::is_video_url("\"C:\\Videos\\test.webm\""));
        assert!(!VideoBgPlayer::is_video_url("https://example.com/pic.png"));
        assert!(!VideoBgPlayer::is_video_url("https://example.com/anim.gif"));
        assert!(!VideoBgPlayer::is_video_url(""));
    }

    #[test]
    fn initializes_d3d11_and_winrt_surface_and_mediaplayer() {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let (dev, _ctx) = create_d3d11_device().expect("D3D11 device creation");
        let (_gpu, _surf, _stage) =
            create_frame_textures(&dev, 320, 180).expect("WinRT Direct3DSurface creation");
        let player = MediaPlayer::new().expect("WinRT MediaPlayer creation");
        player.SetIsLoopingEnabled(true).unwrap();
        player.SetIsVideoFrameServerEnabled(true).unwrap();
        player.SetVolume(0.5).unwrap();
        player.Close().unwrap();
    }
}
