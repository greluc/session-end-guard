// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the session-end-guard contributors

//! The guard from the outside.

#![cfg(windows)]

use std::io;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

#[test]
fn a_dropped_guard_never_calls_back_and_lets_go_of_the_callback() -> io::Result<()> {
    let is_called = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&is_called);
    let guard = session_end_guard::watch(move || seen.store(true, Ordering::SeqCst))?;
    drop(guard);
    assert!(!is_called.load(Ordering::SeqCst));
    assert_eq!(Arc::strong_count(&is_called), 1);
    Ok(())
}

#[test]
fn several_guards_live_beside_each_other() -> io::Result<()> {
    let first = session_end_guard::watch(|| {})?;
    let second = session_end_guard::watch(|| {})?;
    drop(first);
    let third = session_end_guard::watch(|| {})?;
    drop((second, third));
    Ok(())
}
