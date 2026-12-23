//! Webcam through `MediaCapture`. It is loaded when it is used, so the program
//! also starts on Windows editions without media features.

use std::time::Duration;

use windows::Devices::Enumeration::{DeviceClass, DeviceInformation, DeviceInformationCollection};
use windows::Graphics::Imaging::{
    BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
    ExifOrientationMode,
};
use windows::Media::Capture::{
    MediaCapture, MediaCaptureInitializationSettings, StreamingCaptureMode,
};
use windows::Media::MediaProperties::ImageEncodingProperties;
use windows::Win32::Foundation::E_ACCESSDENIED;

use crate::Picture;
use crate::camera::CameraError;

/// Until the camera has found the right exposure.
const WARM_UP: Duration = Duration::from_millis(900);

/// Closes the camera, whatever happens.
struct Open(MediaCapture);

impl Drop for Open {
    fn drop(&mut self) {
        if let Err(err) = self.0.Close() {
            tracing::warn!(%err, "the camera does not close");
        }
    }
}

fn cameras() -> windows::core::Result<DeviceInformationCollection> {
    DeviceInformation::FindAllAsyncDeviceClass(DeviceClass::VideoCapture)?.join()
}

pub(crate) fn is_there() -> bool {
    cameras().and_then(|found| found.Size()).unwrap_or(0) > 0
}

pub(crate) fn take_picture() -> Result<Picture, CameraError> {
    if !is_there() {
        return Err(CameraError::NoCamera);
    }
    match capture() {
        Ok(Some(picture)) => Ok(picture),
        Ok(None) => Err(CameraError::Failed("unreadable picture".into())),
        Err(err) if err.code() == E_ACCESSDENIED => Err(CameraError::NotAllowed),
        Err(err) => Err(CameraError::Failed(err.to_string())),
    }
}

fn capture() -> windows::core::Result<Option<Picture>> {
    let settings = MediaCaptureInitializationSettings::new()?;
    settings.SetVideoDeviceId(&cameras()?.GetAt(0)?.Id()?)?;
    // Else it opens the microphone too.
    settings.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
    let camera = Open(MediaCapture::new()?);
    camera.0.InitializeWithSettingsAsync(&settings)?.join()?;
    let shutter = camera
        .0
        .PrepareLowLagPhotoCaptureAsync(&ImageEncodingProperties::CreateJpeg()?)?
        .join()?;
    std::thread::sleep(WARM_UP);
    let photo = shutter.CaptureAsync()?.join()?.Frame()?;
    shutter.FinishAsync()?.join()?;
    drop(camera);

    let decoder = BitmapDecoder::CreateAsync(&photo)?.join()?;
    let pixels = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &BitmapTransform::new()?,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    let size = |side: u32| i32::try_from(side).unwrap_or(0);
    Ok(Picture::from_bgrx(
        &pixels,
        size(decoder.OrientedPixelWidth()?),
        size(decoder.OrientedPixelHeight()?),
    ))
}
