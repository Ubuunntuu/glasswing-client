// SPDX-License-Identifier: MIT OR Apache-2.0

//! Frames that start as late as the screen or the GPU allows.
//!
//! A frame waits for the refresh of the screen anyway, so one drawn right
//! after the last refresh shows a mouse that is a whole refresh old. Here it
//! starts just early enough to be ready in time: the longest work of the last
//! frames plus a margin before the refresh. A frame that came too late widens
//! the margin, and a scene too heavy to wait is drawn at once, as before.
//!
//! Without VSync the same happens behind a GPU that is slower than the
//! processor: two frames wait in line for it, so the next one starts just
//! early enough to reach the GPU before it runs out of work.

use std::time::{Duration, Instant};

/// The margin before the refresh to start with, and the least.
const MARGIN_MIN: Duration = Duration::from_micros(1_000);
/// A wider margin is no use: after [`MISSES`] more, frames start at once for
/// a while instead.
const MARGIN_MAX: Duration = Duration::from_micros(4_000);
/// The margin a new try begins with at most.
const MARGIN_RETRY: Duration = Duration::from_micros(2_000);
/// What a missed refresh adds to the margin.
const MARGIN_STEP: Duration = Duration::from_micros(500);
/// The frames without a miss after which the margin shrinks by half a step.
const CLEAN_FRAMES: u32 = 1_200;
/// The misses in spite of [`MARGIN_MAX`] that end the late starts, each less
/// than [`MISS_FRAMES`] frames after the one before.
const MISSES: u32 = 4;
const MISS_FRAMES: u32 = 240;
/// How long frames start at once after the margin did not help: the first
/// time, and at most. It doubles until the margin holds for [`CLEAN_FRAMES`].
const PAUSE: (Duration, Duration) = (Duration::from_secs(5), Duration::from_secs(40));
/// More than any GPU time.
const GPU_NEVER: Duration = Duration::from_secs(20);
/// The least GPU time of a frame for a late start without VSync, to begin
/// and to go on with it.
const GPU_SLOW: (Duration, Duration) = (Duration::from_micros(3_000), Duration::from_micros(2_400));
/// What the processor has left before the GPU runs out of work, besides a
/// tenth of the GPU time.
const GPU_MARGIN: Duration = Duration::from_micros(1_000);
/// A wait shorter than this is none.
const NO_WAIT: Duration = Duration::from_micros(200);
/// The frames in a row that change the mind about a slow GPU.
const GPU_FRAMES: u32 = 30;
/// The frames of one half of the memory for the longest work.
const PEAK_FRAMES: u32 = 120;
/// The longest a window waits to hear that its place is free.
pub(in crate::window) const LONGEST_WAIT: Duration = Duration::from_millis(100);

/// The longest work of the last one to two times [`PEAK_FRAMES`] frames.
#[derive(Debug, Default)]
struct Peak {
    before: Duration,
    now: Duration,
    frames: u32,
}

impl Peak {
    fn add(&mut self, work: Duration) {
        if self.frames == PEAK_FRAMES {
            self.before = std::mem::take(&mut self.now);
            self.frames = 0;
        }
        self.now = self.now.max(work);
        self.frames += 1;
    }

    fn longest(&self) -> Duration {
        self.before.max(self.now)
    }
}

/// The shortest and longest cost of the last frames.
#[derive(Debug, Default)]
struct Costs {
    processor: Peak,
    gpu: Peak,
    /// The shortest GPU times, as what they lack to [`GPU_NEVER`].
    gpu_spare: Peak,
}

impl Costs {
    fn note(&mut self, processor: Duration, gpu: Duration) {
        self.processor.add(processor);
        self.gpu.add(gpu);
        self.gpu_spare.add(GPU_NEVER.saturating_sub(gpu));
    }

    fn shortest_gpu(&self) -> Duration {
        GPU_NEVER.saturating_sub(self.gpu_spare.longest())
    }
}

/// What the frames wait for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum Pace {
    /// VSync, with a refresh every so often.
    Screen(Duration),
    /// No VSync: a slow GPU, if anything.
    Gpu,
    /// Unknown: every frame starts at once.
    Unknown,
}

