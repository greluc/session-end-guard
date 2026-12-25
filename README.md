# session-end-guard

Calls back when Windows signs the user out, restarts or shuts down.

Windows announces the end of a session only to windows, with `WM_QUERYENDSESSION` and
`WM_ENDSESSION`. Many window libraries do not pass these messages on. This crate keeps a hidden window
on a thread of its own, so that the call also comes while the windows of the program are busy.

```rust,no_run
fn main() -> std::io::Result<()> {
    let guard = session_end_guard::watch(|| {
        // Bring everything into a safe state.
    })?;
    // Run the program.
    drop(guard);
    Ok(())
}
```

## What it does and does not do

- The call comes once, and only when the end is certain. A shutdown that another program or the user
  cancels does not call back.
- Windows keeps the program until the callback returns, but only for a few seconds. After that it may
  end the program.
- It never objects to the end of the session and never delays the question that Windows asks first.
- A power cut, a crash of Windows or a program that is ended by force gives no call. Nothing that has
  to be safe may rest on this crate alone.
- A panic in the callback ends the program.
- On systems other than Windows the crate is empty.

## Code that is not checked by the compiler

All `unsafe` code is in `src/hidden_window.rs`: the calls of the Windows API and the procedure of the
hidden window. No pointer to data of the program is handed to Windows.

## Licence

`MIT OR Apache-2.0`, at your choice. Unless you state otherwise, a contribution you submit is licensed
the same way.
