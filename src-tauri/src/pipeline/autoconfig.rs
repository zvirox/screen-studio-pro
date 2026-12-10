//! Phase 12.3 — empirical hardware auto-configuration (capability core).
//! Given which hardware encoders the machine actually has (the existing
//! `encode::Availability` probe), recommend a concrete encoder + a quality
//! preset so a first-run user gets a record-ready target without guessing.
//! The empirical encode-speed benchmark and the first-run wizard UI build on
//! this; the recommendation is pure and testable.

/// A recommended encoder + preset for this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recommendation {
    pub encoder: String,
    pub preset_id: String,
    pub reason: String,
}

/// Recommend an encoder and preset from the available hardware encoders.
/// Hardware (VAAPI preferred, then NVENC) → the 1080p60 YouTube target;
/// no hardware → CPU x264 at the lighter 720p30 Discord target so a low-end
/// machine stays responsive.
pub fn recommend(vaapi: bool, nvenc: bool) -> Recommendation {
    if vaapi {
        Recommendation {
            encoder: "vaapi".into(),
            preset_id: "youtube".into(),
            reason: "Hardware VAAPI encoder available".into(),
        }
    } else if nvenc {
        Recommendation {
            encoder: "nvenc".into(),
            preset_id: "youtube".into(),
            reason: "Hardware NVENC encoder available".into(),
        }
    } else {
        Recommendation {
            encoder: "x264".into(),
            preset_id: "discord".into(),
            reason: "No hardware encoder; using CPU x264 at a lighter target".into(),
        }
    }
}

/// 12.3: pick the fastest encoder from measured throughput samples
/// `(encoder_name, fps)`. The 2 s first-run benchmark produces these; a
/// zero/empty sample set (benchmark unavailable) returns None so the caller
/// falls back to the capability recommendation.
pub fn pick_fastest(candidates: &[(String, f64)]) -> Option<String> {
    candidates
        .iter()
        .filter(|(_, fps)| *fps > 0.0)
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(encoder, _)| encoder.clone())
}

/// 12.3: empirical encode-throughput benchmark. The capability probe
/// says which hardware encoders *exist*; this measures which is actually
/// fastest on this machine (shared-iGPU contention, driver quirks). Each
/// available backend encodes the same synthetic 720p frames (content
/// varies per frame so the encode work is real); a backend that fails to
/// open or encode yields no sample, and the caller falls back to the
/// capability recommendation via [`pick_fastest`].
#[cfg(feature = "encode")]
pub fn benchmark_encoders() -> Vec<(String, f64)> {
    benchmark_encoders_sized(90)
}

