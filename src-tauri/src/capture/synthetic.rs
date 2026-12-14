//! A0.3 — deterministic synthetic capture source for tests and headless
//! live gates. Emits BGRA frames with a known structure (gradient base,
//! a red 32×32 marker square at (16,16), and the frame tick burned in
//! top-right as block digits) so pipeline/integration tests can assert
//! on content, not just shapes. Compiled only under `cfg(test)` or the
//! `synthetic-source` feature; at runtime `SSP_SYNTHETIC_SOURCE=1` makes
//! `source_select` return this source instead of opening the portal
//! picker (ARCHITECTURE §5.3). Never in default/release builds.

// Test-support module: most items are consumed only by tests or the
// synthetic-source headless branch, so dead-code lints would fire in
// every other build configuration.
#![allow(dead_code)]

use super::{LiveSource, SourceCapabilities, SourcePreview, SourceSelected};
#[cfg(feature = "encode")]
use crate::pipeline::{DEFAULT_CAPACITY, FrameBus, Push};
use crate::pipeline::{Frame, FrameLayout};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Default synthetic geometry: small enough to render cheaply in tests,
/// large enough for marker/counter placement checks.
pub const DEFAULT_WIDTH: u32 = 640;
pub const DEFAULT_HEIGHT: u32 = 360;
pub const DEFAULT_FPS: u32 = 30;

/// Marker square: pure red (BGRA 0,0,255,255), 32×32 at (16,16).
pub const MARKER_X: u32 = 16;
pub const MARKER_Y: u32 = 16;
pub const MARKER_SIZE: u32 = 32;

/// 3×5 digit patterns (rows top→bottom, 3 bits each), for the burned-in
/// frame counter. `#` = lit pixel block.
const DIGITS: [[[bool; 3]; 5]; 10] = [
    // 0
    [
        [true, true, true],
        [true, false, true],
        [true, false, true],
        [true, false, true],
        [true, true, true],
    ],
    // 1
    [
        [false, true, false],
        [true, true, false],
        [false, true, false],
        [false, true, false],
        [true, true, true],
    ],
    // 2
    [
        [true, true, true],
        [false, false, true],
        [true, true, true],
        [true, false, false],
        [true, true, true],
    ],
    // 3
    [
        [true, true, true],
        [false, false, true],
        [false, true, true],
        [false, false, true],
        [true, true, true],
    ],
    // 4
    [
        [true, false, true],
        [true, false, true],
        [true, true, true],
        [false, false, true],
        [false, false, true],
    ],
    // 5
    [
        [true, true, true],
        [true, false, false],
        [true, true, true],
        [false, false, true],
        [true, true, true],
    ],
    // 6
    [
        [true, true, true],
        [true, false, false],
        [true, true, true],
        [true, false, true],
        [true, true, true],
    ],
    // 7
    [
        [true, true, true],
        [false, false, true],
        [false, true, false],
        [false, true, false],
        [false, true, false],
    ],
    // 8
    [
        [true, true, true],
        [true, false, true],
        [true, true, true],
        [true, false, true],
        [true, true, true],
    ],
    // 9
    [
        [true, true, true],
        [true, false, true],
        [true, true, true],
        [false, false, true],
        [true, true, true],
    ],
];

