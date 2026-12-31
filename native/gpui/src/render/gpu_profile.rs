//! VOWS_GPU_PROFILE=1 logs per-pass [start,end] in ms from the first GPU
//! timestamp. On Metal these intervals can overlap, so do not sum them.
use super::{Use, gpu};
use std::{
    fmt::Write,
    sync::{Arc, Mutex},
};

const QUERIES: u32 = 192;
const BYTES: u64 = QUERIES as u64 * size_of::<u64>() as u64;

pub(super) fn features(adapter: &gpu::Adapter) -> gpu::Features {
    if std::env::var("VOWS_GPU_PROFILE").as_deref() != Ok("1") {
        return gpu::Features::empty();
    }
    if adapter.features().contains(gpu::Features::TIMESTAMP_QUERY) {
        gpu::Features::TIMESTAMP_QUERY
    } else {
        eprintln!("VOWS_GPU_PROFILE disabled: adapter lacks TIMESTAMP_QUERY");
        gpu::Features::empty()
    }
}

// A Metal blit can resolve a stale end-of-fragment stamp in the same
// submission. Keep each set until its work-done callback, then resolve it
// on a later submission. A mapped buffer returns to free only after unmap.
struct Sample {
    queries: gpu::QuerySet,
    output: gpu::Buffer,
    names: Vec<&'static str>,
    frame: u64,
}
struct Pool {
    free: Vec<Sample>,
    ready: Vec<Sample>,
}
pub(super) struct Profiler {
    pool: Arc<Mutex<Pool>>,
    resolve: gpu::Buffer,
    device: gpu::Device,
    queue: gpu::Queue,
    ms_per_tick: f64,
    frame: u64,
}

