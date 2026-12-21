use crate::Error;
use std::{
    io,
    path::Path,
    process::{Output, Stdio},
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    process::{Child, Command},
};
use tokio_util::sync::CancellationToken;

pub fn command(path: &Path) -> Command {
    let mut command = Command::new(path);
    command.stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000); // create_no_window
    command
}

pub fn spawn(command: &mut Command) -> Result<(Child, ProcessTree), Error> {
    #[cfg(target_os = "linux")]
    linux::prepare(command);
    let mut child = command
        .spawn()
        .map_err(|e| Error::io(e, "missingTool", "Could not start FFmpeg or FFprobe."))?;
    let tree = ProcessTree::attach(&child).map_err(|e| {
        let _ = child.start_kill();
        Error::io(e, "process", "Could not manage the video process.")
    })?;
    Ok((child, tree))
}

pub async fn capture(command: &mut Command, cancel: &CancellationToken) -> Result<Output, Error> {
    let (mut child, tree) = spawn(command.stdout(Stdio::piped()).stderr(Stdio::piped()))?;
    let mut stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    let read_output = async {
        let mut stdout_bytes = Vec::new();
        let mut stderr_bytes = Vec::new();
        // Keep the leader's PID reserved until its group has closed both pipes.
        tokio::try_join!(
            stdout.read_to_end(&mut stdout_bytes),
            stderr.read_to_end(&mut stderr_bytes),
        )?;
        Ok::<_, io::Error>(Output {
            status: child.wait().await?,
            stdout: stdout_bytes,
            stderr: stderr_bytes,
        })
    };
    let result = tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(Error::cancelled()),
        result = tokio::time::timeout(Duration::from_secs(30), read_output) => {
            match result {
                Ok(result) => result.map_err(|e| Error::io(e, "process", "Could not read the video process.")),
                Err(e) => Err(Error::new("probeTimeout", "The video took too long to inspect.", e)),
            }
        }
    };
    if result.is_err() {
        drop(tree);
        let _ = child.kill().await;
    } else {
        tree.close();
    }
    result
}

#[cfg(target_os = "linux")]
use linux::ProcessTree;

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::ffi::{c_int, c_ulong};

    const PR_SET_PDEATHSIG: c_int = 1;
    const SIGKILL: c_int = 9;
    unsafe extern "C" {
        fn prctl(option: c_int, ...) -> c_int;
        fn getppid() -> c_int;
        fn kill(pid: c_int, signal: c_int) -> c_int;
    }

    pub(super) fn prepare(command: &mut Command) {
        let parent = std::process::id();
        command.process_group(0);
        // SAFETY: only non-allocating system calls run between fork and exec.
        // Recheck the parent in case the app exited before the signal was armed.
        unsafe {
            command.pre_exec(move || {
                if prctl(
                    PR_SET_PDEATHSIG,
                    SIGKILL as c_ulong,
                    0 as c_ulong,
                    0 as c_ulong,
                    0 as c_ulong,
                ) == -1
                {
                    return Err(io::Error::last_os_error());
                }
                if getppid() as u32 != parent {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                Ok(())
            });
        }
    }

    pub struct ProcessTree(Option<c_int>);

    impl ProcessTree {
        pub(super) fn attach(child: &Child) -> io::Result<Self> {
            let pid = child
                .id()
                .filter(|&pid| pid > 1)
                .ok_or_else(|| io::Error::other("process ID unavailable"))?;
            Ok(Self(Some(pid as c_int)))
        }

        pub fn close(mut self) {
            self.0 = None;
        }
    }

    impl Drop for ProcessTree {
        fn drop(&mut self) {
            if let Some(pid) = self.0 {
                // SAFETY: the negative ID targets only the new process group
                // created above, including children of a custom FFmpeg wrapper.
                unsafe {
                    kill(-pid, SIGKILL);
                }
            }
        }
    }

    #[tokio::test]
    async fn cancellation_closes_pipes_inherited_by_wrapper_children() {
        let mut wrapper = command(Path::new("/bin/sh"));
        wrapper
            .args(["-c", "sleep 30 & echo ready; wait"])
            .stdout(Stdio::piped());
        let (mut child, tree) = spawn(&mut wrapper).unwrap();
        let mut pipe = child.stdout.take().unwrap();
        let mut ready = [0; 6];
        pipe.read_exact(&mut ready).await.unwrap();
        assert_eq!(&ready, b"ready\n");
        drop(tree);
        let mut output = Vec::new();
        tokio::time::timeout(Duration::from_secs(3), pipe.read_to_end(&mut output))
            .await
            .expect("wrapper child still holds the pipe")
            .unwrap();
        assert!(!child.wait().await.unwrap().success());
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub struct ProcessTree;

#[cfg(not(any(windows, target_os = "linux")))]
impl ProcessTree {
    fn attach(_: &Child) -> io::Result<Self> {
        Ok(Self)
    }

    pub fn close(self) {}
}

// the job handle is owned here and can be closed from any thread
#[cfg(windows)]
pub struct ProcessTree(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
unsafe impl Send for ProcessTree {}

#[cfg(windows)]
impl ProcessTree {
    fn attach(child: &Child) -> io::Result<Self> {
        use std::mem::{size_of, zeroed};
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        unsafe {
            let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            let tree = Self(raw);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                raw,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
                || AssignProcessToJobObject(
                    raw,
                    child
                        .raw_handle()
                        .ok_or_else(|| io::Error::other("process handle unavailable"))?,
                ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(tree)
        }
    }

    pub fn close(self) {}
}

#[cfg(windows)]
impl Drop for ProcessTree {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}
