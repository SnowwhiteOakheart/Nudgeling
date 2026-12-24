//! Chance for small things (a kick, the next dance); not for secrets.

/// Xorshift.
#[derive(Debug, Clone)]
pub(crate) struct Rng(u64);

impl Default for Rng {
    fn default() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        Self::new(u64::from(nanos))
    }
}

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x2545_F491_4F6C_DD1D)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.max(1);
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn range(&mut self, from: f32, to: f32) -> f32 {
        let share = (self.next() >> 40) as f32 / (1u32 << 24) as f32;
        from + (to - from) * share
    }

    /// Index below `count`.
    pub(crate) fn pick(&mut self, count: usize) -> usize {
        usize::try_from(self.next() >> 33).unwrap_or(0) % count.max(1)
    }
}
