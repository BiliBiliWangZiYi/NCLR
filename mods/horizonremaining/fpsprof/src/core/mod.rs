//! The game-independent part of the FPS profiler: frame statistics and the report.

/// One frame as the game side saw it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// When it ended, in seconds since the recording started.
    pub end_s: f32,
    /// Its length in milliseconds.
    pub ms: f32,
    /// Chunks from the server that arrived in it.
    pub chunks: u32,
}

/// Frame times summed up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub frames: usize,
    pub seconds: f64,
    pub avg_fps: f64,
    pub p50_ms: f32,
    pub p95_ms: f32,
    pub p99_ms: f32,
    pub max_ms: f32,
    /// The FPS of the slowest 1% and 0.1% of frames (their mean length).
    pub low1_fps: f64,
    pub low01_fps: f64,
    /// Frames longer than 33, 50, 100 and 250 ms.
    pub over: [usize; 4],
}

pub const OVER_MS: [f32; 4] = [33.3, 50.0, 100.0, 250.0];

pub fn stats(ms: &[f32]) -> Stats {
    if ms.is_empty() {
        return Stats::default();
    }
    let mut sorted = ms.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    let at = |q: f64| sorted[((n as f64 * q).ceil() as usize).clamp(1, n) - 1];
    let total: f64 = ms.iter().map(|m| f64::from(*m)).sum();
    let low = |share: f64| {
        let k = ((n as f64 * share).ceil() as usize).max(1);
        let mean: f64 = sorted[n - k..].iter().map(|m| f64::from(*m)).sum::<f64>() / k as f64;
        1000.0 / mean.max(0.001)
    };
    let mut over = [0; 4];
    for m in ms {
        for (i, limit) in OVER_MS.iter().enumerate() {
            if m > limit {
                over[i] += 1;
            }
        }
    }
    Stats {
        frames: n,
        seconds: total / 1000.0,
        avg_fps: n as f64 * 1000.0 / total.max(0.001),
        p50_ms: at(0.5),
        p95_ms: at(0.95),
        p99_ms: at(0.99),
        max_ms: sorted[n - 1],
        low1_fps: low(0.01),
        low01_fps: low(0.001),
        over,
    }
}

/// The slow-frame threshold: twice the median, and at least 33 ms (30 FPS).
pub fn slow_threshold(st: &Stats) -> f32 {
    (st.p50_ms * 2.0).max(33.3)
}

/// The frames put together: the statistics, the slow frames and the chunks beside them.
#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub stats: Stats,
    /// Where the slow-frame threshold was put (ms).
    pub slow_ms: f32,
    pub slow_frames: usize,
    /// Slow frames in which a chunk arrived.
    pub slow_with_chunks: usize,
    /// The share of all frames in which a chunk arrived, in percent: what the slow ones compare to.
    pub with_chunks_pct: f64,
    pub chunks: u32,
    /// The slowest frames, slowest first.
    pub worst: Vec<Frame>,
}

pub fn analyze(frames: &[Frame]) -> Analysis {
    let ms: Vec<f32> = frames.iter().map(|f| f.ms).collect();
    let stats = stats(&ms);
    let slow_ms = slow_threshold(&stats);
    let mut worst: Vec<Frame> = frames.iter().copied().filter(|f| f.ms > slow_ms).collect();
    worst.sort_by(|a, b| b.ms.total_cmp(&a.ms));
    let slow_frames = worst.len();
    let slow_with_chunks = worst.iter().filter(|f| f.chunks > 0).count();
    worst.truncate(20);
    let with = frames.iter().filter(|f| f.chunks > 0).count();
    Analysis {
        stats,
        slow_ms,
        slow_frames,
        slow_with_chunks,
        with_chunks_pct: with as f64 * 100.0 / frames.len().max(1) as f64,
        chunks: frames.iter().map(|f| f.chunks).sum(),
        worst,
    }
}

/// How to see what a slow frame did: the engine's own profiler (no mod may start it).
pub const STEPS: &str = "На що саме йде кадр, покаже /profiler start client, а потім /profiler stop";

/// A few lines for the chat.
pub fn chat_lines(a: &Analysis) -> Vec<String> {
    let s = &a.stats;
    vec![
        format!(
            "{} кадрів за {:.0} с: {:.0} FPS, 1% low {:.0}, 0.1% low {:.0}, найдовший {:.0} мс",
            s.frames, s.seconds, s.avg_fps, s.low1_fps, s.low01_fps, s.max_ms
        ),
        format!(
            "Повільних кадрів (> {:.0} мс): {}; > 50 мс: {}, > 100 мс: {}, > 250 мс: {}",
            a.slow_ms, a.slow_frames, s.over[1], s.over[2], s.over[3]
        ),
        format!(
            "Нові чанки прийшли в {} із {} повільних кадрів (серед усіх кадрів: {:.0}%)",
            a.slow_with_chunks, a.slow_frames, a.with_chunks_pct
        ),
        STEPS.to_owned(),
    ]
}

pub fn markdown(a: &Analysis, title: &str) -> String {
    let s = &a.stats;
    let mut o = format!("# FPS-профіль клієнта: {title}\n\n");
    o += &format!(
        "{} кадрів за {:.1} с. Середній FPS {:.1}; 1% low {:.1}; 0.1% low {:.1}. Кадр: медіана {:.1} мс, p95 {:.1}, p99 {:.1}, найдовший {:.1} мс.\n\n",
        s.frames, s.seconds, s.avg_fps, s.low1_fps, s.low01_fps, s.p50_ms, s.p95_ms, s.p99_ms, s.max_ms
    );
    o += &format!(
        "Повільні кадри (довші за {:.1} мс): {}. Довші за 33 мс: {}, 50 мс: {}, 100 мс: {}, 250 мс: {}.\n\n",
        a.slow_ms, a.slow_frames, s.over[0], s.over[1], s.over[2], s.over[3]
    );
    o += &format!(
        "Чанків від сервера: {}. Вони прийшли в {:.1}% усіх кадрів і в {} із {} повільних.\n\n",
        a.chunks, a.with_chunks_pct, a.slow_with_chunks, a.slow_frames
    );
    if !a.worst.is_empty() {
        o += "## Найдовші кадри\n\n| с від старту | мс | нових чанків |\n|---|---|---|\n";
        for w in &a.worst {
            o += &format!("| {:.1} | {:.1} | {} |\n", w.end_s, w.ms, w.chunks);
        }
        o += "\n";
    }
    o + STEPS + ".\n"
}

#[cfg(test)]
mod tests;
