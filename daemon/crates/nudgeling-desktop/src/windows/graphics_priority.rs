//! Who goes first on the graphics card.

use windows::Wdk::Graphics::Direct3D::{
    D3DKMT_SCHEDULINGPRIORITYCLASS_IDLE, D3DKMT_SCHEDULINGPRIORITYCLASS_NORMAL,
    D3DKMTSetProcessSchedulingPriorityClass,
};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_INFORMATION};

pub(crate) fn set_aside(process_id: u32, aside: bool) -> bool {
    let class = if aside {
        D3DKMT_SCHEDULINGPRIORITYCLASS_IDLE
    } else {
        D3DKMT_SCHEDULINGPRIORITYCLASS_NORMAL
    };
    // SAFETY: the handle is checked, used only here and closed once.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_SET_INFORMATION, false, process_id) else {
            return false;
        };
        let status = D3DKMTSetProcessSchedulingPriorityClass(process, class);
        let _ = CloseHandle(process);
        status.is_ok()
    }
}
