use std::hint::black_box;
use std::time::Instant;

use ironside_reactivity::{Subscription, signal};

const SUB_COUNT: usize = 2_000;

fn measure_median_us(warmup: usize, batches: usize, mut f: impl FnMut()) -> f64 {
    for _ in 0..warmup {
        f();
    }
    let mut samples = Vec::with_capacity(batches);
    for _ in 0..batches {
        let start = Instant::now();
        f();
        samples.push(start.elapsed().as_secs_f64() * 1_000_000.0);
    }
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

fn main() {
    let us = measure_median_us(3, 30, || {
        let sig = signal(0u64);
        let mut subs: Vec<Subscription> = Vec::with_capacity(SUB_COUNT);
        for _ in 0..SUB_COUNT {
            subs.push(sig.subscribe(|| {}));
        }
        // Unsubscribe from front to back (worst-case shift for Vec::remove)
        for sub in subs {
            sub.unsubscribe();
        }
        black_box(sig);
    });
    println!("subscribe_and_fifo_unsubscribe_2000      | median={us:>10.3} us");
}