/// When the frames of the game start.
#[derive(Debug)]
pub(in crate::window) struct LateStart {
    /// Off with `CINDRAL_LATE_FRAMES=0`.
    allowed: bool,
    /// Whether the last frame was drawn for a late start of the next one.
    on: bool,
    /// Whether the window waits to hear that the place is free.
    waiting: bool,
    costs: Costs,
    /// What the last planned frame waits for.
    pace: Pace,
    /// The frames in a row that speak for (starting) or against (on) a slow GPU.
    gpu_votes: u32,
    margin: Duration,
    /// The frames since the last miss or change of the margin.
    clean: u32,
    /// The misses in spite of the widest margin.
    misses: u32,
    /// The length of the next pause.
    pause: Duration,
    paused_until: Option<Instant>,
    last_free: Option<Instant>,
}

impl LateStart {
    pub(in crate::window) fn new(allowed: bool) -> Self {
        Self {
            allowed,
            on: false,
            waiting: false,
            costs: Costs::default(),
            pace: Pace::Unknown,
            gpu_votes: 0,
            margin: MARGIN_MIN,
            clean: 0,
            misses: 0,
            pause: PAUSE.0,
            paused_until: None,
            last_free: None,
        }
    }

    /// Whether `CINDRAL_LATE_FRAMES` leaves it on.
    pub(in crate::window) fn allowed_from_env() -> bool {
        std::env::var("CINDRAL_LATE_FRAMES").map_or(true, |value| value.trim() != "0")
    }

    /// Notes a drawn frame: its time on the processor and on the GPU, and how
    /// long it `waited` for its place.
    pub(in crate::window) fn note(&mut self, processor: Duration, gpu: Duration, waited: Duration) {
        self.costs.note(processor, gpu);
        if self.pace == Pace::Gpu && !self.on {
            self.vote(waited >= GPU_MARGIN);
        }
    }

    fn vote(&mut self, slow_gpu: bool) {
        self.gpu_votes = if slow_gpu == self.on {
            0
        } else {
            self.gpu_votes + 1
        };
    }

    /// Whether the frame after the one about to be drawn starts late.
    pub(in crate::window) fn plan(&mut self, now: Instant, pace: Pace) -> bool {
        if std::mem::discriminant(&pace) != std::mem::discriminant(&self.pace) {
            self.on = false;
            self.gpu_votes = 0;
        }
        self.pace = pace;
        if self.paused_until.is_some_and(|until| now >= until) {
            self.paused_until = None;
        }
        // Some way between the two answers, so they do not alternate.
        let room = self.costs.gpu.frames > 0
            && match pace {
                Pace::Screen(refresh) => {
                    let share = if self.on { 0.85 } else { 0.7 };
                    self.lead() < refresh.mul_f32(share)
                }
                Pace::Gpu => {
                    let gpu = self.costs.shortest_gpu();
                    let processor = self.costs.processor.longest();
                    let (slow, times) = if self.on {
                        (GPU_SLOW.1, 1.2)
                    } else {
                        (GPU_SLOW.0, 1.5)
                    };
                    let agreed = self.on != (self.gpu_votes >= GPU_FRAMES);
                    agreed && gpu >= slow && gpu > processor.mul_f32(times) + GPU_MARGIN
                }
                Pace::Unknown => false,
            };
        let was = self.on;
        if self.on && !room && matches!(pace, Pace::Screen(_)) {
            self.lose_room(now, pace);
        }
        self.on = self.allowed && self.paused_until.is_none() && room;
        if self.on != was {
            self.gpu_votes = 0;
        }
        if !self.on {
            self.last_free = None;
        }
        self.on
    }

    /// The late starts end for want of time before the refresh. The margin
    /// only shrinks while they go on, so it is set back here: left wide, it
    /// alone could keep them off for good after one slow moment, such as a
    /// new window size.
    fn lose_room(&mut self, now: Instant, pace: Pace) {
        let wide = self.margin > MARGIN_RETRY;
        self.margin = self.margin.min(MARGIN_RETRY);
        // The margin took the room, not the work: trying again at once would
        // only miss again.
        if wide && matches!(pace, Pace::Screen(refresh) if self.lead() < refresh.mul_f32(0.7)) {
            self.pause(now);
        }
    }

    /// The window is in front again. Windows can show one in the background
    /// less often than the screen refreshes, which looked like missed
    /// refreshes: they say nothing about the frames to come.
    pub(in crate::window) fn in_front(&mut self) {
        self.margin = self.margin.min(MARGIN_RETRY);
        self.clean = 0;
        self.misses = 0;
        self.pause = PAUSE.0;
        self.paused_until = None;
        self.last_free = None;
    }

    fn pause(&mut self, now: Instant) {
        self.margin = MARGIN_RETRY;
        self.misses = 0;
        self.paused_until = Some(now + self.pause);
        self.pause = (self.pause * 2).min(PAUSE.1);
    }

