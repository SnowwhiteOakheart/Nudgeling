//! Webcam through V4L2. The device is only open while the picture is taken,
//! and no sound is recorded: a video node has none.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use linuxvideo::format::{PixFormat, PixelFormat};
use linuxvideo::stream::ReadStream;
use linuxvideo::{BufType, CapabilityFlags, Device};

use crate::Picture;
use crate::camera::CameraError;

/// Until the camera has found the right exposure.
const WARM_UP: Duration = Duration::from_millis(900);
/// Less than the patience of the caller, so that the device is closed again.
const NO_FRAME: Duration = Duration::from_secs(8);
/// What is asked for; the driver takes the nearest it can.
const SIZE: (u32, u32) = (1280, 720);
/// Compressed first: over USB it comes in larger sizes.
const FORMATS: [PixelFormat; 3] = [PixelFormat::MJPG, PixelFormat::JPEG, PixelFormat::YUYV];

pub(crate) fn is_there() -> bool {
    first_camera(Path::new("/dev")).map_or_else(
        // One that may not be opened is there; taking a picture says why not.
        |err| !matches!(err, CameraError::NoCamera),
        |_| true,
    )
}

pub(crate) fn take_picture() -> Result<Picture, CameraError> {
    let (device, path) = first_camera(Path::new("/dev"))?;
    capture(device, &path)
}

/// `/dev/video0`, `/dev/video1` and so on, in this order.
fn video_nodes(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let number = name.to_str()?.strip_prefix("video")?.parse().ok()?;
            Some((number, entry.path()))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, path)| path).collect()
}

/// The first node that delivers pictures. A camera has further nodes for other
/// data, and some devices only convert video.
fn first_camera(folder: &Path) -> Result<(Device, PathBuf), CameraError> {
    let mut problem = CameraError::NoCamera;
    for path in video_nodes(folder) {
        match Device::open(&path).and_then(|d| Ok((d.capabilities()?.device_capabilities(), d))) {
            Ok((abilities, device))
                if abilities
                    .contains(CapabilityFlags::VIDEO_CAPTURE | CapabilityFlags::STREAMING) =>
            {
                return Ok((device, path));
            }
            Ok(_) => tracing::debug!(path = %path.display(), "not a camera"),
            Err(err) => {
                tracing::debug!(path = %path.display(), %err, "cannot be opened");
                // Missing rights say more than a node that is something else.
                if problem != CameraError::NotAllowed {
                    problem = reason(&err);
                }
            }
        }
    }
    Err(problem)
}

/// What an error of the system means for the user.
fn reason(err: &io::Error) -> CameraError {
    use rustix::io::Errno;
    if err.kind() == io::ErrorKind::PermissionDenied {
        return CameraError::NotAllowed;
    }
    match err.raw_os_error().map(Errno::from_raw_os_error) {
        Some(Errno::BUSY) => CameraError::NoAnswer,
        // Unplugged, or a node that is not a camera after all.
        Some(Errno::NODEV | Errno::NXIO | Errno::NOTTY | Errno::NOENT) => CameraError::NoCamera,
        _ => CameraError::Failed(err.to_string()),
    }
}

/// Which of [`FORMATS`] the device offers, best first.
fn offered(device: &Device) -> Result<Vec<PixelFormat>, CameraError> {
    let mut found = Vec::new();
    for format in device.formats(BufType::VIDEO_CAPTURE) {
        found.push(format.map_err(|e| reason(&e))?.pixel_format());
    }
    let ours: Vec<_> = FORMATS.into_iter().filter(|f| found.contains(f)).collect();
    if ours.is_empty() {
        return Err(CameraError::Failed(
            "the camera delivers neither MJPEG nor YUYV".into(),
        ));
    }
    Ok(ours)
}

fn capture(device: Device, path: &Path) -> Result<Picture, CameraError> {
    let wanted = offered(&device)?[0];
    let device = device
        .video_capture(PixFormat::new(SIZE.0, SIZE.1, wanted))
        .map_err(|e| reason(&e))?;
    let format = device.format();
    let (got, width, height, stride) = (
        format.pixel_format(),
        format.width(),
        format.height(),
        format.bytes_per_line(),
    );
    if !FORMATS.contains(&got) {
        return Err(CameraError::Failed(format!(
            "unusual picture format {got:?}"
        )));
    }
    tracing::debug!(path = %path.display(), format = ?got, width, height, "camera opened");
    let mut stream = device.into_stream().map_err(|e| reason(&e))?;
    let frame = frame_after(&mut stream, WARM_UP, NO_FRAME)?;
    // Closes the camera before the picture is worked on.
    drop(stream);
    let picture = if got == PixelFormat::YUYV {
        from_yuyv(&frame, width, height, stride)
    } else {
        from_jpeg(&frame)
    };
    picture.ok_or_else(|| CameraError::Failed("unreadable picture".into()))
}

