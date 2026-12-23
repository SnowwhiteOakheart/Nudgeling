//! Child processes that end with this process, however it ends.

use std::sync::OnceLock;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};
use windows::core::{Error, Result};

/// Never closed by us: Windows does that when this process is gone, and then
/// ends everything in the job.
struct Job(HANDLE);

// SAFETY: a job handle is a plain kernel handle, usable from any thread.
unsafe impl Send for Job {}
// SAFETY: as above; the kernel synchronizes access to the job.
unsafe impl Sync for Job {}

fn create() -> Result<Job> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let size = u32::try_from(size_of_val(&limits)).unwrap_or(0);
    // SAFETY: no attributes and no name; `limits` outlives the call and `size`
    // is its size.
    unsafe {
        let job = CreateJobObjectW(None, None)?;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size,
        )?;
        Ok(Job(job))
    }
}

/// Ends the process `process_id` when this process ends, even if that is a
/// crash or a hard kill. For children this program started itself.
///
/// # Errors
/// The process is gone or may not be controlled.
pub fn end_with_this_process(process_id: u32) -> Result<()> {
    static JOB: OnceLock<Option<Job>> = OnceLock::new();
    let Some(job) = JOB.get_or_init(|| create().ok()) else {
        return Err(Error::from_thread());
    };
    // SAFETY: the process handle is checked by `?` and closed exactly once.
    unsafe {
        let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, process_id)?;
        let assigned = AssignProcessToJobObject(job.0, process);
        let _ = CloseHandle(process);
        assigned
    }
}
