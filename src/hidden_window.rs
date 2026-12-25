// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the session-end-guard contributors

//! A window that nobody sees and that hears the end of the session.

use std::cell::RefCell;
use std::io;
use std::ptr;

use windows_sys::Win32::Foundation::ERROR_CLASS_ALREADY_EXISTS;
use windows_sys::Win32::Foundation::HINSTANCE;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::Foundation::LRESULT;
use windows_sys::Win32::Foundation::WPARAM;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::CreateWindowExW;
use windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW;
use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::DispatchMessageW;
use windows_sys::Win32::UI::WindowsAndMessaging::GetMessageW;
use windows_sys::Win32::UI::WindowsAndMessaging::MSG;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage;
use windows_sys::Win32::UI::WindowsAndMessaging::RegisterClassW;
use windows_sys::Win32::UI::WindowsAndMessaging::WM_APP;
use windows_sys::Win32::UI::WindowsAndMessaging::WM_CLOSE;
use windows_sys::Win32::UI::WindowsAndMessaging::WM_ENDSESSION;
use windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSW;
use windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_NOACTIVATE;
use windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_TOOLWINDOW;
use windows_sys::Win32::UI::WindowsAndMessaging::WS_POPUP;
use windows_sys::core::PCWSTR;
use windows_sys::w;

const CLASS_NAME: PCWSTR = w!("SessionEndGuard");

/// Asks the window to close; no other program knows it.
const CLOSE: u32 = WM_APP;

type Callback = Box<dyn FnOnce()>;

thread_local! {
    /// The callback of the window that this thread owns.
    static ON_END: RefCell<Option<Callback>> = const { RefCell::new(None) };
}

/// The window, which belongs to the thread that opened it.
#[derive(Debug)]
pub(crate) struct HiddenWindow(HWND);

/// Names a [`HiddenWindow`] for other threads.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WindowAddress(isize);

impl HiddenWindow {
    /// Opens the window on this thread, which has to call [`Self::run`].
    pub(crate) fn open(on_end: Callback) -> io::Result<Self> {
        // SAFETY: Without a name the call returns the handle of the program itself.
        let instance = unsafe { GetModuleHandleW(ptr::null()) };
        register_class(instance)?;
        ON_END.set(Some(on_end));
        // Only a top-level window hears the end of the session, a message-only window does not.
        // SAFETY: The class is registered, its name is a constant, and no pointer is handed over.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS_NAME,
                ptr::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                instance,
                ptr::null(),
            )
        };
        if window.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(window))
    }

    pub(crate) fn address(&self) -> WindowAddress {
        WindowAddress(self.0 as isize)
    }

    /// Handles the messages of the window until it is closed.
    #[expect(
        clippy::unused_self,
        reason = "only the thread that owns the window hears its messages"
    )]
    pub(crate) fn run(self) {
        let mut message = MSG::default();
        loop {
            // SAFETY: `message` is valid for writes for the whole call.
            let answer = unsafe { GetMessageW(&raw mut message, ptr::null_mut(), 0, 0) };
            // 0 stands for the end, -1 for an error.
            if answer <= 0 {
                return;
            }
            // SAFETY: `GetMessageW` has filled in `message`.
            unsafe { DispatchMessageW(&raw const message) };
        }
    }
}

impl WindowAddress {
    /// Asks the window to close; returns whether the window has got it.
    pub(crate) fn close(self) -> bool {
        // SAFETY: The call takes no pointers, and a window that is gone makes it fail.
        let answer = unsafe { PostMessageW(self.0 as HWND, CLOSE, 0, 0) };
        answer != 0
    }
}

