//! Keeps the app to one running copy: a second start wakes the first and exits.

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent,
    WaitForSingleObject,
};
use windows::core::HSTRING;

/// Holds the lock for the app's lifetime.
pub struct Instance {
    mutex: isize,
    event: isize,
}

pub enum Acquired {
    First(Instance),
    /// Another copy holds the lock.
    Running,
}

fn names(name: &str) -> (HSTRING, HSTRING) {
    (
        HSTRING::from(format!("Local\\{name}.Lock")),
        HSTRING::from(format!("Local\\{name}.Wake")),
    )
}

/// Takes the per-user lock `name`, or reports that another copy has it.
pub fn acquire(name: &str) -> anyhow::Result<Acquired> {
    let (lock, wake) = names(name);
    // SAFETY: plain Win32 object creation; handles are closed in Drop or right here.
    unsafe {
        let mutex = CreateMutexW(None, false, &lock)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(mutex);
            return Ok(Acquired::Running);
        }
        let event = match CreateEventW(None, false, false, &wake) {
            Ok(e) => e,
            Err(e) => {
                let _ = CloseHandle(mutex);
                return Err(e.into());
            }
        };
        Ok(Acquired::First(Instance {
            mutex: mutex.0 as isize,
            event: event.0 as isize,
        }))
    }
}

/// Asks the copy holding `name` to show itself.
pub fn wake_running(name: &str) -> anyhow::Result<()> {
    let (_, wake) = names(name);
    // SAFETY: the opened handle is closed before returning.
    unsafe {
        // We are the foreground process (the user just started us): let the running copy
        // bring its flyout to the front.
        let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(
            windows::Win32::UI::WindowsAndMessaging::ASFW_ANY,
        );
        let event = OpenEventW(EVENT_MODIFY_STATE, false, &wake)?;
        let result = SetEvent(event);
        let _ = CloseHandle(event);
        result?;
    }
    Ok(())
}

impl Instance {
    /// Calls `f` on a background thread each time another start calls `wake_running`.
    pub fn on_wake(&self, f: impl Fn() + Send + 'static) {
        let event = self.event;
        std::thread::spawn(move || {
            loop {
                // SAFETY: the event handle lives as long as the Instance, which lives for the app's
                // lifetime; if it is closed the wait fails and the thread ends.
                let r = unsafe { WaitForSingleObject(HANDLE(event as _), INFINITE) };
                if r.0 != 0 {
                    return;
                }
                f();
            }
        });
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: both handles were created by `acquire` and are closed once.
        unsafe {
            let _ = CloseHandle(HANDLE(self.event as _));
            let _ = CloseHandle(HANDLE(self.mutex as _));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn second_start_wakes_the_first() {
        let name = format!("SCL4NC4PC.Test.{}", std::process::id());
        let Acquired::First(first) = acquire(&name).unwrap() else {
            panic!("first start not first")
        };
        assert!(matches!(acquire(&name).unwrap(), Acquired::Running));

        let (tx, rx) = std::sync::mpsc::channel();
        first.on_wake(move || {
            let _ = tx.send(());
        });
        wake_running(&name).unwrap();
        rx.recv_timeout(Duration::from_secs(2))
            .expect("first copy was not woken");
    }
}
