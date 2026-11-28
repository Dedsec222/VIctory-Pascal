//! Optional low-end policy (`VICTORY_LOW_SPEC=1`): bound speculative work and
//! worker counts on 4-core CPUs / 4 GB VRAM GPUs without starving required draws.
#![allow(dead_code)]

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_LOW_SPEC").as_deref() == Ok("1"))
}

static SAMPLE: AtomicU64 = AtomicU64::new(0);
pub(crate) fn frame_sample(ms: f64, draws: f64) {
    if enabled() {
        SAMPLE.store(
            ((draws.max(0.0) as u64).min(u32::MAX as u64) << 32)
                | (ms.max(0.0) as u64).min(u32::MAX as u64),
            Ordering::Relaxed,
        );
    }
}

fn limits(ms: u64, draws: u64, pressure: bool) -> (u64, u64, usize) {
    if pressure {
        (16, 4, 512)
    } else if draws < 100 {
        (64, 25, 2048)
    } else if ms > 65 {
        (16, 4, 512)
    } else if ms > 40 {
        (24, 6, 768)
    } else {
        (32, 8, 1024)
    }
}

pub(crate) fn texture_limits() -> (u64, u64, usize) {
    let s = SAMPLE.load(Ordering::Relaxed);
    let (mib, ms, slots) = limits(
        s & u32::MAX as u64,
        s >> 32,
        crate::residency::pressured(),
    );
    (mib << 20, ms, slots)
}

pub(crate) fn target_reserve(budget: u64) -> u64 {
    (budget / 3).clamp(512 << 20, 3072 << 20)
}

pub(crate) fn spare_texture_blocks(budget: u64) -> usize {
    ((budget >> 30) as usize).clamp(2, 8)
}

pub(crate) fn worker_default(normal: usize, divisor: usize, max: usize) -> usize {
    if !enabled() {
        return normal;
    }
    std::thread::available_parallelism()
        .map_or(2, |n| (n.get() / divisor).clamp(1, max))
}
