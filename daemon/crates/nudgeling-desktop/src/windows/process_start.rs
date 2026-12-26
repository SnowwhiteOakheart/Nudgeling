//! When a process started: a number of a process is used again once it is over,
//! together with this it is not.

use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// In units of 100 ns, by the clock of the system.
pub(crate) fn process_started(process_id: u32) -> windows::core::Result<u64> {
    let mut times = [FILETIME::default(); 4];
    let [created, ended, kernel, user] = &mut times;
    // SAFETY: the handle is checked, used only here and closed once; the
    // pointers are to locals.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id)?;
        let read = GetProcessTimes(process, created, ended, kernel, user);
        let _ = CloseHandle(process);
        read?;
    }
    Ok(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_the_same_as_long_as_it_runs() {
        let own = process_started(std::process::id()).expect("own process");
        assert!(own > 0);
        assert_eq!(process_started(std::process::id()).ok(), Some(own));
        assert!(process_started(u32::MAX - 2).is_err());
    }
}
