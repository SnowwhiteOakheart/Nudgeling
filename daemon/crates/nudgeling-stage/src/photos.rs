//! When to press the button for a picture in the album.

/// So long it waits for the figure to be seen in full. Later the moment is over.
const PATIENCE_S: f32 = 6.0;

#[derive(Debug, Default)]
pub struct Photos {
    /// What for, and how long until then (s).
    due: Vec<(String, f32)>,
}

impl Photos {
    pub fn wants(&mut self, id: String, after_ms: u32) {
        self.due.retain(|(other, _)| *other != id);
        #[allow(clippy::cast_precision_loss)]
        let after = after_ms as f32 / 1000.0;
        self.due.push((id, after));
    }

    /// The pictures to take now.
    pub fn update(&mut self, delta: f32, shows: bool) -> Vec<String> {
        let mut now = Vec::new();
        self.due.retain_mut(|(id, left)| {
            *left -= delta;
            if *left <= 0.0 && shows {
                now.push(std::mem::take(id));
                return false;
            }
            *left > -PATIENCE_S
        });
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_the_moment_but_not_for_ever() {
        let mut p = Photos::default();
        p.wants("visit".into(), 1000);
        assert!(p.update(0.5, true).is_empty());
        assert_eq!(p.update(0.6, true), ["visit"]);
        assert!(p.update(9.0, true).is_empty(), "once");
        p.wants("caught".into(), 0);
        assert!(p.update(1.0, false).is_empty());
        assert!(p.update(PATIENCE_S, false).is_empty());
        assert!(p.update(1.0, true).is_empty(), "too late");
    }
}
