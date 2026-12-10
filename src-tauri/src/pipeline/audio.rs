//! Audio handoff — the 2.1 counterpart of the video [`FrameBus`]:
//! one capture producer (mic or desktop stream callback) → one consumer
//! (the recording session's audio mixer/encoder thread).
//!
//! §6 laws implemented (mirroring pipeline/mod.rs):
//! - "Buses, not copies": one bounded SpSc ring, lock-free — producer owns
//!   the write cursor, consumer the read cursor, Release-publish /
//!   Acquire-observe, no std Mutex on the media path.
//! - Backpressure: the ring is FIXED capacity; try_push drops NEWEST and
//!   counts (the producer cannot wait — it runs on a PipeWire/cpal
//!   real-time callback).
//! - API §6 standing flag: samples stay in this process; only counters
//!   reach the stats layer.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// API §2.3: take-snapshot audio plan, shared by IPC and tray starts.
/// Muted inputs still capture/drain at zero gain. Loss callbacks only log;
/// the mixer emits the single device-lost event from the disabled ring.
#[cfg(feature = "encode")]
/// 11.3: true when the mic and desktop are the SAME node (a duplicate
/// monitoring sink or the monitor picked as the mic) — the feedback loop
/// the anti-feedback guard mutes.
fn devices_collide(mic: &Option<String>, desktop: &Option<String>) -> bool {
    matches!((mic, desktop), (Some(a), Some(b)) if a == b)
}

#[cfg(feature = "encode")]
pub fn build_audio_plan(
    audio: &crate::settings::Audio,
    audio_tracks: &[crate::settings::AudioChannelMap],
) -> Result<Option<super::session::AudioPlan>, crate::util::error::CoreError> {
    use crate::capture::audio::{AudioChannel, ChannelConfig, OnLost, start_desktop, start_mic};
    let on_lost = || -> OnLost {
        Box::new(|reason: &str| {
            tracing::error!(reason, "audio capture source lost");
        })
    };
    let mut producers = Vec::new();
    let mut channels = Vec::new();
    // 11.3 anti-feedback: if the mic and desktop resolve to the SAME node
    // (a duplicate monitoring sink / the monitor picked as the mic), the
    // loop would howl — auto-mute the desktop and flag it in the row note.
    let collision = devices_collide(&audio.mic_device_id, &audio.desktop_device_id);
    if collision {
        tracing::warn!(
            "mic and desktop resolve to the same node; muting desktop to break the feedback loop"
        );
    }
    let desktop_muted = audio.desktop_muted || collision;
    if audio.mic_enabled {
        let config = ChannelConfig {
            channel: AudioChannel::Mic,
            enabled: true,
            muted: audio.mic_muted,
            device_id: audio.mic_device_id.clone(),
            level: audio.mic_level,
            noise_suppression: audio.noise_suppression,
        };
        let ring = std::sync::Arc::new(AudioRing::new(DEFAULT_RING_CAPACITY));
        producers.push(start_mic(&config, ring.clone(), on_lost())?);
        channels.push(MixSource {
            ring,
            gain: if audio.mic_muted {
                0.0
            } else {
                crate::capture::audio::channel_gain(audio.mic_level)
            },
            channel: AudioChannel::Mic,
        });
    }
    if audio.desktop_audio {
        let config = ChannelConfig {
            channel: AudioChannel::Desktop,
            enabled: true,
            muted: desktop_muted,
            // 11.4: on a collision the pinned id names the MIC's node —
            // resolving it on the desktop leg (`resolve_sink_node`)
            // would fail the whole take instead of muting. Follow the
            // default sink instead; the gain below stays 0 (muted).
            device_id: if collision {
                None
            } else {
                audio.desktop_device_id.clone()
            },
            level: audio.desktop_level,
            noise_suppression: false,
        };
        let ring = std::sync::Arc::new(AudioRing::new(DEFAULT_RING_CAPACITY));
        producers.push(start_desktop(&config, ring.clone(), on_lost())?);
        channels.push(MixSource {
            ring,
            gain: if desktop_muted {
                0.0
            } else {
                crate::capture::audio::channel_gain(audio.desktop_level)
            },
            channel: AudioChannel::Desktop,
        });
    }
    if channels.is_empty() {
        return Ok(None);
    }
    // DATABASE §2.1: metadata describes the same snapshot used above, with
    // the 11.1 output track each source lands on (default 0 = the single mix).
    let track_of = |source_id: &str| -> u16 {
        audio_tracks
            .iter()
            .find(|m| m.source_id == source_id)
            .map(|m| m.track_index)
            .unwrap_or(0)
    };
    let row_note = serde_json::json!([
        { "source": "mic", "device": audio.mic_device_id, "used": audio.mic_enabled, "track": track_of("mic") },
        { "source": "desktop", "device": audio.desktop_device_id, "used": audio.desktop_audio, "track": track_of("desktop"), "collisionMuted": collision },
    ])
    .to_string();
    Ok(Some(super::session::AudioPlan {
        producers,
        channels,
        row_note: Some(row_note),
        audio_tracks: audio_tracks.to_vec(),
        ducking: audio.ducking,
    }))
}