/// [`benchmark_encoders`] at an explicit frame count (tests use a small
/// count so the suite stays light under parallel load).
#[cfg(feature = "encode")]
fn benchmark_encoders_sized(frames: u64) -> Vec<(String, f64)> {
    const WIDTH: u32 = 1280;
    const HEIGHT: u32 = 720;
    use std::time::Instant;

    let preset = crate::pipeline::presets::resolve("youtube");
    // Four rotating content variants: minting fresh buffers per frame
    // would measure memcpy, not encode throughput.
    let stride = (WIDTH * 4) as usize;
    let variants: Vec<Vec<u8>> = (0..4u8)
        .map(|v| {
            (0..stride * HEIGHT as usize)
                .map(|i| (v as usize ^ i) as u8)
                .collect()
        })
        .collect();

    let mut samples = Vec::new();
    for backend in ["vaapi", "nvenc", "x264"] {
        let started = Instant::now();
        let run = (|| -> Result<(), crate::util::error::CoreError> {
            use crate::encode::{Encoder, HwKind};
            let selection = crate::encode::select_encoder(
                backend,
                (WIDTH, HEIGHT),
                crate::pipeline::presets::x264_options(&preset),
            )?;
            let spec = crate::pipeline::muxer::VideoSpec {
                codec: ffmpeg_next::codec::Id::H264,
                width: WIDTH,
                height: HEIGHT,
                pix_fmt: selection.pix_fmt,
                frame_rate: (preset.fps, 1),
                options: selection.options.clone(),
            };
            let (video_opened, hw_ctx) =
                crate::pipeline::muxer::open_selected_video_encoder(&spec, &selection, true)?;
            let mut encoder: Box<dyn Encoder> = match (selection.hw, hw_ctx) {
                (Some(HwKind::Vaapi), Some(ctx)) => {
                    Box::new(crate::encode::hw_vaapi::VaapiEncoder::from_open(
                        video_opened,
                        ctx,
                        (WIDTH, HEIGHT),
                    )?)
                }
                (Some(HwKind::Cuda), Some(ctx)) => {
                    Box::new(crate::encode::hw_nvenc::NvencEncoder::from_open(
                        video_opened,
                        ctx,
                        (WIDTH, HEIGHT),
                    )?)
                }
                (None, None) => Box::new(crate::encode::sw_x264::SwX264::from_open(video_opened)),
                _ => {
                    return Err(crate::util::error::CoreError::encoder(
                        "encoder.init_failed",
                        false,
                        "The video encoder could not initialize its hardware context.",
                    ));
                }
            };
            for n in 0..frames {
                let frame = crate::pipeline::Frame {
                    width: WIDTH,
                    height: HEIGHT,
                    stride: stride as u32,
                    layout: crate::pipeline::FrameLayout::Bgrx,
                    pts_us: n * 16_666,
                    data: variants[(n % 4) as usize].clone(),
                    dmabuf: None,
                };
                encoder.encode(&frame)?;
            }
            encoder.finish()?;
            Ok(())
        })();
        match run {
            Ok(()) => {
                let elapsed = started.elapsed().as_secs_f64();
                if elapsed > 0.0 {
                    samples.push((backend.to_string(), frames as f64 / elapsed));
                }
            }
            Err(err) => {
                tracing::debug!(backend, code = %err.code(), "encoder benchmark skipped");
            }
        }
    }
    samples
}

#[cfg(not(feature = "encode"))]
pub fn benchmark_encoders() -> Vec<(String, f64)> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vaapi_is_preferred() {
        let r = recommend(true, true);
        assert_eq!(r.encoder, "vaapi");
        assert_eq!(r.preset_id, "youtube");
    }

    #[test]
    fn nvenc_when_no_vaapi() {
        let r = recommend(false, true);
        assert_eq!(r.encoder, "nvenc");
        assert_eq!(r.preset_id, "youtube");
    }

    #[test]
    fn cpu_falls_back_to_a_lighter_target() {
        let r = recommend(false, false);
        assert_eq!(r.encoder, "x264");
        assert_eq!(r.preset_id, "discord");
    }

    #[cfg(feature = "encode")]
    #[test]
    fn recommended_preset_ids_exist() {
        for (v, n) in [(true, false), (false, true), (false, false)] {
            let r = recommend(v, n);
            assert_eq!(
                crate::pipeline::presets::resolve(&r.preset_id).id,
                r.preset_id
            );
        }
    }

    #[test]
    fn pick_fastest_selects_the_highest_fps() {
        let c = vec![
            ("x264".to_string(), 120.0),
            ("vaapi".to_string(), 240.0),
            ("nvenc".to_string(), 200.0),
        ];
        assert_eq!(pick_fastest(&c).as_deref(), Some("vaapi"));
    }

    #[cfg(feature = "encode")]
    #[test]
    fn benchmark_produces_positive_samples() {
        // Small frame count: real encodes, but light under parallel load.
        let samples = benchmark_encoders_sized(12);
        assert!(
            !samples.is_empty(),
            "at least the software encoder benchmarks"
        );
        assert!(samples.iter().all(|(_, fps)| *fps > 0.0));
        assert!(pick_fastest(&samples).is_some());
        eprintln!("benchmark samples: {samples:?}");
    }

    #[test]
    fn pick_fastest_ignores_zero_and_empty() {
        assert_eq!(pick_fastest(&[]), None);
        assert_eq!(
            pick_fastest(&[("x264".to_string(), 0.0)]),
            None,
            "a failed benchmark falls back"
        );
    }
}
