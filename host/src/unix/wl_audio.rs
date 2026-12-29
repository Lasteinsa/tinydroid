//! Lazy PulseAudio/PipeWire 48 kHz stereo PCM output for the Wayland UI process.
use super::wl_ffi::{PaBufferAttr, PaSampleSpec, PulseLib};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::thread::JoinHandle;
use std::time::Duration;

pub struct WlAudio {
    tx: Option<SyncSender<Vec<i16>>>,
    th: Option<JoinHandle<()>>,
}

impl WlAudio {
    pub fn new() -> Self { Self { tx: None, th: None } }

    pub fn play(&mut self, pcm: Vec<i16>) {
        if pcm.is_empty() { return; }
        let silent = pcm.iter().all(|&s| s == 0);
        if self.tx.is_none() {
            if silent { return; }
            let Some(lib) = (unsafe { PulseLib::load() }) else { return };
            let (tx, rx) = mpsc::sync_channel::<Vec<i16>>(16);
            let th = std::thread::Builder::new().name("td-audio".into()).spawn(move || unsafe {
                let spec = PaSampleSpec { format: 3, rate: 48_000, channels: 2 }; // PA_SAMPLE_S16LE
                let attr = PaBufferAttr { maxlength: u32::MAX, tlength: 9_600, prebuf: u32::MAX, minreq: u32::MAX, fragsize: u32::MAX };
                let mut pa: *mut std::ffi::c_void = std::ptr::null_mut();
                let mut quiet_samples = 0usize;
                loop {
                    let chunk = match rx.recv_timeout(Duration::from_secs(5)) {
                        Ok(c) => c,
                        Err(RecvTimeoutError::Timeout) => {
                            if !pa.is_null() { (lib.drain)(pa, std::ptr::null_mut()); (lib.free)(pa); pa = std::ptr::null_mut(); }
                            quiet_samples = 0;
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    };
                    if chunk.iter().all(|&s| s == 0) {
                        quiet_samples += chunk.len() / 2;
                        if quiet_samples > 48_000 * 5 {
                            if !pa.is_null() { (lib.drain)(pa, std::ptr::null_mut()); (lib.free)(pa); pa = std::ptr::null_mut(); }
                            continue;
                        }
                    } else {
                        quiet_samples = 0;
                    }
                    if pa.is_null() {
                        let mut err = 0;
                        pa = (lib.new)(std::ptr::null(), c"Tinydroid".as_ptr(), 1, std::ptr::null(), c"Android".as_ptr(), &spec, std::ptr::null(), &attr, &mut err);
                        if pa.is_null() { continue; }
                    }
                    let mut err = 0;
                    if (lib.write)(pa, chunk.as_ptr() as *const _, chunk.len() * 2, &mut err) < 0 {
                        (lib.free)(pa);
                        pa = std::ptr::null_mut();
                    }
                }
                if !pa.is_null() { (lib.free)(pa); }
            });
            match th {
                Ok(h) => { self.tx = Some(tx); self.th = Some(h); }
                Err(_) => return,
            }
        }
        if let Some(tx) = &self.tx {
            let _ = tx.try_send(pcm);
        }
    }
}

impl Drop for WlAudio {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(th) = self.th.take() { let _ = th.join(); }
    }
}