/// Pure frame renderer: packed BGRA, `width * height * 4` bytes.
/// Deterministic in (tick, width, height) — golden-test safe.
pub fn render_frame(tick: u64, width: u32, height: u32) -> Vec<u8> {
    let w = width.max(1) as usize;
    let h = height.max(1) as usize;
    let mut buf = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            buf[i] = if w > 1 { (x * 255 / (w - 1)) as u8 } else { 0 };
            buf[i + 1] = if h > 1 { (y * 255 / (h - 1)) as u8 } else { 0 };
            buf[i + 2] = ((tick as usize * 13 + x) % 256) as u8;
            buf[i + 3] = 255;
        }
    }
    // Marker square (drawn after the gradient, before the counter).
    let mx = MARKER_X as usize;
    let my = MARKER_Y as usize;
    let ms = MARKER_SIZE as usize;
    for y in my..(my + ms).min(h) {
        for x in mx..(mx + ms).min(w) {
            let i = (y * w + x) * 4;
            buf[i] = 0;
            buf[i + 1] = 0;
            buf[i + 2] = 255;
            buf[i + 3] = 255;
        }
    }
    // Burned-in tick counter, top-right, 3×3 blocks per font pixel.
    let text = tick.to_string();
    let scale = 3usize;
    let digit_w = 3 * scale;
    let gap = scale;
    let total_w = text.len() * digit_w + (text.len().saturating_sub(1)) * gap;
    let origin_x = w.saturating_sub(total_w + 8);
    let origin_y = 8usize;
    for (ci, ch) in text.chars().enumerate() {
        let Some(digit) = ch.to_digit(10) else {
            continue;
        };
        let glyph = DIGITS[digit as usize];
        for (row, pixels) in glyph.iter().enumerate() {
            for (col, lit) in pixels.iter().enumerate() {
                if !lit {
                    continue;
                }
                let px = origin_x + ci * (digit_w + gap) + col * scale;
                let py = origin_y + row * scale;
                for dy in 0..scale {
                    for dx in 0..scale {
                        let (x, y) = (px + dx, py + dy);
                        if x < w && y < h {
                            let i = (y * w + x) * 4;
                            buf[i] = 255;
                            buf[i + 1] = 255;
                            buf[i + 2] = 255;
                            buf[i + 3] = 255;
                        }
                    }
                }
            }
        }
    }
    buf
}

