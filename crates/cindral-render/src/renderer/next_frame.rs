// SPDX-License-Identifier: MIT OR Apache-2.0

//! The wait for a free place in the swap chain, away from the window thread.
//!
//! Taking the next surface texture blocks until the screen took the frame
//! before it. On the window thread that wait sat between reading the mouse and
//! drawing: the picture showed where the mouse was one refresh earlier than it
//! had to, and a click made during the wait was only read after it. Here a
//! thread of its own waits as soon as a frame is presented, notes when the
//! place came free and wakes the window, which reads the mouse afterwards.
//!
//! A swap chain of Direct3D 12 counts its free places in a semaphore that
//! neither a new configuration nor a dropped texture sets back: a lower
//! frame latency keeps the places of the higher one, and a texture dropped
//! without a present takes its place away for good, so the next wait runs into
//! its timeout of a second (both measured).
//! [`FramePlaces`] keeps the count, and `Renderer::configure_surface` corrects it.

use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Instant;

/// Wakes the window's event loop; called from the waiting thread.
pub type WakeWindow = Arc<dyn Fn() + Send + Sync>;

/// When the place of the next frame came free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextFrame {
    /// Nobody waits: the frame waits for its place itself.
    Unasked,
    /// The screen still shows the frame before the last one.
    Waiting,
    /// The place is free.
    Free {
        /// When the last frame was submitted. Behind a slow GPU its present
        /// blocks, so the wait may begin there.
        submitted: Instant,
        /// When the wait for the place ended.
        at: Instant,
    },
}

/// The surface texture of the next frame.
struct Taken<T> {
    texture: T,
    submitted: Instant,
    at: Instant,
}

/// Where the wait stands.
enum Wait<T> {
    Idle,
    Asked,
    Done(Taken<T>),
}

struct Shared<T> {
    wait: Mutex<Wait<T>>,
    changed: Condvar,
}

impl<T> Shared<T> {
    fn lock(&self) -> MutexGuard<'_, Wait<T>> {
        self.wait.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, wait: Wait<T>) {
        *self.lock() = wait;
        self.changed.notify_all();
    }

    /// Takes the texture, waiting for it if it was asked for.
    fn take(&self) -> Option<Taken<T>> {
        let mut wait = self.lock();
        while matches!(*wait, Wait::Asked) {
            wait = self
                .changed
                .wait(wait)
                .unwrap_or_else(PoisonError::into_inner);
        }
        match std::mem::replace(&mut *wait, Wait::Idle) {
            Wait::Done(taken) => Some(taken),
            Wait::Idle | Wait::Asked => None,
        }
    }
}

/// One wait, asked for with a frame and started once it is presented. Dropped
/// before that (the frame was never presented), it takes the question back.
pub(super) struct Request {
    shared: Arc<Shared<wgpu::CurrentSurfaceTexture>>,
    surface: Arc<wgpu::Surface<'static>>,
    waiter: Sender<(Self, Instant)>,
    started: bool,
}

impl Request {
    /// Starts the wait; the frame was submitted at `submitted`.
    pub(super) fn start(mut self, submitted: Instant) {
        self.started = true;
        let waiter = self.waiter.clone();
        if let Err(returned) = waiter.send((self, submitted)) {
            // The thread stopped: `drop` takes the question back.
            returned.0 .0.cancel();
        }
    }

    fn cancel(mut self) {
        self.started = false;
    }

    fn run(self, submitted: Instant) {
        let texture = self.surface.get_current_texture();
        self.shared.set(Wait::Done(Taken {
            texture,
            submitted,
            at: Instant::now(),
        }));
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        if !self.started {
            self.shared.set(Wait::Idle);
        }
    }
}

/// Ends every wait when the thread stops, even by a panic.
struct StopGuard(Arc<Shared<wgpu::CurrentSurfaceTexture>>);

impl Drop for StopGuard {
    fn drop(&mut self) {
        let mut wait = self.0.lock();
        if matches!(*wait, Wait::Asked) {
            *wait = Wait::Idle;
        }
        self.0.changed.notify_all();
    }
}

/// The thread that waits for the place of the next frame.
pub(super) struct FrameWaiter {
    shared: Arc<Shared<wgpu::CurrentSurfaceTexture>>,
    waiter: Option<Sender<(Request, Instant)>>,
    thread: Option<JoinHandle<()>>,
}

