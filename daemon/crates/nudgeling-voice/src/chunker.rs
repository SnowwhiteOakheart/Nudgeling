//! Turns a streamed LLM reply into speakable sentence chunks, so TTS can
//! start while the model is still writing.

/// German/English abbreviations that end with a dot but not a sentence.
const ABBREVIATIONS: &[&str] = &[
    "z.b", "d.h", "u.a", "usw", "bzw", "ca", "dr", "nr", "vgl", "evtl", "ggf", "inkl", "etc", "mr",
    "mrs", "ms", "e.g", "i.e", "vs", "st", "prof", "z.t", "o.ä",
];

/// Splits streamed text at sentence ends.
#[derive(Debug, Clone)]
pub struct SentenceChunker {
    buffer: String,
    /// Shorter pieces are merged with the next sentence ("Ja." "Klar.").
    min_chars: usize,
    /// Longer pieces are split at a comma/semicolon.
    max_chars: usize,
    /// The first chunk may already end at a comma or dash once it has this
    /// many characters (0 = off): speech starts sooner, the rest follows
    /// while the first clip plays.
    eager_first_chars: usize,
    emitted: usize,
}

impl Default for SentenceChunker {
    fn default() -> Self {
        Self::new(12, 160).with_eager_first(24)
    }
}

impl SentenceChunker {
    /// Creates a chunker.
    #[must_use]
    pub const fn new(min_chars: usize, max_chars: usize) -> Self {
        Self {
            buffer: String::new(),
            min_chars,
            max_chars,
            eager_first_chars: 0,
            emitted: 0,
        }
    }

    /// Lets the first chunk end at a comma/dash after `chars` characters.
    #[must_use]
    pub const fn with_eager_first(mut self, chars: usize) -> Self {
        self.eager_first_chars = chars;
        self
    }

    /// Feeds a text delta; returns completed chunks.
    pub fn push(&mut self, delta: &str) -> Vec<String> {
        self.buffer.push_str(delta);
        let mut out = Vec::new();
        while let Some(end) = self.find_split() {
            let chunk: String = self.buffer.drain(..end).collect();
            let chunk = chunk.trim().to_owned();
            if !chunk.is_empty() {
                self.emitted += 1;
                out.push(chunk);
            }
        }
        out
    }

    /// Flushes the remainder at the end of the reply.
    pub fn finish(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.buffer);
        let rest = rest.trim();
        (!rest.is_empty()).then(|| rest.to_owned())
    }

    /// Byte index after which to cut, if a sentence end is complete.
    fn find_split(&self) -> Option<usize> {
        let chars: Vec<(usize, char)> = self.buffer.char_indices().collect();
        let eager = self.emitted == 0 && self.eager_first_chars > 0;
        for (i, &(byte, c)) in chars.iter().enumerate() {
            let next = chars.get(i + 1).map(|&(_, n)| n);
            let is_end = match c {
                '\n' => true,
                '!' | '?' | '…' => next.is_some_and(char::is_whitespace),
                '.' => next.is_some_and(char::is_whitespace) && !self.is_abbreviation(byte),
                ',' | ';' | '–' | '—' if eager => {
                    next.is_some_and(char::is_whitespace) && i >= self.eager_first_chars
                }
                _ => false,
            };
            let cut = byte + c.len_utf8();
            if is_end && self.buffer[..cut].trim().chars().count() >= self.min_chars {
                return Some(cut);
            }
        }
        // Very long sentence without an end yet: cut at the last comma.
        if self.buffer.chars().count() > self.max_chars {
            if let Some(pos) = self.buffer.rfind([',', ';', ':']) {
                if self.buffer[..pos].chars().count() >= self.min_chars {
                    return Some(pos + 1);
                }
            }
        }
        None
    }

    fn is_abbreviation(&self, dot: usize) -> bool {
        let before = &self.buffer[..dot];
        let word: String = before
            .chars()
            .rev()
            .take_while(|c| c.is_alphanumeric() || *c == '.')
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let lower = word.to_lowercase();
        // Numbers ("3.5", "1. Platz") are not sentence ends.
        if lower.chars().last().is_some_and(|c| c.is_ascii_digit()) {
            return true;
        }
        ABBREVIATIONS.contains(&lower.trim_end_matches('.'))
    }
}

/// Prepares a chunk for TTS: drops markdown, emojis and stage directions
/// (`*lacht*`), collapses whitespace. Returns `None` if nothing speakable is left.
#[must_use]
pub fn speakable(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut in_action = false;
    for c in text.chars() {
        match c {
            '*' => in_action = !in_action,
            _ if in_action => {}
            '_' | '#' | '`' | '~' | '>' => {}
            // Emojis and pictographs (supplementary planes, symbols block).
            c if (c as u32) >= 0x1F000 || ('\u{2600}'..='\u{27BF}').contains(&c) => {}
            '\u{FE0F}' | '\u{200D}' => {}
            c => out.push(c),
        }
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .chars()
        .any(char::is_alphanumeric)
        .then_some(collapsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(parts: &[&str]) -> Vec<String> {
        run_with(SentenceChunker::default(), parts)
    }

    fn run_with(mut chunker: SentenceChunker, parts: &[&str]) -> Vec<String> {
        let mut out: Vec<String> = parts.iter().flat_map(|p| chunker.push(p)).collect();
        out.extend(chunker.finish());
        out
    }

    #[test]
    fn splits_streamed_sentences() {
        assert_eq!(
            run(&[
                "Hallo! Ich bin Nu",
                "dgeling. Soll ich das ",
                "Fenster schieben?"
            ]),
            vec![
                "Hallo! Ich bin Nudgeling.",
                "Soll ich das Fenster schieben?"
            ]
        );
    }

    #[test]
    fn first_chunk_may_end_at_a_comma() {
        assert_eq!(
            run(&[
                "Hey! Mir geht's super gut, ich habe gerade Fenster geschoben, willst du mitmachen?"
            ]),
            vec![
                "Hey! Mir geht's super gut,",
                "ich habe gerade Fenster geschoben, willst du mitmachen?"
            ]
        );
    }

    #[test]
    fn keeps_abbreviations_and_numbers() {
        assert_eq!(
            run_with(
                SentenceChunker::new(12, 160),
                &["Das sind z.B. 3.5 Prozent, ca. viel. Danach geht es weiter."]
            ),
            vec![
                "Das sind z.B. 3.5 Prozent, ca. viel.",
                "Danach geht es weiter."
            ]
        );
    }

    #[test]
    fn short_sentences_merge() {
        assert_eq!(
            run(&["Ja. Klar doch, mach ich gern."]),
            vec!["Ja. Klar doch, mach ich gern."]
        );
    }

    #[test]
    fn long_run_on_sentence_is_cut_at_comma() {
        let long = format!("{}, und dann noch mehr", "wort ".repeat(40));
        let chunks = run(&[&long]);
        assert!(chunks.len() >= 2, "{chunks:?}");
    }

    #[test]
    fn speakable_strips_actions_and_emojis() {
        assert_eq!(
            speakable("*grinst* Na klar! 😄 **Gern**").as_deref(),
            Some("Na klar! Gern")
        );
        assert_eq!(speakable("*winkt* 👋"), None);
    }
}
