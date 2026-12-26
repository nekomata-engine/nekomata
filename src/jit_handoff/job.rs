//! Ties a child process to this one on Windows, where killing a process
//! leaves its children running: a program that kills `nekomata` (a
//! language server stopping a **check**) must stop the `nekomata-jit` it
//! handed the game to as well.

use std::io::{Error, Result};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Child;

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};

/// Ends its child when dropped. The system drops it when this process
/// ends, however it ends.
pub(super) struct EndsWithUs(OwnedHandle);

impl EndsWithUs {
    pub(super) fn tie(child: &Child) -> Result<Self> {
        // SAFETY: both arguments may be null: default security, no name.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(Error::last_os_error());
        }
        // SAFETY: a job handle just created, owned by nothing else.
        let job = Self(unsafe { OwnedHandle::from_raw_handle(handle) });
        job.set_limits(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)?;
        // SAFETY: both handles are open.
        let ok = unsafe { AssignProcessToJobObject(job.0.as_raw_handle(), child.as_raw_handle()) };
        if ok == 0 {
            return Err(Error::last_os_error());
        }
        Ok(job)
    }

    /// Lets go: what the child started and left running stays, as it
    /// would without the tie.
    pub(super) fn release(self) {
        let _ = self.set_limits(0);
    }

    fn set_limits(&self, flags: u32) -> Result<()> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = flags;
        // SAFETY: the handle is open, and the pointer and size are those
        // of the structure this information class takes.
        let ok = unsafe {
            SetInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
        };
        if ok == 0 {
            return Err(Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// A child that runs for about a minute.
    fn long_child() -> Child {
        Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    }

    #[test]
    fn a_tied_child_ends_when_the_tie_is_dropped() {
        let mut child = long_child();
        drop(EndsWithUs::tie(&child).unwrap());
        let started = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if started.elapsed() > Duration::from_secs(20) {
                child.kill().unwrap();
                panic!("the child still runs");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_released_child_keeps_running() {
        let mut child = long_child();
        EndsWithUs::tie(&child).unwrap().release();
        std::thread::sleep(Duration::from_millis(300));
        assert!(child.try_wait().unwrap().is_none());
        child.kill().unwrap();
        child.wait().unwrap();
    }
}
