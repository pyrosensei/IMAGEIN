//! In-process phase timings for a single worker. Never writes files or logs.
//! Encoder trials on small estimation tiles count only towards sample_ms.
use std::{cell::Cell, time::Instant};

#[derive(Debug, Clone, Copy, Default)]
pub struct Metrics {
    pub open_ms: f64,
    pub decode_ms: f64,
    pub sample_ms: f64,
    pub samples: u32,
    pub resize_ms: f64,
    pub trials: u32,
    pub encode_ms: f64,
    pub compare_ms: f64,
    pub proof_ms: f64,
    pub preview_ms: f64,
    pub verify_ms: f64,
    pub release_ms: f64,
}

thread_local! {
    static STATS: Cell<Metrics> = Cell::new(Metrics::default());
    static IN_SAMPLE: Cell<bool> = const { Cell::new(false) };
}

pub fn reset() {
    STATS.set(Metrics::default())
}
pub fn current() -> Metrics {
    STATS.get()
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Phase {
    Open,
    Decode,
    Sample,
    Resize,
    Encode,
    Compare,
    Proof,
    Preview,
    Verify,
    Release,
}

pub(crate) struct Span(Instant, Phase, bool);
pub(crate) fn span(phase: Phase) -> Span {
    let sample = IN_SAMPLE.get();
    if phase == Phase::Sample {
        IN_SAMPLE.set(true)
    }
    Span(Instant::now(), phase, sample)
}
impl Drop for Span {
    fn drop(&mut self) {
        let mut m = STATS.get();
        let ms = self.0.elapsed().as_secs_f64() * 1000.0;
        match self.1 {
            Phase::Open => m.open_ms += ms,
            Phase::Decode => m.decode_ms += ms,
            Phase::Sample => {
                IN_SAMPLE.set(self.2);
                if !self.2 {
                    m.sample_ms += ms
                }
            }
            Phase::Resize => m.resize_ms += ms,
            Phase::Encode if self.2 => m.samples += 1,
            Phase::Encode => {
                m.trials += 1;
                m.encode_ms += ms
            }
            Phase::Compare => m.compare_ms += ms,
            Phase::Proof => m.proof_ms += ms,
            Phase::Preview => m.preview_ms += ms,
            Phase::Verify => m.verify_ms += ms,
            Phase::Release => m.release_ms += ms,
        }
        STATS.set(m)
    }
}
pub(crate) fn release<T>(object: T) {
    let _span = span(Phase::Release);
    drop(object)
}
