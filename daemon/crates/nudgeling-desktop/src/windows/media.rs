//! What plays right now, from the media controls of Windows. Every browser
//! and player reports there what the keyboard's media keys act on.

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Sessions,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackType;

use crate::Playing;

/// Waits for other programs: may block.
pub(super) fn playing() -> windows::core::Result<Option<Playing>> {
    let sessions = Sessions::RequestAsync()?.join()?;
    // The one the user used last comes first. There is none if it fails.
    if let Ok(current) = sessions.GetCurrentSession()
        && let Some(playing) = read(&current)
    {
        return Ok(Some(playing));
    }
    let all = sessions.GetSessions()?;
    for index in 0..all.Size()? {
        // One that has just gone is no reason to give up.
        if let Some(playing) = all.GetAt(index).ok().as_ref().and_then(read) {
            return Ok(Some(playing));
        }
    }
    Ok(None)
}

/// `None` if it is paused, gone or has no title.
fn read(session: &Session) -> Option<Playing> {
    let info = session.GetPlaybackInfo().ok()?;
    if info.PlaybackStatus().ok()? != Status::Playing {
        return None;
    }
    let is_video = info
        .PlaybackType()
        .and_then(|kind| kind.Value())
        .is_ok_and(|kind| kind == MediaPlaybackType::Video);
    let about = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let text = |text: windows::core::Result<windows::core::HSTRING>| {
        text.map(|t| t.to_string_lossy().trim().to_owned())
            .unwrap_or_default()
    };
    let title = text(about.Title());
    (!title.is_empty()).then(|| Playing {
        title,
        artist: text(about.Artist()),
        album: text(about.AlbumTitle()),
        app_id: text(session.SourceAppUserModelId()),
        is_video,
    })
}
