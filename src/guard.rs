// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the session-end-guard contributors

//! The guard and its thread.

use std::io;
use std::sync::mpsc;
use std::thread;
use std::thread::JoinHandle;

use crate::hidden_window::HiddenWindow;
use crate::hidden_window::WindowAddress;

/// Keeps the watch over the end of the session; dropping it ends the watch.
///
/// Dropping waits for a callback that is running, except inside that callback.
#[derive(Debug)]
#[must_use = "the watch ends when the guard is dropped"]
pub struct SessionEndGuard {
    window: WindowAddress,
    thread: Option<JoinHandle<()>>,
}

/// Calls `on_end` once Windows ends the session: at a sign-out, a restart or a shutdown.
///
/// The call comes on a thread of its own and only when the end is certain, not when Windows still
/// asks the programs. Windows ends the program when all of its windows have handled the
/// message, so the program lives until `on_end` returns, but no longer than a few seconds.
/// A panic in `on_end` ends the program.
///
/// # Errors
///
/// Returns the error of the system when it refuses the thread or the hidden window.
pub fn watch(on_end: impl FnOnce() + Send + 'static) -> io::Result<SessionEndGuard> {
    let (opened, window) = mpsc::sync_channel(1);
    let thread = thread::Builder::new()
        .name("session-end".to_owned())
        .spawn(move || match HiddenWindow::open(Box::new(on_end)) {
            Ok(window) => {
                if opened.send(Ok(window.address())).is_ok() {
                    window.run();
                }
            }
            Err(error) => {
                // The caller waits for this, so it is always received.
                let _received = opened.send(Err(error));
            }
        })?;
    let window = window.recv().map_err(io::Error::other)??;
    Ok(SessionEndGuard {
        window,
        thread: Some(thread),
    })
}

impl Drop for SessionEndGuard {
    fn drop(&mut self) {
        let Some(thread) = self.thread.take() else {
            return;
        };
        let is_closing = self.window.close();
        if is_closing && thread.thread().id() != thread::current().id() {
            // A panic has ended the program already.
            let _ended = thread.join();
        }
    }
}
