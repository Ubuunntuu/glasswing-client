// SPDX-License-Identifier: MIT OR Apache-2.0

//! Writes `options.toml` away from the window thread.
//!
//! Toggle Sprint keeps its state between runs, so a press of the sprint key
//! saves the options in the middle of a fight. Reading, writing and renaming
//! the file there held the frame, and the press with it, for as long as the
//! disk and the virus scanner took.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::JoinHandle;

use super::Options;

/// The thread that writes the options, started by the first change. Dropping
/// it waits until the last change is on the disk.
#[derive(Debug)]
pub struct OptionsWriter {
    path: PathBuf,
    thread: Option<(Sender<Options>, JoinHandle<()>)>,
}

impl OptionsWriter {
    /// A writer of the file at `path`.
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path, thread: None }
    }

    /// Writes `options` soon; a newer change replaces one still waiting.
    pub fn save(&mut self, options: &Options) {
        if self.thread.is_none() {
            self.thread = start(self.path.clone());
        }
        let sent = self
            .thread
            .as_ref()
            .is_some_and(|(changes, _)| changes.send(options.clone()).is_ok());
        if !sent {
            write(&self.path, options);
        }
    }
}

impl Drop for OptionsWriter {
    fn drop(&mut self) {
        if let Some((changes, thread)) = self.thread.take() {
            // The thread writes what is left and stops.
            drop(changes);
            if thread.join().is_err() {
                tracing::warn!("the thread that saves the options panicked");
            }
        }
    }
}

fn start(path: PathBuf) -> Option<(Sender<Options>, JoinHandle<()>)> {
    let (sender, changes) = channel();
    std::thread::Builder::new()
        .name("cindral-options".to_string())
        .spawn(move || write_changes(&path, &changes))
        .map(|thread| (sender, thread))
        .map_err(|error| tracing::warn!(%error, "the options are saved on the window thread"))
        .ok()
}

fn write_changes(path: &Path, changes: &Receiver<Options>) {
    while let Ok(change) = changes.recv() {
        let newest = changes.try_iter().last().unwrap_or(change);
        write(path, &newest);
    }
}

fn write(path: &Path, options: &Options) {
    if let Err(error) = options.save(path) {
        tracing::warn!(path = %path.display(), %error, "could not save the options");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_change_is_on_the_disk_once_the_writer_is_gone() {
        let folder = std::env::temp_dir().join(format!("cindral-writer-{}", std::process::id()));
        let path = folder.join(super::super::FILE_NAME);
        let mut writer = OptionsWriter::new(path.clone());
        let mut options = Options::default();
        for fps in 30..60 {
            options.video.max_fps = fps;
            writer.save(&options);
        }
        drop(writer);
        assert_eq!(Options::load(&path).video.max_fps, 59);
        std::fs::remove_dir_all(folder).expect("the folder was made here");
    }
}
