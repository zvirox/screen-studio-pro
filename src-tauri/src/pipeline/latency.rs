//! Phase 12.2 — sub-millisecond pipeline latency tracing. Four timestamps
//! ride each encoded packet so the worker can report where time went:
//! CTS (capture/composition), FER (frame encode request), FERC (encode
//! complete), PIR (packet interleaved into the container). All µs on the
//! same monotonic clock; the stage deltas are the diagnostic.

/// The four latency timestamps for one packet (µs, monotonic).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LatencyTrace {
    pub cts_us: u64,
    pub fer_us: u64,
    pub ferc_us: u64,
    pub pir_us: u64,
}

impl LatencyTrace {
    /// Encode stage: FERC − FER (time in the encoder).
    pub fn encode_us(&self) -> u64 {
        self.ferc_us.saturating_sub(self.fer_us)
    }
    /// Mux stage: PIR − FERC (time waiting to be interleaved).
    pub fn mux_us(&self) -> u64 {
        self.pir_us.saturating_sub(self.ferc_us)
    }
    /// End-to-end: PIR − CTS (capture to container).
    pub fn total_us(&self) -> u64 {
        self.pir_us.saturating_sub(self.cts_us)
    }

    /// 12.2 progression law: stage stamps for one packet must not run
    /// backwards (CTS ≤ FER ≤ FERC ≤ PIR on the shared monotonic clock).
    pub fn is_monotonic(&self) -> bool {
        self.cts_us <= self.fer_us && self.fer_us <= self.ferc_us && self.ferc_us <= self.pir_us
    }
}

/// Rolling per-stage averages for the stats emit (µs). Pure accumulator.
#[derive(Debug, Default)]
pub struct LatencyMeter {
    encode_sum: u64,
    mux_sum: u64,
    total_sum: u64,
    n: u64,
    violations: u64,
}

impl LatencyMeter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, trace: &LatencyTrace) {
        // Saturating throughout: this runs on the recording worker, where
        // an arithmetic panic would kill the take (live finding
        // 2026-12-10: mixed-domain total_us overflowed the sums at ~3 min).
        if !trace.is_monotonic() {
            self.violations = self.violations.saturating_add(1);
        }
        self.encode_sum = self.encode_sum.saturating_add(trace.encode_us());
        self.mux_sum = self.mux_sum.saturating_add(trace.mux_us());
        self.total_sum = self.total_sum.saturating_add(trace.total_us());
        self.n = self.n.saturating_add(1);
    }

    /// 12.2: packets whose stage stamps ran backwards (see
    /// [`LatencyTrace::is_monotonic`]). Diagnostic counter only — a
    /// violation saturates its stage deltas to zero via the saturating
    /// subs, so averages stay finite.
    pub fn violations(&self) -> u64 {
        self.violations
    }

    /// Mean (encode, mux, total) latency in µs over the recorded packets.
    pub fn averages_us(&self) -> (u64, u64, u64) {
        if self.n == 0 {
            return (0, 0, 0);
        }
        (
            self.encode_sum / self.n,
            self.mux_sum / self.n,
            self.total_sum / self.n,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_deltas_are_ordered() {
        let t = LatencyTrace {
            cts_us: 1_000,
            fer_us: 1_100,
            ferc_us: 1_150,
            pir_us: 1_200,
        };
        assert_eq!(t.encode_us(), 50);
        assert_eq!(t.mux_us(), 50);
        assert_eq!(t.total_us(), 200);
    }

    #[test]
    fn meter_averages_over_packets() {
        let mut m = LatencyMeter::new();
        m.record(&LatencyTrace {
            cts_us: 0,
            fer_us: 10,
            ferc_us: 20,
            pir_us: 30,
        });
        m.record(&LatencyTrace {
            cts_us: 0,
            fer_us: 10,
            ferc_us: 30,
            pir_us: 50,
        });
        assert_eq!(m.averages_us(), (15, 15, 40));
    }

    #[test]
    fn monotonic_progression_over_packet_sequence() {
        // A realistic ordered sequence: no violations, stamps non-decreasing
        // within each packet and PIR advancing across packets.
        let seq = [
            LatencyTrace {
                cts_us: 0,
                fer_us: 5,
                ferc_us: 9,
                pir_us: 12,
            },
            LatencyTrace {
                cts_us: 16_666,
                fer_us: 16_670,
                ferc_us: 16_680,
                pir_us: 16_700,
            },
            LatencyTrace {
                cts_us: 33_332,
                fer_us: 33_332,
                ferc_us: 33_332,
                pir_us: 33_332,
            },
        ];
        let mut m = LatencyMeter::new();
        for t in &seq {
            assert!(t.is_monotonic());
            m.record(t);
        }
        assert_eq!(m.violations(), 0);
        assert!(m.averages_us().2 > 0);
    }

    #[test]
    fn monotonic_violations_are_counted() {
        let backwards = LatencyTrace {
            cts_us: 100,
            fer_us: 50,
            ferc_us: 60,
            pir_us: 70,
        };
        let late_encode = LatencyTrace {
            cts_us: 0,
            fer_us: 10,
            ferc_us: 5,
            pir_us: 9,
        };
        assert!(!backwards.is_monotonic());
        assert!(!late_encode.is_monotonic());
        let mut m = LatencyMeter::new();
        m.record(&backwards);
        m.record(&late_encode);
        m.record(&LatencyTrace {
            cts_us: 0,
            fer_us: 1,
            ferc_us: 2,
            pir_us: 3,
        });
        assert_eq!(m.violations(), 2);
    }

    #[test]
    fn huge_traces_saturate_without_overflow() {
        // Regression (live 2026-12-10): repeated near-u64::MAX stage deltas
        // overflowed plain sums and panicked the recording worker.
        let huge = LatencyTrace {
            cts_us: 0,
            fer_us: 0,
            ferc_us: u64::MAX / 2,
            pir_us: u64::MAX / 2,
        };
        let mut m = LatencyMeter::new();
        for _ in 0..4 {
            m.record(&huge);
        }
        assert_eq!(m.violations(), 0);
        assert_eq!(m.averages_us().0, u64::MAX / 4);
    }

    #[test]
    fn saturating_underflow_is_zero() {
        let t = LatencyTrace {
            cts_us: 100,
            fer_us: 50,
            ferc_us: 50,
            pir_us: 50,
        };
        assert_eq!(t.encode_us(), 0);
        assert_eq!(t.total_us(), 0);
    }
}