/// The deterministic `LiveSource`: a generator thread pushing rendered
/// frames onto its own `FrameBus` at a fixed cadence until stopped.
pub struct SyntheticSource {
    source_id: String,
    width: u32,
    height: u32,
    fps: u32,
    #[cfg(feature = "encode")]
    frame_bus: Arc<FrameBus>,
    drops: Arc<AtomicU64>,
    live: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SyntheticSource {
    /// Start at the default geometry (640×360@30).
    pub fn start(source_id: String) -> Self {
        Self::start_with(source_id, DEFAULT_WIDTH, DEFAULT_HEIGHT, DEFAULT_FPS)
    }

    /// Start with explicit geometry; dimensions round DOWN to even
    /// (encoder law) with a 64×64 floor so marker/counter always fit.
    pub fn start_with(source_id: String, width: u32, height: u32, fps: u32) -> Self {
        let width = (width & !1).max(64);
        let height = (height & !1).max(64);
        let fps = fps.max(1);
        let stop = Arc::new(AtomicBool::new(false));
        let live = Arc::new(AtomicBool::new(true));
        let drops = Arc::new(AtomicU64::new(0));
        #[cfg(feature = "encode")]
        let frame_bus = Arc::new(FrameBus::new(DEFAULT_CAPACITY));
        let thread = {
            let stop = stop.clone();
            let live = live.clone();
            let drops = drops.clone();
            #[cfg(feature = "encode")]
            let frame_bus = frame_bus.clone();
            std::thread::spawn(move || {
                let interval = Duration::from_micros(1_000_000 / u64::from(fps));
                // Wall-domain pts like every real producer (portal frames
                // carry wall µs): the session anchors audio against the
                // first frame's raw pts, so a zero-based clock would put
                // audio stamps a full epoch ahead of video (found live
                // 2026-12-14: audio wire pts ≈ 1.797e15 while video sat
                // near 0, corrupting both container durations). Content
                // determinism is unaffected — pts is not rendered.
                let base_us = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_micros() as u64)
                    .unwrap_or(0);
                let mut tick: u64 = 0;
                while !stop.load(Ordering::Relaxed) {
                    let started = Instant::now();
                    let data = render_frame(tick, width, height);
                    #[cfg(feature = "encode")]
                    {
                        let frame = Frame {
                            width,
                            height,
                            stride: width * 4,
                            layout: FrameLayout::Bgra,
                            pts_us: base_us + tick * 1_000_000 / u64::from(fps),
                            data,
                            dmabuf: None,
                        };
                        if matches!(frame_bus.try_push(frame), Push::Full(_)) {
                            drops.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    #[cfg(not(feature = "encode"))]
                    {
                        let _ = data;
                        let _ = (&drops, base_us);
                    }
                    tick += 1;
                    let elapsed = started.elapsed();
                    if elapsed < interval {
                        std::thread::sleep(interval - elapsed);
                    }
                }
                live.store(false, Ordering::Relaxed);
            })
        };
        Self {
            source_id,
            width,
            height,
            fps,
            #[cfg(feature = "encode")]
            frame_bus,
            drops,
            live,
            stop,
            thread: Some(thread),
        }
    }

    /// The §2.1 selection reply this source hands `source_select`
    /// (mirrors the portal monitor reply shape; preview mailbox is
    /// intentionally absent — synthetic stills are not a product path).
    pub fn selected_reply(&self) -> SourceSelected {
        SourceSelected {
            source_id: self.source_id.clone(),
            kind: "monitor",
            label: "Synthetic source".to_owned(),
            capabilities: SourceCapabilities {
                fps: self.fps,
                width: self.width,
                height: self.height,
                cursor: true,
                region: true,
            },
            preview: SourcePreview {
                mode: "stills_jpeg",
                fps: 8,
            },
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn fps(&self) -> u32 {
        self.fps
    }
}

#[async_trait::async_trait]
impl LiveSource for SyntheticSource {
    fn source_id(&self) -> &str {
        &self.source_id
    }

    fn is_live(&self) -> bool {
        self.live.load(Ordering::Relaxed)
    }

    fn stop_frames(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }

    async fn close(&mut self) {
        self.stop_frames();
    }

    fn drops(&self) -> Option<Arc<AtomicU64>> {
        Some(self.drops.clone())
    }

    #[cfg(feature = "encode")]
    fn frame_bus(&self) -> Option<Arc<FrameBus>> {
        Some(self.frame_bus.clone())
    }

    #[cfg(feature = "encode")]
    fn geometry(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

/// Runtime gate for the headless path (ARCHITECTURE §5.3): enabled when
/// `SSP_SYNTHETIC_SOURCE` is set to anything but empty/`0`. Only honored
/// in `synthetic-source` feature builds (the caller cfgs this).
#[cfg(feature = "synthetic-source")]
pub fn env_enabled() -> bool {
    match std::env::var("SSP_SYNTHETIC_SOURCE") {
        Ok(v) => !v.is_empty() && v != "0",
        Err(_) => false,
    }
}

/// Golden-frame compare (test builds): decode `png_path`, compare
/// against the frame's BGRA pixels with a per-channel tolerance. On
/// mismatch, writes a diff PNG (`<stem>_diff.png` beside the golden)
/// and errors with the max channel diff + differing-pixel count.
#[cfg(test)]
pub fn assert_frame_matches_png(
    frame: &Frame,
    png_path: &std::path::Path,
    tolerance: u8,
) -> Result<(), String> {
    let img = image::open(png_path)
        .map_err(|e| format!("golden {} unreadable: {e}", png_path.display()))?
        .to_rgba8();
    if img.width() != frame.width || img.height() != frame.height {
        return Err(format!(
            "golden {} is {}x{} but frame is {}x{}",
            png_path.display(),
            img.width(),
            img.height(),
            frame.width,
            frame.height
        ));
    }
    let mut max_diff: i32 = 0;
    let mut differing: u64 = 0;
    let mut diff = image::RgbaImage::new(frame.width, frame.height);
    for y in 0..frame.height {
        for x in 0..frame.width {
            let i = ((y * frame.stride + x * 4) as usize).min(frame.data.len().saturating_sub(4));
            let (b, g, r, a) = (
                frame.data[i],
                frame.data[i + 1],
                frame.data[i + 2],
                frame.data[i + 3],
            );
            let golden = img.get_pixel(x, y);
            let d = [
                (i32::from(r) - i32::from(golden[0])).abs(),
                (i32::from(g) - i32::from(golden[1])).abs(),
                (i32::from(b) - i32::from(golden[2])).abs(),
                (i32::from(a) - i32::from(golden[3])).abs(),
            ];
            let worst = d.iter().copied().max().unwrap_or(0);
            max_diff = max_diff.max(worst);
            if worst > i32::from(tolerance) {
                differing += 1;
                diff.put_pixel(x, y, image::Rgba([255, 0, 255, 255]));
            } else {
                diff.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
    }
    if differing == 0 {
        return Ok(());
    }
    let diff_path = png_path.with_file_name(format!(
        "{}_diff.png",
        png_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("golden")
    ));
    let _ = diff.save(&diff_path);
    Err(format!(
        "frame differs from golden {}: {differing} pixels beyond tolerance {tolerance} \
         (max channel diff {max_diff}); diff written to {}",
        png_path.display(),
        diff_path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(buf: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * width + x) * 4) as usize;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
    }

    #[test]
    fn render_is_deterministic_and_marks_the_square() {
        let a = render_frame(7, 640, 360);
        let b = render_frame(7, 640, 360);
        assert_eq!(a, b, "same tick renders byte-identical frames");
        // Marker centre is pure red in BGRA.
        assert_eq!(pixel(&a, 640, 32, 32), [0, 0, 255, 255]);
        // Marker corner is red; one pixel outside stays gradient.
        assert_eq!(pixel(&a, 640, MARKER_X, MARKER_Y), [0, 0, 255, 255]);
        assert_ne!(pixel(&a, 640, MARKER_X - 1, MARKER_Y), [0, 0, 255, 255]);
        // Counter burns in: tick 7 lights white pixels top-right that
        // tick 8 (different last digit) does not render identically.
        assert_ne!(a, render_frame(8, 640, 360));
        assert_ne!(a, render_frame(6, 640, 360));
    }

    #[test]
    fn render_counter_corner_is_white_for_lit_segments() {
        let buf = render_frame(0, 640, 360);
        // Digit 0 top row is fully lit: the block at the counter origin
        // (top-right, y=8) must contain white pixels.
        let mut whites = 0;
        for y in 8..8 + 15 {
            for x in 640 - 40..640 - 8 {
                if pixel(&buf, 640, x, y) == [255, 255, 255, 255] {
                    whites += 1;
                }
            }
        }
        assert!(
            whites > 20,
            "digit 0 should burn in white blocks, got {whites}"
        );
    }

    #[cfg(feature = "encode")]
    #[test]
    fn source_streams_monotonic_frames_then_stops() {
        let mut src = SyntheticSource::start_with("src_test".into(), 320, 240, 60);
        assert!(src.is_live());
        let bus = src.frame_bus().expect("encode bus");
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut frames = Vec::new();
        while frames.len() < 3 && Instant::now() < deadline {
            if let Some(f) = bus.try_pop() {
                frames.push(f);
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        assert_eq!(frames.len(), 3, "synthetic source yields frames promptly");
        assert!(frames[0].pts_us < frames[1].pts_us && frames[1].pts_us < frames[2].pts_us);
        assert_eq!((frames[0].width, frames[0].height), (320, 240));
        // Marker survives the bus untouched.
        assert_eq!(pixel(&frames[0].data, 320, 32, 32), [0, 0, 255, 255]);
        let reply = src.selected_reply();
        assert_eq!(reply.capabilities.fps, 60);
        src.stop_frames();
        assert!(!src.is_live());
    }

    #[test]
    fn golden_compare_passes_and_reports_diffs() {
        let dir = tempfile::tempdir().expect("tmp");
        let png = dir.path().join("golden.png");
        let data = render_frame(3, 320, 240);
        let mut img = image::RgbaImage::new(320, 240);
        for y in 0..240u32 {
            for x in 0..320u32 {
                let i = ((y * 320 + x) * 4) as usize;
                img.put_pixel(
                    x,
                    y,
                    image::Rgba([data[i + 2], data[i + 1], data[i], data[i + 3]]),
                );
            }
        }
        img.save(&png).expect("golden writes");
        let frame = Frame {
            width: 320,
            height: 240,
            stride: 320 * 4,
            layout: FrameLayout::Bgra,
            pts_us: 0,
            data: data.clone(),
            dmabuf: None,
        };
        assert_frame_matches_png(&frame, &png, 0).expect("identical frame matches golden");
        // Corrupt one pixel inside the tolerance-exceeding range.
        let mut bad = frame.clone();
        bad.data[0] = bad.data[0].wrapping_add(200);
        let err = assert_frame_matches_png(&bad, &png, 2).expect_err("corruption must fail");
        assert!(
            err.contains("diff"),
            "failure names the diff artifact: {err}"
        );
        assert!(dir.path().join("golden_diff.png").exists());
    }
}
