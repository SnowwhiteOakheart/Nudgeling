//! Battery, processors and the loudness of the speakers.

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::GetSystemTimes;

use super::icons::Com;
use crate::{Power, ProcessorTime};

/// "No battery" and "unknown".
const NO_BATTERY: u8 = 128;
const UNKNOWN: u8 = 255;

pub(super) fn power() -> windows::core::Result<Option<Power>> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` outlives the call.
    unsafe { GetSystemPowerStatus(&raw mut status) }?;
    let has_battery = status.BatteryFlag != UNKNOWN && status.BatteryFlag & NO_BATTERY == 0;
    if !has_battery || status.BatteryLifePercent == UNKNOWN {
        return Ok(None);
    }
    Ok(Some(Power {
        percent: status.BatteryLifePercent.min(100),
        is_plugged_in: status.ACLineStatus == 1,
    }))
}

pub(super) fn processor_time() -> windows::core::Result<ProcessorTime> {
    let (mut idle, mut kernel, mut user) = <(FILETIME, FILETIME, FILETIME)>::default();
    // SAFETY: all three outlive the call.
    unsafe {
        GetSystemTimes(
            Some(&raw mut idle),
            Some(&raw mut kernel),
            Some(&raw mut user),
        )
    }?;
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    // The time of the kernel includes the idle time.
    let total = ticks(kernel) + ticks(user);
    Ok(ProcessorTime {
        busy: total.saturating_sub(ticks(idle)),
        total,
    })
}

/// The loudest channel of the default output right now.
pub(super) fn output_level() -> windows::core::Result<f32> {
    let _com = Com::start();
    // SAFETY: COM is started on this thread and ends after the objects, which
    // are dropped at the end of the block.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let meter: IAudioMeterInformation = device.Activate(CLSCTX_ALL, None)?;
        meter.GetPeakValue()
    }
}