/// The first good frame after `warm_up`.
fn frame_after(
    stream: &mut ReadStream,
    warm_up: Duration,
    patience: Duration,
) -> Result<Vec<u8>, CameraError> {
    let start = Instant::now();
    loop {
        if start.elapsed() > patience {
            return Err(CameraError::NoAnswer);
        }
        // Asked first, because taking a frame waits without an end.
        if stream.will_block().map_err(|e| reason(&e))? {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        let late = start.elapsed() >= warm_up;
        let frame = stream
            .dequeue(|buffer| {
                Ok((late && !buffer.is_error() && !buffer.is_empty()).then(|| buffer.to_vec()))
            })
            .map_err(|e| reason(&e))?;
        if let Some(frame) = frame {
            return Ok(frame);
        }
    }
}

/// MJPEG frames often lack their Huffman tables; the decoder knows the usual
/// ones.
fn from_jpeg(data: &[u8]) -> Option<Picture> {
    let decoded = image::load_from_memory_with_format(data, image::ImageFormat::Jpeg)
        .map_err(|err| tracing::warn!(%err, "the camera's picture does not decode"))
        .ok()?
        .into_rgb8();
    Some(Picture {
        width: decoded.width(),
        height: decoded.height(),
        rgb: decoded.into_raw(),
    })
}

/// Two pixels in four bytes (Y, U, Y, V), BT.601 with the small range that
/// webcams use. `stride` is the length of a row in bytes, `0` if tightly packed.
fn from_yuyv(data: &[u8], width: u32, height: u32, stride: u32) -> Option<Picture> {
    let size = |v: u32| usize::try_from(v).ok().filter(|&v| v > 0 && v <= 16_384);
    let (columns, rows) = (size(width)?, size(height)?);
    let used = columns.checked_mul(2)?;
    let stride = usize::try_from(stride).ok()?.max(used);
    if columns % 2 != 0 || data.len() < stride.checked_mul(rows - 1)?.checked_add(used)? {
        return None;
    }
    let mut rgb = Vec::with_capacity(columns.checked_mul(rows)?.checked_mul(3)?);
    for row in data.chunks(stride).take(rows) {
        for &[y0, u, y1, v] in row.get(..used)?.as_chunks::<4>().0 {
            let (d, e) = (i32::from(u) - 128, i32::from(v) - 128);
            for y in [y0, y1] {
                let c = 298 * (i32::from(y) - 16) + 128;
                let channel = |v: i32| u8::try_from((v >> 8).clamp(0, 255)).unwrap_or(u8::MAX);
                rgb.extend([
                    channel(c + 409 * e),
                    channel(c - 100 * d - 208 * e),
                    channel(c + 516 * d),
                ]);
            }
        }
    }
    Some(Picture { width, height, rgb })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_yuyv() {
        // Black and white, then red; two bytes of padding after each row.
        let data = [
            16, 128, 235, 128, 0, 0, //
            81, 90, 81, 240, 0, 0,
        ];
        let picture = from_yuyv(&data, 2, 2, 6).expect("picture");
        assert_eq!(picture.rgb[..6], [0, 0, 0, 255, 255, 255]);
        assert_eq!(picture.rgb[6..9], [255, 0, 0]);
        assert_eq!(from_yuyv(&data[..7], 2, 2, 6), None);
        assert_eq!(from_yuyv(&data, 3, 1, 0), None);
        assert_eq!(from_yuyv(&data, 0, 0, 0), None);
    }

    /// The JPEG without its Huffman tables, as MJPEG cameras send it.
    fn without_tables(jpeg: &[u8]) -> Vec<u8> {
        let mut out = jpeg[..2].to_vec();
        let mut at = 2;
        loop {
            let marker = jpeg[at + 1];
            // The picture data follows the start of scan, keep all of it.
            if marker == 0xDA {
                out.extend_from_slice(&jpeg[at..]);
                return out;
            }
            let length = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]])) + 2;
            if marker != 0xC4 {
                out.extend_from_slice(&jpeg[at..at + length]);
            }
            at += length;
        }
    }

    #[test]
    fn reads_motion_jpeg_without_tables() {
        let pixels = image::RgbImage::from_fn(64, 48, |x, _| {
            image::Rgb(if x < 32 { [200, 30, 30] } else { [30, 30, 200] })
        });
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
            .encode_image(&pixels)
            .expect("encodes");
        let stripped = without_tables(&jpeg);
        assert!(stripped.len() < jpeg.len(), "there were no tables");
        let picture = from_jpeg(&stripped).expect("decodes");
        assert_eq!((picture.width, picture.height), (64, 48));
        assert_eq!(picture.rgb, from_jpeg(&jpeg).expect("whole").rgb);
        assert_eq!(from_jpeg(b"nothing"), None);
    }

    #[test]
    fn says_what_is_wrong() {
        let folder = std::env::temp_dir().join(format!("nudgeling-camera-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        assert_eq!(
            first_camera(&folder).map(drop),
            Err(CameraError::NoCamera),
            "no node at all"
        );
        // A plain file answers no V4L2 request.
        std::fs::write(folder.join("video0"), "").expect("file");
        std::fs::write(folder.join("videos"), "").expect("file");
        assert_eq!(video_nodes(&folder), [folder.join("video0")]);
        assert_eq!(first_camera(&folder).map(drop), Err(CameraError::NoCamera));
        let _ = std::fs::remove_dir_all(&folder);

        let os = |errno: rustix::io::Errno| io::Error::from_raw_os_error(errno.raw_os_error());
        assert_eq!(
            reason(&os(rustix::io::Errno::ACCESS)),
            CameraError::NotAllowed
        );
        assert_eq!(reason(&os(rustix::io::Errno::BUSY)), CameraError::NoAnswer);
        assert_eq!(reason(&os(rustix::io::Errno::NODEV)), CameraError::NoCamera);
        assert!(matches!(
            reason(&os(rustix::io::Errno::IO)),
            CameraError::Failed(_)
        ));
    }
}