/// Default capacity in SAMPLES (interleaved stereo f32): 2^16 samples =
/// 32 Ki stereo frames ≈ 683 ms at 48 kHz. Roomy enough to ride out a
/// scheduler hiccup on the mixer thread, small enough that a stalled
/// consumer never balloons memory (§6).
pub const DEFAULT_RING_CAPACITY: usize = 1 << 16;

/// The audio SpSc ring. All cursor/counter invariants are the FrameBus
/// ones (pipeline/mod.rs); this ring moves f32 SAMPLES in frame-aligned
/// calls instead of owned frames.
pub struct AudioRing {
    /// Interleaved stereo sample slots; length = capacity, power of two
    /// (index masking, same law as the video bus).
    buf: UnsafeCell<Box<[f32]>>,
    /// Producer-owned write cursor (monotonic, NOT masked; video: head).
    head: AtomicUsize,
    /// Consumer-owned read cursor (monotonic, NOT masked; video: tail).
    tail: AtomicUsize,
    /// Capacity mask — `capacity - 1`.
    mask: usize,
    /// Producer-lost latch (device gone mid-take): the consumer stops
    /// treating emptiness as a stall and pads silence instead.
    disabled: AtomicBool,
    /// §6 stats discipline: samples dropped at the full-ring boundary.
    dropped: AtomicU64,
}

// SAFETY: classic SPSC — `head` and `dropped` are written ONLY by the
// single producer thread, `tail` ONLY by the single consumer thread;
// `disabled` is a one-way AtomicBool latch. Slot access is mutually
// exclusive: the producer writes only positions the consumer has already
// published as free (tail-advanced), the consumer reads only positions
// the producer has published as ready (head-advanced), both arriving via
// Release/Acquire on the published cursor. Samples are plain f32 (no
// interior mutability beyond the slot handoff). Send+Sync are therefore
// sound: one producer, one consumer is enforced by construction sites
// (capture callbacks → session mixer), the same discipline FrameBus uses.
unsafe impl Send for AudioRing {}
unsafe impl Sync for AudioRing {}

impl AudioRing {
    /// `capacity` is in SAMPLES and must be a power of two.
    pub fn new(capacity: usize) -> Self {
        assert!(
            capacity.is_power_of_two() && capacity >= 2,
            "audio ring capacity must be a power of two (samples)"
        );
        Self {
            buf: UnsafeCell::new(vec![0.0f32; capacity].into_boxed_slice()),
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            mask: capacity - 1,
            disabled: AtomicBool::new(false),
            dropped: AtomicU64::new(0),
        }
    }

    /// Producer side: pushes interleaved samples (caller keeps them
    /// FRAME-ALIGNED — even count). Returns the number of FRAMES pushed;
    /// when the ring fills mid-call, the remainder of THIS window is
    /// dropped NEWEST and counted (§6: the producer never blocks; a
    /// full ring means the mixer stalled, so all newly arriving audio
    /// is lost the way OBS loses capture on XRUN).
    pub fn try_push(&self, samples: &[f32]) -> usize {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        let free = capacity_of(self.mask) - head.wrapping_sub(tail);
        let fit = (samples.len() / 2).min(free / 2);
        if self.disabled.load(Ordering::Acquire) {
            return 0;
        }
        // SAFETY: the producer is the ONLY writer of positions in
        // [tail+capacity, head) — i.e. slots the consumer has released.
        // Each slot index below is strictly free per the `fit` bound.
        let buf = unsafe { &mut *self.buf.get() };
        for frame in 0..fit {
            buf[(head.wrapping_add(frame * 2)) & self.mask] = samples[frame * 2];
            buf[(head.wrapping_add(frame * 2 + 1)) & self.mask] = samples[frame * 2 + 1];
        }
        // Publish AFTER the samples are in their slots — the consumer
        // observing head must never read a half-written window.
        self.head
            .store(head.wrapping_add(fit * 2), Ordering::Release);
        // Samples of this call's tail that did not fit are dropped newest.
        let dropped_frames = samples.len() / 2 - fit;
        if dropped_frames > 0 {
            self.dropped
                .fetch_add(dropped_frames as u64, Ordering::Relaxed);
        }
        fit
    }

