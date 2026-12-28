use rusty_opus::{Application, OpusDecoder, OpusEncoder};
use std::io::{Read, Write};
fn main() {
    let mut out = std::fs::File::create("rust.opusframes").unwrap();
    let mut enc = OpusEncoder::new(48000, 1, Application::Voip).unwrap();
    let mut dec = OpusDecoder::new(48000, 1).unwrap();
    let mut input = std::fs::File::open("java.opusframes").unwrap();
    let mut energy = 0f64;
    for i in 0..50 {
        let mut packet = [0u8; 1275];
        let frame =
            std::array::from_fn::<_, 960, _>(|j| 0.25 * ((960 * i + j) as f32 * 0.06).sin());
        let n = enc.encode(&frame, 960, &mut packet).unwrap();
        out.write_all(&(n as u16).to_be_bytes()).unwrap();
        out.write_all(&packet[..n]).unwrap();
        let mut len = [0; 2];
        input.read_exact(&mut len).unwrap();
        let p = &mut packet[..u16::from_be_bytes(len) as usize];
        input.read_exact(p).unwrap();
        let mut pcm = [0.; 960];
        assert_eq!(dec.decode(p, 960, &mut pcm).unwrap(), 960);
        energy += pcm.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>();
    }
    println!("Java -> Rust RMS {}", (energy / 48000.).sqrt());
    assert!(energy > 1.);
}