    /// The time before the refresh a frame starts.
    fn lead(&self) -> Duration {
        let work = self.costs.processor.longest();
        work.saturating_add(self.costs.gpu.longest())
            .saturating_add(self.margin)
    }

    /// The frame is on its way: the window now waits for its place, if
    /// `asked`. Returns the latest start of the next frame then.
    pub(in crate::window) fn drawn(&mut self, now: Instant, asked: bool) -> Option<Instant> {
        self.waiting = asked;
        asked.then(|| now + LONGEST_WAIT)
    }

    /// Whether the window waits to hear that its place is free.
    pub(in crate::window) fn is_waiting(&self) -> bool {
        self.waiting
    }

    /// Nobody will tell: the next frame starts at once.
    pub(in crate::window) fn forget(&mut self) {
        self.waiting = false;
        self.last_free = None;
    }

    /// The place of the next frame came free at `free`, for a last frame
    /// `submitted` before that: the screen took a frame, or the GPU finished
    /// one. Returns when the next one starts.
    pub(in crate::window) fn start_after(&mut self, submitted: Instant, free: Instant) -> Instant {
        self.waiting = false;
        let refresh = match self.pace {
            Pace::Screen(refresh) => refresh,
            Pace::Gpu => {
                self.vote(free.saturating_duration_since(submitted) >= NO_WAIT);
                // The GPU has just begun with the last frame.
                let gpu = self.costs.shortest_gpu();
                let lead = self.costs.processor.longest() + GPU_MARGIN + gpu / 10;
                return free + gpu.saturating_sub(lead);
            }
            Pace::Unknown => return free,
        };
        if let Some(last) = self.last_free.replace(free) {
            self.judge(free, free.saturating_duration_since(last), refresh);
        }
        free + refresh.saturating_sub(self.lead())
    }

