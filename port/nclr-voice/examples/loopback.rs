use nclr_voice::*;
fn main() {
    let port = std::env::args().nth(1).unwrap().parse::<u16>().unwrap();
    let mut b = vec![0; 16];
    b.extend(i32::from(port).to_be_bytes());
    b.extend([0; 17]);
    b.extend(1024i32.to_be_bytes());
    b.extend(48f64.to_be_bytes());
    b.extend(1000i32.to_be_bytes());
    b.extend([1, 0, 0]);
    join(1, "127.0.0.1".into(), 0);
    let mut c = [1, 1, 20, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
    command(&c);
    request(1).unwrap();
    accept(1, &b);
    for i in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(15));
        if i > 8 && read() == [1, 2] {
            c[1] = 2
        }
        command(&c);
        if loopback_frames() >= 14 {
            leave(1);
            println!("Rust received 14 non-silent stereo frames");
            return;
        }
    }
    panic!("no audio");
}
