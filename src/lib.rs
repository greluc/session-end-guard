// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the session-end-guard contributors

//! Calls back when Windows signs the user out, restarts or shuts down.
//!
//! Windows announces the end of a session only to windows, and window libraries often do not pass
//! it on. This crate keeps a hidden window on a thread of its own, so that the call also comes while
//! the windows of the program are busy.
//!
//! ```no_run
//! # #[cfg(windows)]
//! # fn main() -> std::io::Result<()> {
//! let guard = session_end_guard::watch(|| {
//!     // Bring everything into a safe state. Windows waits for a few seconds.
//! })?;
//! // Run the program.
//! drop(guard);
//! # Ok(())
//! # }
//! # #[cfg(not(windows))]
//! # fn main() {}
//! ```
//!
//! On other systems the crate is empty.

#[cfg(windows)]
mod guard;
#[cfg(windows)]
mod hidden_window;

#[cfg(windows)]
pub use guard::SessionEndGuard;
#[cfg(windows)]
pub use guard::watch;