    /// Learns from the time between two refreshes that took a frame.
    fn judge(&mut self, now: Instant, gap: Duration, refresh: Duration) {
        // A much longer gap is a pause of the game, not a start too late.
        let missed = gap > refresh.mul_f32(1.5) && gap < refresh * 4;
        if missed {
            self.clean = 0;
            if self.margin < MARGIN_MAX {
                self.margin = (self.margin + MARGIN_STEP).min(MARGIN_MAX);
                return;
            }
            self.misses += 1;
            if self.misses >= MISSES {
                self.pause(now);
            }
        } else {
            self.clean += 1;
            if self.clean >= MISS_FRAMES {
                self.misses = 0;
            }
            if self.clean >= CLEAN_FRAMES {
                self.clean = 0;
                self.pause = PAUSE.0;
                self.margin = (self.margin - MARGIN_STEP / 2).max(MARGIN_MIN);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFRESH: Duration = Duration::from_micros(16_667);

    fn ms(ms: f32) -> Duration {
        Duration::from_secs_f32(ms / 1000.0)
    }

    const SCREEN: Pace = Pace::Screen(REFRESH);

    fn work(late: &mut LateStart, processor: f32) {
        late.note(ms(processor), ms(0.5), ms(0.0));
    }

    fn late(processor: f32) -> LateStart {
        let mut late = LateStart::new(true);
        work(&mut late, processor);
        assert!(late.plan(Instant::now(), SCREEN));
        late
    }

    #[test]
    fn a_light_frame_starts_its_work_and_the_margin_before_the_refresh() {
        let free = Instant::now();
        let start = late(1.5).start_after(free, free);
        let left = free + REFRESH - start;
        assert!(left >= ms(2.9) && left <= ms(3.1), "{left:?}");
    }

    #[test]
    fn a_heavy_scene_or_no_vsync_starts_at_once() {
        let now = Instant::now();
        let mut late = LateStart::new(true);
        assert!(!late.plan(now, SCREEN), "nothing measured yet");
        work(&mut late, 14.0);
        assert!(!late.plan(now, SCREEN));
        let mut late = LateStart::new(true);
        work(&mut late, 1.0);
        assert!(!late.plan(now, Pace::Gpu));
        assert!(!late.plan(now, Pace::Unknown));
        let mut unmeasured = LateStart::new(true);
        unmeasured.note(ms(1.0), Duration::MAX, ms(0.0));
        assert!(!unmeasured.plan(now, SCREEN));
        let mut off = LateStart::new(false);
        work(&mut off, 1.0);
        assert!(!off.plan(now, SCREEN));
    }

    #[test]
    fn behind_a_slow_gpu_a_frame_reaches_it_before_it_runs_dry() {
        let now = Instant::now();
        let mut late = LateStart::new(true);
        for _ in 0..GPU_FRAMES {
            assert!(!late.plan(now, Pace::Gpu), "not before it is sure");
            late.note(ms(1.0), ms(8.0), ms(6.0));
        }
        assert!(late.plan(now, Pace::Gpu));
        // 8 ms of the GPU, less 1 of the processor and 1.8 to spare.
        let left = late.start_after(now, now + ms(1.0)) - now;
        assert!(left >= ms(6.1) && left <= ms(6.3), "{left:?}");
        // The places are free at once: something else is the limit now.
        for _ in 0..GPU_FRAMES {
            assert!(late.plan(now, Pace::Gpu));
            late.start_after(now, now);
        }
        assert!(!late.plan(now, Pace::Gpu));
    }

    #[test]
    fn a_long_frame_is_remembered_for_a_while() {
        let mut late = late(1.0);
        work(&mut late, 6.0);
        for _ in 0..PEAK_FRAMES {
            work(&mut late, 1.0);
        }
        assert_eq!(late.costs.processor.longest(), ms(6.0));
        for _ in 0..PEAK_FRAMES {
            work(&mut late, 1.0);
        }
        assert_eq!(late.costs.processor.longest(), ms(1.0));
    }

    #[test]
    fn a_missed_refresh_widens_the_margin_and_clean_frames_narrow_it() {
        let mut late = late(1.0);
        let mut free = Instant::now();
        late.start_after(free, free);
        free += REFRESH * 2;
        late.start_after(free, free);
        assert_eq!(late.margin, MARGIN_MIN + MARGIN_STEP);
        // A long pause (a world loads) says nothing about the margin.
        free += REFRESH * 9;
        late.start_after(free, free);
        assert_eq!(late.margin, MARGIN_MIN + MARGIN_STEP);
        for _ in 0..CLEAN_FRAMES * 3 {
            free += REFRESH;
            late.start_after(free, free);
        }
        assert_eq!(late.margin, MARGIN_MIN);
    }

    #[test]
    fn frames_that_keep_missing_start_at_once_for_a_while() {
        let mut late = late(1.0);
        let mut free = Instant::now();
        let mut until_paused = |late: &mut LateStart| {
            while late.paused_until.is_none() {
                free += REFRESH * 2;
                late.start_after(free, free);
            }
            free
        };
        let first = until_paused(&mut late);
        assert!(!late.plan(first, SCREEN));
        assert!(!late.plan(first + PAUSE.0 - ms(1.0), SCREEN));
        assert!(late.plan(first + PAUSE.0, SCREEN));
        assert_eq!(late.margin, MARGIN_RETRY);
        // It did not help again: the next pause is longer.
        let second = until_paused(&mut late);
        assert!(!late.plan(second + PAUSE.0, SCREEN));
        assert!(late.plan(second + PAUSE.0 * 2, SCREEN));
    }

    #[test]
    fn a_window_from_the_background_starts_late_again_once_in_front() {
        let mut late = late(1.0);
        let mut free = Instant::now();
        while late.paused_until.is_none() {
            free += REFRESH * 2;
            late.start_after(free, free);
        }
        assert!(!late.plan(free, SCREEN));
        late.in_front();
        assert!(late.plan(free, SCREEN));
        assert_eq!(late.margin, MARGIN_RETRY);
    }

    #[test]
    fn a_few_misses_far_apart_do_not_end_the_late_starts() {
        let mut late = late(1.0);
        let mut free = Instant::now();
        for _ in 0..40 {
            free += REFRESH * 2;
            late.start_after(free, free);
            for _ in 0..MISS_FRAMES {
                free += REFRESH;
                late.start_after(free, free);
            }
        }
        assert!(late.plan(free, SCREEN));
    }

    /// Regression: a new window size made one slow frame while the margin was
    /// wide. The frames started at once from then on, for good: the margin
    /// kept them off and only late frames narrow it.
    #[test]
    fn a_slow_moment_with_a_wide_margin_does_not_end_the_late_starts_for_good() {
        const FAST: Pace = Pace::Screen(Duration::from_micros(6_944));
        let now = Instant::now();
        let mut late = LateStart::new(true);
        work(&mut late, 1.0);
        assert!(late.plan(now, FAST));
        late.margin = MARGIN_MAX;
        work(&mut late, 9.0);
        assert!(!late.plan(now, FAST));
        for _ in 0..PEAK_FRAMES * 2 {
            work(&mut late, 1.0);
        }
        assert!(late.plan(now, FAST));
    }
}