impl FrameWaiter {
    /// Starts the thread; `None` when it cannot be started.
    pub(super) fn start(wake: WakeWindow) -> Option<Self> {
        let shared = Arc::new(Shared {
            wait: Mutex::new(Wait::Idle),
            changed: Condvar::new(),
        });
        let (waiter, requests) = channel::<(Request, Instant)>();
        let guard = StopGuard(Arc::clone(&shared));
        let thread = std::thread::Builder::new()
            .name("cindral-frame".into())
            .spawn(move || {
                let _guard = guard;
                while let Ok((request, submitted)) = requests.recv() {
                    request.run(submitted);
                    wake();
                }
            });
        match thread {
            Ok(thread) => Some(Self {
                shared,
                waiter: Some(waiter),
                thread: Some(thread),
            }),
            Err(error) => {
                tracing::warn!(%error, "no frame thread: frames wait on the window thread");
                None
            }
        }
    }

    /// Asks for the place after the frame about to be handed over.
    pub(super) fn ask(&self, surface: &Arc<wgpu::Surface<'static>>) -> Option<Request> {
        if self.thread.as_ref().is_none_or(JoinHandle::is_finished) {
            return None;
        }
        let waiter = self.waiter.clone()?;
        self.shared.set(Wait::Asked);
        Some(Request {
            shared: Arc::clone(&self.shared),
            surface: Arc::clone(surface),
            waiter,
            started: false,
        })
    }

    /// Where the wait stands, without waiting for it.
    pub(super) fn state(&self) -> NextFrame {
        match &*self.shared.lock() {
            Wait::Idle => NextFrame::Unasked,
            Wait::Asked => NextFrame::Waiting,
            Wait::Done(taken) => NextFrame::Free {
                submitted: taken.submitted,
                at: taken.at,
            },
        }
    }

    /// The texture that was asked for and when it came free, once it did.
    pub(super) fn take(&self) -> Option<(wgpu::CurrentSurfaceTexture, Instant)> {
        self.shared.take().map(|taken| (taken.texture, taken.at))
    }
}

impl Drop for FrameWaiter {
    fn drop(&mut self) {
        // Closing the channel ends the thread after the wait it is in.
        self.waiter = None;
        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                tracing::warn!("the frame thread panicked");
            }
        }
    }
}

/// The places a swap chain of Direct3D 12 really has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FramePlaces {
    /// The frame latency of the last configuration.
    latency: u32,
    /// The frames the swap chain takes before a wait blocks.
    places: u32,
}

impl FramePlaces {
    /// The places of a swap chain created with `latency`.
    pub(super) fn new(latency: u32) -> Self {
        Self {
            latency,
            places: latency,
        }
    }

    /// The swap chain was configured with `latency`: only a higher one
    /// changes the places.
    pub(super) fn configured(&mut self, latency: u32) {
        self.places += latency.saturating_sub(self.latency);
        self.latency = latency;
    }

    /// A texture was dropped without a present.
    pub(super) fn dropped(&mut self) {
        self.places = self.places.saturating_sub(1);
    }

    /// Whether the swap chain holds more frames than it was asked to.
    pub(super) fn too_many(&self) -> bool {
        self.places > self.latency
    }

    /// Whether the swap chain holds fewer frames than it was asked to.
    pub(super) fn too_few(&self) -> bool {
        self.places < self.latency
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn shared(wait: Wait<u8>) -> Arc<Shared<u8>> {
        Arc::new(Shared {
            wait: Mutex::new(wait),
            changed: Condvar::new(),
        })
    }

    #[test]
    fn taking_waits_for_the_place_that_was_asked_for() {
        let shared = shared(Wait::Asked);
        let taker = {
            let shared = Arc::clone(&shared);
            std::thread::spawn(move || shared.take().map(|taken| taken.texture))
        };
        std::thread::sleep(Duration::from_millis(5));
        let now = Instant::now();
        shared.set(Wait::Done(Taken {
            texture: 7,
            submitted: now,
            at: now,
        }));
        assert_eq!(taker.join().expect("taker"), Some(7));
        assert!(shared.take().is_none(), "a place is taken once");
    }

    #[test]
    fn a_question_taken_back_ends_the_wait() {
        let shared = shared(Wait::Asked);
        let taker = {
            let shared = Arc::clone(&shared);
            std::thread::spawn(move || shared.take().is_none())
        };
        shared.set(Wait::Idle);
        assert!(taker.join().expect("taker"));
    }

    #[test]
    fn a_lower_latency_keeps_the_places_until_one_is_dropped() {
        let mut places = FramePlaces::new(2);
        places.configured(1);
        assert!(places.too_many());
        places.dropped();
        assert!(!places.too_many() && !places.too_few());
        // Without VSync again: the higher latency brings its place.
        places.configured(2);
        assert!(!places.too_many() && !places.too_few());
    }

    #[test]
    fn a_dropped_texture_is_made_good_by_one_step_up_and_down() {
        let mut places = FramePlaces::new(1);
        places.dropped();
        assert!(places.too_few());
        places.configured(2);
        places.configured(1);
        assert!(!places.too_many() && !places.too_few());
    }
}