impl Profiler {
    pub(super) fn new(d: &gpu::Device, q: &gpu::Queue) -> Option<Self> {
        if !d.features().contains(gpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let ns = q.get_timestamp_period();
        if !ns.is_finite() || ns <= 0. {
            eprintln!("VOWS_GPU_PROFILE disabled: invalid timestamp period {ns}");
            return None;
        }
        eprintln!("VOWS_GPU_PROFILE: {ns} ns/tick, start..end in ms, passes can overlap");
        let buffer = |usage| {
            d.create_buffer(&gpu::BufferDescriptor {
                label: Some("GPU timestamps"),
                size: BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        let free = (0..6)
            .map(|_| Sample {
                queries: d.create_query_set(&gpu::QuerySetDescriptor {
                    label: Some("GPU pass times"),
                    ty: gpu::QueryType::Timestamp,
                    count: QUERIES,
                }),
                output: buffer(Use::COPY_DST | Use::MAP_READ),
                names: Vec::with_capacity(QUERIES as usize / 2),
                frame: 0,
            })
            .collect();
        Some(Self {
            pool: Arc::new(Mutex::new(Pool {
                free,
                ready: Vec::new(),
            })),
            resolve: buffer(Use::QUERY_RESOLVE | Use::COPY_SRC),
            device: d.clone(),
            queue: q.clone(),
            ms_per_tick: f64::from(ns) / 1_000_000.,
            frame: 0,
        })
    }

    fn resolve_ready(&self, cmd: &mut gpu::CommandEncoder) {
        let ready = std::mem::take(&mut self.pool.lock().unwrap().ready);
        for sample in ready {
            if sample.names.is_empty() {
                self.pool.lock().unwrap().free.push(sample);
                continue;
            }
            let frame = sample.frame;
            let n = sample.names.len() as u32 * 2;
            let bytes = u64::from(n) * size_of::<u64>() as u64;
            cmd.resolve_query_set(&sample.queries, 0..n, &self.resolve, 0);
            cmd.copy_buffer_to_buffer(&self.resolve, 0, &sample.output, 0, bytes);
            let pool = self.pool.clone();
            let factor = self.ms_per_tick;
            cmd.map_buffer_on_submit(
                &sample.output.clone(),
                gpu::MapMode::Read,
                0..bytes,
                move |result| {
                    match result {
                        Ok(()) => {
                            match sample.output.get_mapped_range(0..bytes) {
                                Ok(data) => report(
                                    frame,
                                    &sample.names,
                                    bytemuck::cast_slice(&data),
                                    factor,
                                ),
                                Err(e) => eprintln!("gpu_error frame={frame} read: {e}"),
                            }
                            sample.output.unmap();
                        }
                        Err(e) => eprintln!("gpu_error frame={frame} map: {e}"),
                    }
                    pool.lock().unwrap().free.push(sample);
                },
            );
        }
    }

    // Wait only at teardown. Include the last frame and one-shot captures.
    fn flush(&self) -> Result<(), gpu::PollError> {
        self.device.poll(gpu::PollType::wait_indefinitely())?;
        if !self.pool.lock().unwrap().ready.is_empty() {
            let mut cmd = self.device.create_command_encoder(&Default::default());
            self.resolve_ready(&mut cmd);
            self.queue.submit([cmd.finish()]);
            self.device.poll(gpu::PollType::wait_indefinitely())?;
        }
        Ok(())
    }
}
impl Drop for Profiler {
    fn drop(&mut self) {
        if let Err(e) = self.flush() {
            eprintln!("gpu_error flush: {e}");
        }
    }
}

pub(super) struct Passes(Option<(Sample, Arc<Mutex<Pool>>)>);
impl Passes {
    pub(super) fn new(profiler: Option<&mut Profiler>, cmd: &mut gpu::CommandEncoder) -> Self {
        Self(profiler.and_then(|p| {
            p.resolve_ready(cmd);
            let frame = p.frame;
            p.frame += 1;
            let Some(mut sample) = p.pool.lock().unwrap().free.pop() else {
                eprintln!("gpu_drop frame={frame} readbacks busy");
                return None;
            };
            sample.names.clear();
            sample.frame = frame;
            Some((sample, p.pool.clone()))
        }))
    }
    fn pair(&mut self, name: &'static str) -> Option<(&gpu::QuerySet, u32)> {
        let (sample, _) = self.0.as_mut()?;
        let index = sample.names.len() as u32 * 2;
        if index >= QUERIES {
            eprintln!(
                "gpu_error frame={} query limit reached for {name}",
                sample.frame
            );
            return None;
        }
        sample.names.push(name);
        Some((&sample.queries, index))
    }

    pub(super) fn render(
        &mut self,
        name: &'static str,
    ) -> Option<gpu::RenderPassTimestampWrites<'_>> {
        let (query_set, index) = self.pair(name)?;
        Some(gpu::RenderPassTimestampWrites {
            query_set,
            beginning_of_pass_write_index: Some(index),
            end_of_pass_write_index: Some(index + 1),
        })
    }

    pub(super) fn compute(
        &mut self,
        name: &'static str,
    ) -> Option<gpu::ComputePassTimestampWrites<'_>> {
        let (query_set, index) = self.pair(name)?;
        Some(gpu::ComputePassTimestampWrites {
            query_set,
            beginning_of_pass_write_index: Some(index),
            end_of_pass_write_index: Some(index + 1),
        })
    }

    pub(super) fn finish(self, cmd: &mut gpu::CommandEncoder) {
        if let Some((sample, pool)) = self.0 {
            cmd.on_submitted_work_done(move || pool.lock().unwrap().ready.push(sample));
        }
    }
}

fn report(frame: u64, names: &[&str], ticks: &[u64], ms: f64) {
    let Some(first) = ticks.iter().copied().min() else {
        return;
    };
    let mut line = format!("gpu_ms frame={frame}");
    for (name, t) in names.iter().zip(ticks.as_chunks::<2>().0) {
        if t[0] == 0 || t[1] == u64::MAX || t[1] <= t[0] {
            eprintln!("gpu_error frame={frame} {name} invalid timestamps {t:?}");
            return;
        }
        let a = (t[0] - first) as f64 * ms;
        let b = (t[1] - first) as f64 * ms;
        let _ = write!(line, " {name}={a:.6}..{b:.6}");
    }
    eprintln!("{line}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_report_does_not_panic_and_budget_fits_ultra_with_fluid_and_portals() {
        report(0, &[], &[], 1.0);
        // Ultra with rays, 4 smooth passes, fluid + 6 probe faces, mirror, floor mips and portals
        // emits up to ~70 passes (140 timestamps).
        const { assert!(QUERIES >= 160) };
    }
}
