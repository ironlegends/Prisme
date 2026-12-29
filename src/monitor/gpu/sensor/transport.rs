//! Échanges bornés avec le processus enfant qui lit le GPU.
use super::*;
use std::{
    fs::OpenOptions,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    process::{Child, Command, Stdio},
    ptr::null,
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread::JoinHandle,
};
use windows_sys::Win32::{
    Foundation::WAIT_OBJECT_0,
    Storage::FileSystem::FILE_SHARE_READ,
    System::{
        JobObjects::*,
        Threading::{CREATE_NO_WINDOW, WaitForSingleObject},
    },
};

pub(super) struct Sensor(Option<Link>);

impl Sensor {
    pub(super) fn open() -> io::Result<Self> {
        let deadline = Instant::now() + Duration::from_secs(3);
        let exe = std::env::current_exe()?.canonicalize()?;
        // No user path, argument, shell or PATH lookup. Keep the image open
        // without write/delete sharing while spawning it.
        let _image = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&exe)?;
        let child = Command::new(exe)
            .arg(WORKER)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        Link::connect(child, |p| p.stdout.take(), deadline).map(|link| Self(Some(link)))
    }

    pub(super) fn pid(&self) -> u32 {
        self.0.as_ref().unwrap().child.id()
    }

    pub(super) fn sample(&mut self) -> io::Result<Reading> {
        self.sample_with_budget(Duration::from_millis(500))
    }

    pub(super) fn sample_with_budget(&mut self, budget: Duration) -> io::Result<Reading> {
        let result = self
            .0
            .as_mut()
            .ok_or(io::ErrorKind::BrokenPipe.into())
            .and_then(|link| link.exchange(SAMPLE, Instant::now() + budget))
            .and_then(|frame| decode(frame).ok_or_else(invalid));
        if result.is_err() {
            self.close()?;
        }
        result
    }

    pub(super) fn close(&mut self) -> io::Result<()> {
        self.0.take().map_or(Ok(()), |mut link| link.reap())
    }
}

pub(super) struct Link {
    child: Child,
    job: Option<OwnedHandle>,
    frames: Option<Receiver<Frame>>,
    reader: Option<JoinHandle<()>>,
    closed: bool,
}

impl Link {
    pub(super) fn connect<R: Read + Send + 'static>(
        child: Child,
        pipe: impl FnOnce(&mut Child) -> Option<R>,
        deadline: Instant,
    ) -> io::Result<Self> {
        let mut link = Self {
            child,
            job: None,
            frames: None,
            reader: None,
            closed: false,
        };
        let start = (|| {
            link.job = Some(job_for(&link.child)?);
            let mut output = pipe(&mut link.child).ok_or_else(invalid)?;
            let (send, frames) = mpsc::sync_channel(1);
            link.frames = Some(frames);
            link.reader = Some(thread::Builder::new().spawn(move || {
                let mut frame = READY;
                while output.read_exact(&mut frame).is_ok() && send.send(frame).is_ok() {}
            })?);
            if link.exchange(HELLO, deadline)? != READY {
                return Err(invalid());
            }
            Ok(())
        })();
        if let Err(e) = start {
            link.reap()?;
            return Err(e);
        }
        Ok(link)
    }

    fn exchange(&mut self, op: u8, deadline: Instant) -> io::Result<Frame> {
        if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        // One byte and only one outstanding request. The previous request
        // was fully read by the peer before its response.
        self.child
            .stdin
            .as_mut()
            .ok_or_else(invalid)?
            .write_all(&[op])?;
        let result = self
            .frames
            .as_ref()
            .unwrap()
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|e| match e {
                RecvTimeoutError::Timeout => io::ErrorKind::TimedOut.into(),
                RecvTimeoutError::Disconnected => io::ErrorKind::UnexpectedEof.into(),
            });
        if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        result
    }
    fn reap(&mut self) -> io::Result<()> {
        if std::mem::replace(&mut self.closed, true) {
            return Ok(());
        }
        drop(self.frames.take());
        drop(self.child.stdin.take());
        let exited = wait(&self.child, 80);
        if !exited {
            let _ = self.child.kill();
        }
        drop(self.job.take());
        let deadline = Instant::now() + Duration::from_millis(250);
        let left = || {
            deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as u32
        };
        let child_done = exited || wait(&self.child, left());
        let reader_done = self
            .reader
            .take()
            .is_none_or(|thread| wait(&thread, left()));
        if child_done && reader_done {
            Ok(())
        } else {
            Err(io::Error::other(
                "NVML sensor cleanup not confirmed; kernel I/O may still be pending",
            ))
        }
    }
}

fn wait(handle: &impl AsRawHandle, ms: u32) -> bool {
    // SAFETY: process/thread handle borrowed from its live owner.
    (unsafe { WaitForSingleObject(handle.as_raw_handle(), ms) }) == WAIT_OBJECT_0
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.reap();
    }
}

fn job_for(child: &Child) -> io::Result<OwnedHandle> {
    // SAFETY: unnamed, non-inherited job; kernel calls use valid local handles.
    unsafe {
        let raw = CreateJobObjectW(null(), null());
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(raw);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        ) == 0
            || AssignProcessToJobObject(raw, child.as_raw_handle()) == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }
}

#[cfg(test)]
pub(super) fn test_sensor(link: Link) -> Sensor {
    Sensor(Some(link))
}

#[test]
fn blocked_reader_does_not_hold_up_cleanup() {
    let (child, exited) = super::tests::peer("ok");
    let mut link = Link::connect(
        child,
        |p| p.stderr.take(),
        Instant::now() + Duration::from_secs(3),
    )
    .unwrap();
    let (unblock, stall) = mpsc::channel::<()>();
    let (done, joined) = mpsc::channel();
    let reader = link.reader.take().unwrap();
    link.reader = Some(thread::spawn(move || {
        let _ = stall.recv();
        let _ = reader.join();
        let _ = done.send(());
    }));
    let at = Instant::now();
    let outcome = link.reap();
    let spent = at.elapsed();
    drop(unblock);
    joined.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(spent < Duration::from_secs(2), "{spent:?}");
    assert!(
        outcome
            .unwrap_err()
            .to_string()
            .contains("cleanup not confirmed")
    );
    assert!(wait(&exited, 0));
}