    /// Consumer side: drains up to `out.len()` samples into `out`,
    /// returning how many were copied (caller keeps windows frame-aligned;
    /// the returned count will be even for even windows). Empty ring → 0.
    pub fn pop(&self, out: &mut [f32]) -> usize {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        let avail = head.wrapping_sub(tail);
        let take = out.len().min(avail);
        if take == 0 {
            return 0;
        }
        // SAFETY: positions [tail, tail+take) are published-ready (the
        // producer advanced head past them, Release above proves the
        // writes completed) and only the consumer reads them. Masked
        // indices wrap past `capacity` onto slots already consumed —
        // still owned by this side.
        let buf = unsafe { &*self.buf.get() };
        for (i, slot) in out.iter_mut().take(take).enumerate() {
            *slot = buf[(tail.wrapping_add(i)) & self.mask];
        }
        self.tail.store(tail.wrapping_add(take), Ordering::Release);
        take
    }

    /// Samples currently buffered (even for frame-aligned use; can never
    /// exceed the capacity — the §6 bounded-growth invariant, asserted
    /// in tests).
    pub fn len(&self) -> usize {
        let tail = self.tail.load(Ordering::Acquire);
        self.head.load(Ordering::Acquire).wrapping_sub(tail)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Producer-lost latch (channel fails mid-take): future pushes are
    /// refused; the mixer pads silence for this channel. Idempotent.
    pub fn disable(&self) {
        self.disabled.store(true, Ordering::Release);
    }

    pub fn is_disabled(&self) -> bool {
        self.disabled.load(Ordering::Acquire)
    }

    /// Total FRAMES dropped at the full-ring boundary (stats feed).
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

/// Capacity in samples (the struct's masked width, `mask + 1`) — the
/// producer side computes free space against it.
fn capacity_of(mask: usize) -> usize {
    mask.wrapping_add(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(values: &[f32]) -> Vec<f32> {
        // Mono helper: duplicate every sample to L/R interleave.
        values.iter().flat_map(|v| [*v, *v]).collect()
    }

    #[test]
    fn push_pop_round_trips_in_order() {
        let ring = AudioRing::new(16);
        let pushed = ring.try_push(&frames(&[0.1, 0.2, 0.3]));
        assert_eq!(pushed, 3, "frames pushed");
        let mut out = [0.0f32; 6];
        assert_eq!(ring.pop(&mut out), 6, "samples popped");
        assert_eq!(out, frames(&[0.1, 0.2, 0.3]).as_slice());
    }

    #[test]
    fn ring_wraps_across_the_mask() {
        // Capacity 16 samples = 8 frames. Push 4, pop 2 frames, push 3
        // more: the write cursor wraps over the mask while the tail
        // follows, proving masked (non-linear) indexing.
        let ring = AudioRing::new(16);
        assert_eq!(ring.try_push(&frames(&[1.0, 2.0, 3.0, 4.0])), 4);
        let mut out = [0.0f32; 4];
        assert_eq!(ring.pop(&mut out), 4);
        assert_eq!(ring.try_push(&frames(&[5.0, 6.0, 7.0])), 3);
        let mut rest = [0.0f32; 10];
        assert_eq!(ring.pop(&mut rest), 10);
        assert_eq!(rest, frames(&[3.0, 4.0, 5.0, 6.0, 7.0]).as_slice());
    }

    #[test]
    fn full_ring_drops_newest_and_counts() {
        let ring = AudioRing::new(8); // 4 frames of room
        assert_eq!(ring.try_push(&frames(&[1.0, 2.0, 3.0, 4.0])), 4);
        // Ring full: the whole 2-frame call is dropped (drop-newest
        // policy) and counted — the mixer stalled, the live tail loses.
        assert_eq!(ring.try_push(&frames(&[5.0, 6.0])), 0);
        assert_eq!(ring.dropped(), 2, "dropped frames counted");
        let mut out = [0.0f32; 10];
        assert_eq!(ring.pop(&mut out), 8, "ring holds exactly its capacity");
        assert_eq!(out[..8].to_vec(), frames(&[1.0, 2.0, 3.0, 4.0]).as_slice());
    }

    #[test]
    fn buffered_len_is_bounded_by_capacity() {
        let ring = AudioRing::new(8);
        // Far more pushed than capacity: len must stay ≤ 8 (§6 invariant).
        let window = vec![0.5f32; 100];
        for _ in 0..10 {
            ring.try_push(&window);
        }
        assert!(ring.len() <= 8, "bounded growth, got {}", ring.len());
        assert!(ring.dropped() > 0);
    }

    #[test]
    fn disabled_ring_refuses_and_reports() {
        let ring = AudioRing::new(8);
        ring.disable();
        assert!(ring.is_disabled());
        assert_eq!(ring.try_push(&frames(&[1.0])), 0, "disabled pushes refused");
        assert!(ring.is_empty());
    }

    #[test]
    fn pop_on_empty_is_zero_not_stall() {
        let ring = AudioRing::new(8);
        let mut out = [0.0f32; 4];
        assert_eq!(ring.pop(&mut out), 0);
    }

    /// The SPSC soundness smoke test: two threads hammer the ring
    /// concurrently (producer pushes sequenced values, consumer pops
    /// and verifies order). Catches cursor/mask races a single-thread
    /// test cannot. Loosely timed — the consumer polling-drains.
    #[test]
    fn concurrent_producer_consumer_stays_ordered() {
        const FRAMES: usize = 20_000;
        let ring = std::sync::Arc::new(AudioRing::new(64));
        let producer_ring = ring.clone();
        let producer = std::thread::spawn(move || {
            for n in 0..FRAMES {
                let v = n as f32;
                while producer_ring.try_push(&[v, v]) == 0 {
                    if producer_ring.is_disabled() {
                        return;
                    }
                    std::hint::spin_loop();
                }
            }
        });
        let mut seen = 0usize;
        let mut buf = vec![0.0f32; 32];
        while seen < FRAMES {
            let got = ring.pop(&mut buf);
            for &[l, r] in buf[..got].as_chunks::<2>().0 {
                assert_eq!(l, r, "frame integrity");
                assert_eq!(l, seen as f32, "FIFO order across the mask (frame {seen})");
                seen += 1;
            }
            std::hint::spin_loop();
        }
        producer.join().expect("producer thread");
    }
}

/* ---------- mix glue (2.1 Phase E) ---------- */

/// One mix pass pulls this many SAMPLES per channel (interleaved stereo
/// @ 48 kHz): 960 = 10 ms — the mixer's hop size. Small enough that the
/// AAC chunk accumulator refills predictably; large enough that per-window
/// overhead is noise.
pub const MIX_WINDOW_SAMPLES: usize = 960;

/// One channel's loudness over one mix window — POST-gain (2.2 user
/// call): the meter shows exactly what lands in the take (mute → dead
/// bar, level slider shapes it). Clamped to ≤1.0: the bar's ceiling is
/// 0 dBFS even when the fold clips.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterReading {
    pub envelope: [[f32; 2]; 16],
    pub rms: f32,
    pub peak: f32,
}

impl MeterReading {
    pub const SILENT: Self = Self {
        envelope: [[0.0; 2]; 16],
        rms: 0.0,
        peak: 0.0,
    };
}

/// One mix pass's results: the folded samples, each source's post-gain
/// reading, and each source's RAW pop length (samples actually pulled),
/// in `sources` order. The pop length is the starvation signal: an empty
/// pop must HOLD a channel's last reading (2.2 flicker law) while a fed
/// one updates it — `measure_post_gain` reads SILENT for both an empty
/// pop and a genuinely silent one, so the worker needs the count to
/// tell them apart.
pub struct MixPass {
    pub samples: Vec<f32>,
    pub meters: Vec<MeterReading>,
    pub popped: Vec<usize>,
}

/// RMS + peak of one contribution AFTER applying its gain (pure helper —
/// the worker folds windows, the meter law lives here so both sides of
/// the fold/meter split stay in one file). `n == 0` (or zero gain)
/// reads SILENT.
fn measure_post_gain(gain: f32, samples: &[f32]) -> MeterReading {
    if samples.is_empty() || gain == 0.0 {
        return MeterReading::SILENT;
    }
    // f32 accumulator across a 960-sample window: error stacks in the
    // 1e-5 range — far under anything a 4px bar can render.
    let mut sum_squares = 0.0f32;
    let mut peak = 0.0f32;
    let mut envelope = [[0.0f32; 2]; 16];
    for (index, &sample) in samples.iter().enumerate() {
        let amplified = (sample * gain).clamp(-1.0, 1.0);
        let bin = &mut envelope[index * 16 / samples.len()];
        bin[0] = bin[0].min(amplified);
        bin[1] = bin[1].max(amplified);
        sum_squares += amplified * amplified;
        peak = peak.max(amplified.abs());
    }
    MeterReading {
        rms: (sum_squares / samples.len() as f32).sqrt().min(1.0),
        peak: peak.min(1.0),
        envelope,
    }
}

/// One channel in the pre-mix fold: the ring its producer feeds, the
/// IEC-tapered gain (`channel_gain` law) snapshotted from Settings at recording_start,
/// and which wire channel it is (2.2 meter payload keys).
#[derive(Clone)]
pub struct MixSource {
    pub ring: Arc<AudioRing>,
    pub gain: f32,
    pub channel: crate::capture::audio::AudioChannel,
}

/// 11.1: fold the flat source list into per-track buckets by the preset's
/// `audio_tracks` map. An EMPTY map is the default single stereo track
/// (plan 2.1 — every source to track 0), so the legacy behaviour is
/// preserved exactly. A source with no map entry falls back to track 0.
/// Pure: the worker encodes each returned bucket as its own AAC stream.
pub fn group_by_track(
    sources: &[MixSource],
    map: &[crate::settings::AudioChannelMap],
) -> Vec<Vec<MixSource>> {
    if map.is_empty() {
        return if sources.is_empty() {
            Vec::new()
        } else {
            vec![sources.to_vec()]
        };
    }
    let max = map.iter().map(|m| m.track_index).max().unwrap_or(0) as usize;
    let mut tracks: Vec<Vec<MixSource>> = (0..=max).map(|_| Vec::new()).collect();
    for source in sources {
        let idx = track_index_for(source.channel, map) as usize;
        tracks[idx].push(MixSource {
            ring: source.ring.clone(),
            gain: source.gain,
            channel: source.channel,
        });
    }
    tracks
}

fn track_index_for(
    channel: crate::capture::audio::AudioChannel,
    map: &[crate::settings::AudioChannelMap],
) -> u16 {
    let source_id = match channel {
        crate::capture::audio::AudioChannel::Mic => "mic",
        crate::capture::audio::AudioChannel::Desktop => "desktop",
    };
    map.iter()
        .find(|m| m.source_id == source_id)
        .map(|m| m.track_index)
        .unwrap_or(0)
}

use std::sync::Arc;

/// Pops up to `window_samples` from every source ring and folds them
/// through the capture-side mix law (`capture::audio::mix_chunks`): the
/// window length is the LONGEST pop, shorter channels are padded with
/// silence, everything is clipped at 0 dBFS. Empty on all-empty cycles —
/// the caller must NOT encode a chunk from nothing.
///
/// Zero-gain sources are still POPPED (drained) even though they
/// contribute nothing — skipping the pop would let a muted ring fill
/// and record mutes as §6 data loss in the dropped counter.
pub fn mix_rings(sources: &[MixSource], window_samples: usize) -> MixPass {
    mix_rings_ducked(sources, window_samples, None)
}

/// As [`mix_rings`], with an optional sidechain ducker (11.3): when a mic
/// source is present, its post-gain RMS drives the duck gain applied to the
/// desktop contribution before the fold. `None` = the legacy mix exactly.
pub fn mix_rings_ducked(
    sources: &[MixSource],
    window_samples: usize,
    ducker: Option<&mut crate::pipeline::ducking::Ducker>,
) -> MixPass {
    let mut popped: Vec<Vec<f32>> = Vec::with_capacity(sources.len());
    let mut pop_lens: Vec<usize> = Vec::with_capacity(sources.len());
    let mut max_len = 0usize;
    for source in sources {
        let mut buf = vec![0.0f32; window_samples];
        let got = source.ring.pop(&mut buf);
        buf.truncate(got);
        max_len = max_len.max(got);
        popped.push(buf);
        pop_lens.push(got);
    }
    let meters = popped
        .iter()
        .zip(sources.iter())
        .map(|(samples, source)| measure_post_gain(source.gain, samples))
        .collect();
    if max_len == 0 {
        return MixPass {
            samples: Vec::new(),
            meters,
            popped: pop_lens,
        };
    }
    // 11.3: duck the desktop under the mic (same-track only; a track with a
    // single source has nothing to duck). Meters stay pre-duck (the input).
    if let Some(ducker) = ducker {
        let mic_rms = sources
            .iter()
            .zip(popped.iter())
            .find(|(s, _)| matches!(s.channel, crate::capture::audio::AudioChannel::Mic))
            .map(|(_, p)| root_mean_square(p));
        if let Some(mic_rms) = mic_rms {
            for (source, samples) in sources.iter().zip(popped.iter_mut()) {
                if matches!(source.channel, crate::capture::audio::AudioChannel::Desktop) {
                    ducker.process(mic_rms, samples);
                }
            }
        }
    }
    let contribs: Vec<crate::capture::audio::Contribution<'_>> = popped
        .iter()
        .zip(sources.iter())
        .map(|(samples, source)| (source.gain, samples.as_slice()))
        .collect();
    MixPass {
        samples: crate::capture::audio::mix_chunks(&contribs, max_len),
        meters,
        popped: pop_lens,
    }
}

fn root_mean_square(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

#[cfg(test)]
mod mix_tests {
    use super::*;
    use crate::capture::audio::AudioChannel;

    fn frames(values: &[f32]) -> Vec<f32> {
        values.iter().flat_map(|v| [*v, *v]).collect()
    }

    fn source(ring: Arc<AudioRing>, gain: f32, channel: AudioChannel) -> MixSource {
        MixSource {
            ring,
            gain,
            channel,
        }
    }

    fn map(source_id: &str, track_index: u16) -> crate::settings::AudioChannelMap {
        crate::settings::AudioChannelMap {
            source_id: source_id.into(),
            track_index,
        }
    }

    #[test]
    fn ducker_attenuates_desktop_while_mic_is_loud() {
        let mic_ring = Arc::new(AudioRing::new(1 << 16));
        let desk_ring = Arc::new(AudioRing::new(1 << 16));
        desk_ring.try_push(&frames(&vec![0.4; 8192]));
        mic_ring.try_push(&frames(&vec![0.5; 8192]));
        let sources = vec![
            source(mic_ring.clone(), 1.0, AudioChannel::Mic),
            source(desk_ring.clone(), 1.0, AudioChannel::Desktop),
        ];
        let mut ducker = crate::pipeline::ducking::Ducker::new();
        let mut last_rms = 0.0f32;
        for _ in 0..16 {
            let pass = mix_rings_ducked(&sources, 1024, Some(&mut ducker));
            desk_ring.try_push(&frames(&vec![0.4; 1024]));
            mic_ring.try_push(&frames(&vec![0.5; 1024]));
            last_rms = root_mean_square(&pass.samples);
        }
        // Settled ducked mix ≈ mic 0.5 + desktop 0.4×0.25 ≈ 0.6; the
        // unducked sum would be ≈0.9.
        assert!(
            last_rms < 0.75,
            "ducked mix RMS {last_rms} should be well under the 0.9 unducked sum"
        );
    }

    // `devices_collide` is encode-gated (it feeds the encode-only mixer);
    // count-only builds omit both the function and this test.
    #[cfg(feature = "encode")]
    #[test]
    fn same_node_is_a_collision() {
        assert!(devices_collide(&Some("n1".into()), &Some("n1".into())));
        assert!(!devices_collide(&Some("n1".into()), &Some("n2".into())));
        assert!(
            !devices_collide(&None, &None),
            "defaults are not a collision"
        );
    }

    #[test]
    fn empty_map_is_the_default_single_track() {
        let a = Arc::new(AudioRing::new(64));
        let b = Arc::new(AudioRing::new(64));
        let sources = [
            source(a, 1.0, AudioChannel::Mic),
            source(b, 1.0, AudioChannel::Desktop),
        ];
        let tracks = group_by_track(&sources, &[]);
        assert_eq!(tracks.len(), 1, "empty map folds everything to track 0");
        assert_eq!(tracks[0].len(), 2);
    }

    #[test]
    fn map_splits_sources_into_separate_tracks() {
        let a = Arc::new(AudioRing::new(64));
        let b = Arc::new(AudioRing::new(64));
        let sources = [
            source(a, 1.0, AudioChannel::Mic),
            source(b, 1.0, AudioChannel::Desktop),
        ];
        let tracks = group_by_track(&sources, &[map("mic", 0), map("desktop", 1)]);
        assert_eq!(tracks.len(), 2, "two track indices -> two buckets");
        assert_eq!(tracks[0].len(), 1);
        assert_eq!(tracks[1].len(), 1);
        assert_eq!(tracks[0][0].channel, AudioChannel::Mic);
        assert_eq!(tracks[1][0].channel, AudioChannel::Desktop);
    }

    #[test]
    fn two_sources_on_one_index_fold_together() {
        let a = Arc::new(AudioRing::new(64));
        let b = Arc::new(AudioRing::new(64));
        let sources = [
            source(a, 1.0, AudioChannel::Mic),
            source(b, 1.0, AudioChannel::Desktop),
        ];
        let tracks = group_by_track(&sources, &[map("mic", 0), map("desktop", 0)]);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].len(), 2, "same track index folds together");
    }

    #[test]
    fn mixes_two_rings_with_gains() {
        // 10 ms window = 20 samples here (small override for the test);
        // ring A: one mono duplicating frame @ gain 1.0, ring B @ 0.5.
        let window = 4; // 2 stereo frames
        let ring_a = Arc::new(AudioRing::new(64));
        let ring_b = Arc::new(AudioRing::new(64));
        ring_a.try_push(&frames(&[0.5, 0.5]));
        ring_b.try_push(&frames(&[0.4, 0.4]));
        let mix = mix_rings(
            &[
                source(ring_a.clone(), 1.0, AudioChannel::Mic),
                source(ring_b.clone(), 0.5, AudioChannel::Desktop),
            ],
            window,
        );
        assert_eq!(mix.samples, vec![0.7, 0.7, 0.7, 0.7]);
        // Both rings fully drained by the mix pass.
        assert!(ring_a.is_empty() && ring_b.is_empty());
    }

    #[test]
    fn uneven_pops_pad_shorter_rings_with_silence() {
        let window = 4;
        let ring_a = Arc::new(AudioRing::new(64));
        let ring_b = Arc::new(AudioRing::new(64));
        ring_a.try_push(&frames(&[0.5, 0.5, 0.5, 0.5]));
        ring_b.try_push(&[1.0, 1.0]); // exactly ONE interleaved stereo frame
        let mix = mix_rings(
            &[
                source(ring_a.clone(), 1.0, AudioChannel::Mic),
                source(ring_b.clone(), 1.0, AudioChannel::Desktop),
            ],
            window,
        );
        // B contributes its frame then silence for the second — the pad
        // law, not truncation (a channel that underruns this cycle
        // contributes zeros for the window it missed). Frame 1 sums to
        // 1.5 and clips at 0 dBFS.
        assert_eq!(mix.samples, vec![1.0, 1.0, 0.5, 0.5]);
        // Raw pop lengths per source: the worker's starvation signal
        // (2.2 flicker law — B delivered, then starved).
        assert_eq!(mix.popped, vec![4, 2]);
    }

    #[test]
    fn all_empty_rings_yield_no_window() {
        let ring_a = Arc::new(AudioRing::new(64));
        let mix = mix_rings(
            &[source(ring_a, 1.0, AudioChannel::Mic)],
            MIX_WINDOW_SAMPLES,
        );
        assert!(
            mix.samples.is_empty(),
            "an empty mix cycle produces NO chunk"
        );
    }

    #[test]
    fn zero_gain_channel_is_still_drained_but_silent() {
        let ring_a = Arc::new(AudioRing::new(64));
        let ring_muted = Arc::new(AudioRing::new(64));
        ring_a.try_push(&frames(&[0.5, 0.5]));
        ring_muted.try_push(&frames(&[0.9, 0.9]));
        let mix = mix_rings(
            &[
                source(ring_a, 1.0, AudioChannel::Mic),
                source(ring_muted.clone(), 0.0, AudioChannel::Desktop),
            ],
            4,
        );
        assert_eq!(mix.samples, vec![0.5, 0.5, 0.5, 0.5]);
        // Drained despite being muted — otherwise the ring would fill
        // and the dropped counter would record MUTES as data loss (§6).
        assert!(ring_muted.is_empty());
    }

    /* ---------- 2.2 meters (post-gain law) ---------- */

    #[test]
    fn meters_are_post_gain_rms_and_peak() {
        // DC 0.5 @ gain 1.0: rms == peak == 0.5 exactly. At gain 0.5 the
        // SAME capture reads 0.25 — the meter shows what is recorded
        // (mute → dead bar), not the device's raw loudness.
        let ring = Arc::new(AudioRing::new(64));
        ring.try_push(&frames(&[0.5; 4]));
        let mix = mix_rings(&[source(ring, 1.0, AudioChannel::Mic)], 8);
        assert_eq!(
            mix.meters,
            vec![MeterReading {
                rms: 0.5,
                peak: 0.5,
                envelope: measure_post_gain(1.0, &[0.5; 8]).envelope,
            }]
        );

        let ring = Arc::new(AudioRing::new(64));
        ring.try_push(&frames(&[0.5; 4]));
        let mix = mix_rings(&[source(ring, 0.5, AudioChannel::Mic)], 8);
        assert_eq!(
            mix.meters,
            vec![MeterReading {
                rms: 0.25,
                peak: 0.25,
                envelope: measure_post_gain(1.0, &[0.25; 8]).envelope,
            }]
        );
    }

    #[test]
    fn muted_channel_meters_are_silent_but_still_popped() {
        // §6 zero-gain law keeps draining the ring; the meter law keeps
        // its bar dead. Both behaviors in one pass.
        let ring = Arc::new(AudioRing::new(64));
        ring.try_push(&frames(&[0.9; 4]));
        let mix = mix_rings(&[source(ring.clone(), 0.0, AudioChannel::Mic)], 8);
        assert_eq!(mix.meters, vec![MeterReading::SILENT]);
        assert!(ring.is_empty(), "still drained");
    }
    #[test]
    fn mixed_window_meters_peak_between_channels() {
        // A quiet mic + a loud desktop over one window: each meter reads
        // ONLY its own channel (the strip renders two independent bars).
        let ring_mic = Arc::new(AudioRing::new(64));
        let ring_desk = Arc::new(AudioRing::new(64));
        ring_mic.try_push(&frames(&[0.1; 4]));
        ring_desk.try_push(&frames(&[0.8; 4]));
        let mix = mix_rings(
            &[
                source(ring_mic, 1.0, AudioChannel::Mic),
                source(ring_desk, 1.0, AudioChannel::Desktop),
            ],
            8,
        );
        assert_eq!(
            mix.meters,
            vec![
                MeterReading {
                    rms: 0.1,
                    peak: 0.1,
                    envelope: measure_post_gain(1.0, &[0.1; 8]).envelope,
                },
                MeterReading {
                    rms: 0.8,
                    peak: 0.8,
                    envelope: measure_post_gain(1.0, &[0.8; 8]).envelope,
                },
            ]
        );
        // The fold still clips at 0 dBFS.
        assert!(mix.samples.iter().all(|s| *s <= 1.0));
    }

    #[test]
    fn peak_never_reads_above_zero_dbfs() {
        // A clipped fold (sum 1.5) must not peg the per-channel meter
        // past 1.0 — the bar's ceiling is 0 dBFS.
        let ring = Arc::new(AudioRing::new(64));
        ring.try_push(&frames(&[1.5; 4]));
        let mix = mix_rings(&[source(ring, 1.0, AudioChannel::Mic)], 8);
        assert!(mix.meters[0].peak <= 1.0);
        assert!(mix.meters[0].rms <= 1.0);
    }
}