/// Registers the class of the window, which stays for the life of the program.
fn register_class(instance: HINSTANCE) -> io::Result<()> {
    let class = WNDCLASSW {
        lpfnWndProc: Some(handle),
        hInstance: instance,
        lpszClassName: CLASS_NAME,
        ..WNDCLASSW::default()
    };
    // SAFETY: `class` is valid for the call, and its name and procedure for the whole program.
    if unsafe { RegisterClassW(&raw const class) } != 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    let is_registered = i32::try_from(ERROR_CLASS_ALREADY_EXISTS)
        .is_ok_and(|code| error.raw_os_error() == Some(code));
    if is_registered { Ok(()) } else { Err(error) }
}

/// Handles one message of the window; Windows calls it on the thread of the window.
///
/// # Safety
///
/// Only Windows may call it.
unsafe extern "system" fn handle(
    window: HWND,
    message: u32,
    first: WPARAM,
    second: LPARAM,
) -> LRESULT {
    match message {
        // `first` is 0 when a program has kept the session from ending.
        WM_ENDSESSION if first != 0 => {
            // The borrow ends before the call, which may handle further messages.
            let on_end = ON_END.take();
            if let Some(on_end) = on_end {
                on_end();
            }
            0
        }
        // Whoever closes the windows of a program does not end the watch.
        WM_CLOSE => 0,
        CLOSE => {
            // SAFETY: The window belongs to this thread and exists while it handles a message.
            unsafe { DestroyWindow(window) };
            // SAFETY: The call has no conditions.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: These are the arguments that Windows gave.
        _ => unsafe { DefWindowProcW(window, message, first, second) },
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;

    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_QUERYENDSESSION;

    use super::*;

    /// Sends `message` as Windows does, and waits for the answer.
    fn send(window: WindowAddress, message: u32, first: WPARAM) -> LRESULT {
        // SAFETY: The messages that the tests send carry no pointers.
        unsafe { SendMessageW(window.0 as HWND, message, first, 0) }
    }

    /// Lets `test` talk to an open window; its receiver hears every call.
    fn with_window(test: impl FnOnce(WindowAddress, &mpsc::Receiver<thread::ThreadId>)) {
        let (called, calls) = mpsc::channel();
        let (opened, address) = mpsc::channel();
        let owner = thread::spawn(move || {
            let on_end = move || called.send(thread::current().id()).unwrap_or_default();
            if let Ok(window) = HiddenWindow::open(Box::new(on_end)) {
                opened.send(window.address()).unwrap_or_default();
                window.run();
            }
        });
        let address = address.recv();
        assert!(address.is_ok(), "the window opens");
        if let Ok(address) = address {
            test(address, &calls);
            assert!(address.close(), "the window is open until here");
            assert!(owner.join().is_ok(), "the thread ends");
            // SAFETY: The call takes any value.
            let is_open = unsafe { IsWindow(address.0 as HWND) } != 0;
            assert!(!is_open, "the window is gone");
        }
    }

    #[test]
    fn the_end_of_the_session_calls_back_once_before_windows_goes_on() {
        with_window(|window, calls| {
            assert_eq!(send(window, WM_QUERYENDSESSION, 0), 1, "it never objects");
            assert_eq!(calls.try_iter().count(), 0, "a question is no end");
            assert_eq!(send(window, WM_ENDSESSION, 1), 0);
            assert_eq!(calls.try_iter().count(), 1);
            send(window, WM_ENDSESSION, 1);
            assert_eq!(calls.try_iter().count(), 0);
        });
    }

    #[test]
    fn a_session_that_goes_on_after_all_does_not_call_back() {
        with_window(|window, calls| {
            send(window, WM_QUERYENDSESSION, 0);
            send(window, WM_ENDSESSION, 0);
            assert_eq!(calls.try_iter().count(), 0);
            send(window, WM_ENDSESSION, 1);
            assert_eq!(calls.try_iter().count(), 1, "the next end still does");
        });
    }

    #[test]
    fn closing_the_windows_of_the_program_does_not_end_the_watch() {
        with_window(|window, calls| {
            send(window, WM_CLOSE, 0);
            send(window, WM_ENDSESSION, 1);
            assert_eq!(calls.try_iter().count(), 1);
        });
    }
}
