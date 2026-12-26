//! Wakes the window when something it shows has changed from outside, such as a note, a knob on a
//! controller or the music program. Without it the window would have to redraw all the time.

use std::{
    sync::{
        Arc,
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    thread::JoinHandle,
    time::Duration,
};

use sixide_core::Shared;

/// Runs until it is dropped, which waits for the thread to end: a plugin can be unloaded right after.
pub struct Watch {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    pub fn new(ctx: egui::Context, shared: Arc<Shared>) -> Self {
        let (stop, stopped) = channel();
        let thread = std::thread::Builder::new()
            .name("sixide-watch".into())
            .spawn(move || {
                let mut last = shared.fingerprint();
                while stopped.recv_timeout(Duration::from_millis(33)) == Err(RecvTimeoutError::Timeout) {
                    let now = shared.fingerprint();
                    if now != last {
                        last = now;
                        ctx.request_repaint();
                    }
                }
            })
            .ok();
        Self { stop: Some(stop), thread }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
