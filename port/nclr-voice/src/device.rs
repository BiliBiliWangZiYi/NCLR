pub struct Audio(u64);
#[cfg(target_os = "ios")]
extern "C" {
    fn svc_begin(token: u64);
    fn svc_end(token: u64);
    fn svc_pcm(out: *const i16, input: *mut i16, ptt: bool) -> bool;
}
pub fn start(token: u64) -> Audio {
    #[cfg(target_os = "ios")]
    unsafe {
        svc_begin(token)
    }
    Audio(token)
}
impl Drop for Audio {
    fn drop(&mut self) {
        #[cfg(target_os = "ios")]
        unsafe {
            svc_end(self.0)
        }
        let _ = self.0;
    }
}
pub fn process(out: &[i16; 1920], input: &mut [i16; 960], ptt: bool) -> bool {
    #[cfg(target_os = "ios")]
    unsafe {
        return svc_pcm(out.as_ptr(), input.as_mut_ptr(), ptt);
    }
    #[cfg(all(not(target_os = "ios"), feature = "loopback"))]
    {
        if out.iter().any(|x| x.unsigned_abs() > 100) {
            super::FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        for (i, x) in input.iter_mut().enumerate() {
            *x = (8000. * (i as f32 * 0.06).sin()) as i16;
        }
        ptt
    }
    #[cfg(all(not(target_os = "ios"), not(feature = "loopback")))]
    {
        let _ = (out, input, ptt);
        false
    }
}
