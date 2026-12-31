//! Only an optional diagnostic child may be interrupted. A pidfd cannot be
//! redirected to a later process through PID reuse.
use crate::{Error, Result};
use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
use std::os::fd::OwnedFd;
use std::process::Child;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

pub(crate) struct Deadline(OwnedFd);

impl Deadline {
    pub(crate) fn for_child(child: &mut Child) -> Result<Self> {
        match pidfd_open(Pid::from_child(child), PidfdFlags::empty()) {
            Ok(fd) => Ok(Self(fd)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(std::io::Error::from(e).into())
            }
        }
    }

    pub(crate) fn run<T>(self, limit: Duration, check: impl FnOnce() -> Result<T>) -> Result<T> {
        let (done, wait) = mpsc::channel::<()>();
        let watchdog = std::thread::spawn(move || {
            if wait.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
                let _ = pidfd_send_signal(self.0, Signal::KILL);
                true
            } else {
                false
            }
        });
        let result = check();
        drop(done);
        if watchdog
            .join()
            .map_err(|_| Error::Conflict("preflight watchdog failed".into()))?
        {
            return Err(Error::Conflict("runner preflight timed out".into()));
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preflight_timeout_stops_only_its_own_child() {
        let mut child = std::process::Command::new("/usr/bin/cat")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let _hold = child.stdin.take().unwrap();
        let deadline = Deadline::for_child(&mut child).unwrap();
        let err = deadline
            .run(Duration::from_millis(50), || Ok(child.wait()?))
            .unwrap_err();
        assert!(err.to_string().contains("preflight timed out"));
        assert!(!child.try_wait().unwrap().unwrap().success());
    }
}
