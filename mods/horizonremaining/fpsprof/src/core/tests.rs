use super::*;

#[test]
fn stats_of_steady_and_hitching_frames() {
    let mut ms = vec![10.0f32; 990];
    ms.extend([200.0; 10]);
    let s = stats(&ms);
    assert_eq!(s.frames, 1000);
    assert_eq!(s.p50_ms, 10.0);
    assert_eq!(s.max_ms, 200.0);
    assert!((s.low1_fps - 5.0).abs() < 1e-9, "{}", s.low1_fps);
    assert_eq!(s.over, [10, 10, 10, 0]);
    assert!((s.avg_fps - 1000.0 / 11.9).abs() < 0.01);
    assert_eq!(stats(&[]).frames, 0);
}

#[test]
fn slow_frames_are_set_beside_the_chunks_that_came() {
    // 200 frames of 10 ms, every 50th 300 ms; chunks in three of the four slow ones and ten others.
    let mut end_s = 0.0;
    let frames: Vec<Frame> = (0..200)
        .map(|i| {
            let slow = i % 50 == 49;
            let ms = if slow { 300.0 + i as f32 } else { 10.0 };
            end_s += ms / 1000.0;
            let chunks = if slow { u32::from(i > 60) * 5 } else { u32::from(i < 10) };
            Frame { end_s, ms, chunks }
        })
        .collect();
    let a = analyze(&frames);
    assert_eq!((a.slow_frames, a.slow_with_chunks, a.chunks), (4, 3, 25));
    assert!((a.with_chunks_pct - 6.5).abs() < 1e-9);
    assert_eq!((a.worst.len(), a.worst[0].ms), (4, 499.0));
    assert!(chat_lines(&a)[2].contains("3 із 4"), "{:?}", chat_lines(&a));
    assert!(markdown(&a, "test").contains("| 499.0 | 5 |"));
    assert_eq!(analyze(&[]).slow_frames, 0);
}
