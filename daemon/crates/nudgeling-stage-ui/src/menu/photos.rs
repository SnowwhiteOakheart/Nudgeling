//! The pictures in the album. A thread fetches them from the disk.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};

enum Photo {
    Loading(Receiver<ColorImage>),
    Ready(TextureHandle),
    /// Nothing to be seen; nobody tries again until the page opens anew.
    Missing,
}

/// Kept as long as the album is open.
#[derive(Default)]
pub(super) struct Photos(HashMap<String, Photo>);

impl std::fmt::Debug for Photos {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

impl Photos {
    /// `None` until it is there.
    pub(super) fn get(&mut self, ctx: &Context, path: &str) -> Option<&TextureHandle> {
        if !self.0.contains_key(path) {
            self.0.insert(path.to_owned(), load(ctx, path));
        }
        let photo = self.0.get_mut(path)?;
        if let Photo::Loading(coming) = photo {
            match coming.try_recv() {
                Ok(picture) => {
                    let texture = ctx.load_texture("photo", picture, TextureOptions::LINEAR);
                    *photo = Photo::Ready(texture);
                }
                Err(TryRecvError::Disconnected) => *photo = Photo::Missing,
                Err(TryRecvError::Empty) => {}
            }
        }
        match photo {
            Photo::Ready(texture) => Some(texture),
            Photo::Loading(_) | Photo::Missing => None,
        }
    }

    /// Forgets those that are far from the open page.
    pub(super) fn keep_only(&mut self, is_near: impl Fn(&str) -> bool) {
        self.0.retain(|path, _| is_near(path));
    }

    /// The page is closed.
    pub(super) fn drop_all(&mut self) {
        self.0.clear();
    }
}

fn load(ctx: &Context, path: &str) -> Photo {
    let (send, coming) = channel();
    let (ctx, path) = (ctx.clone(), path.to_owned());
    let thread = std::thread::Builder::new().name("photo".into());
    let started = thread.spawn(move || {
        let picture = std::fs::read(path).ok();
        if let Some(picture) = picture.and_then(|p| image::load_from_memory(&p).ok()) {
            let picture = picture.to_rgb8();
            let size = [picture.width() as usize, picture.height() as usize];
            // Nobody waits any more if the page is closed.
            let _ = send.send(ColorImage::from_rgb(size, picture.as_raw()));
        }
        drop(send);
        ctx.request_repaint();
    });
    started.map_or(Photo::Missing, |_| Photo::Loading(coming))
}

/// The paper it is printed on.
pub(super) const PAPER: Color32 = Color32::from_rgb(250, 247, 240);
