//! Turns a streamed LLM reply into speakable sentence chunks, so TTS can
//! start while the model is still writing.

/// German/English abbreviations that end with a dot but not a sentence.
const ABBREVIATIONS: &[&str] = &[
    "z.b", "d.h", "u.a", "usw", "bzw", "ca", "dr", "nr", "vgl", "evtl", "ggf", "inkl", "etc", "mr",
    "mrs", "ms", "e.g", "i.e", "vs", "st", "prof", "z.t", "o.ä",
];

/// A Chinese, Japanese or Korean character says about as much as two letters.
const fn weight(c: char) -> usize {
    if c >= '\u{1100}' && !matches!(c, '\u{2000}'..='\u{206F}') {
        2
    } else {
        1
    }
}

/// How much text this is, in letters.
#[must_use]
pub fn length(text: &str) -> usize {
    text.chars().map(weight).sum()
}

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

    /// Flushes what is there because something else begins; `None` if that is
    /// less than `letters`, it stays then.
    pub fn finish_from(&mut self, letters: usize) -> Option<String> {
        if length(self.buffer.trim()) < letters {
            return None;
        }
        self.emitted += 1;
        self.finish()
    }

    /// Byte index after which to cut, if a sentence end is complete.
    fn find_split(&self) -> Option<usize> {
        let chars: Vec<(usize, char)> = self.buffer.char_indices().collect();
        let eager = self.emitted == 0 && self.eager_first_chars > 0;
        let mut before = 0;
        for (i, &(byte, c)) in chars.iter().enumerate() {
            let next = chars.get(i + 1).map(|&(_, n)| n);
            let is_end = match c {
                // Chinese and Japanese have no space after them.
                '\n' | '。' | '！' | '？' => true,
                '，' | '、' | '；' if eager => before >= self.eager_first_chars,
                '!' | '?' | '…' => next.is_some_and(char::is_whitespace),
                '.' => next.is_some_and(char::is_whitespace) && !self.is_abbreviation(byte),
                ',' | ';' | '–' | '—' if eager => {
                    next.is_some_and(char::is_whitespace) && before >= self.eager_first_chars
                }
                _ => false,
            };
            before += weight(c);
            let cut = byte + c.len_utf8();
            if is_end && length(self.buffer[..cut].trim()) >= self.min_chars {
                return Some(cut);
            }
        }
        // Very long sentence without an end yet: cut at the last comma.
        if length(&self.buffer) > self.max_chars
            && let Some((pos, comma)) = self
                .buffer
                .rmatch_indices([',', ';', ':', '，', '、', '；', '：'])
                .next()
            && length(&self.buffer[..pos]) >= self.min_chars
        {
            return Some(pos + comma.len());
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
/// (`*lacht*`), signs alone before the text, dashes after it, and collapses whitespace.
/// Returns `None` if nothing speakable is left.
///
/// A dash alone before a sentence made Qwen3-TTS talk nonsense for 25 seconds.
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
    let words: Vec<&str> = out.split_whitespace().collect();
    let first = words
        .iter()
        .position(|word| word.contains(char::is_alphanumeric))?;
    let said = words[first..].join(" ");
    let said = said
        .trim_start_matches(['—', '–'])
        .trim_end_matches([' ', '—', '–', '-']);
    Some(said.to_owned())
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
    fn sentences_without_spaces_are_split() {
        assert_eq!(
            run(&["早上好！今天天气很不错。你", "昨晚睡得好吗？"]),
            ["早上好！今天天气很不错。", "你昨晚睡得好吗？"]
        );
        assert_eq!(speakable("おはよう 😄").as_deref(), Some("おはよう"));
        let long = format!("{}，然后还有", "很长的句子".repeat(20));
        assert_eq!(run(&[&long]).len(), 2);
    }

    #[test]
    fn something_else_begins_only_after_enough_letters() {
        let mut chunker = SentenceChunker::default();
        assert!(chunker.push("Ja ").is_empty());
        assert_eq!(chunker.finish_from(12), None);
        assert!(chunker.push("klar, na sicher").is_empty());
        assert_eq!(
            chunker.finish_from(12).as_deref(),
            Some("Ja klar, na sicher")
        );
        assert_eq!(chunker.finish(), None);
    }

    #[test]
    fn speakable_strips_actions_and_emojis() {
        assert_eq!(
            speakable("*grinst* Na klar! 😄 **Gern**").as_deref(),
            Some("Na klar! Gern")
        );
        assert_eq!(speakable("*winkt* 👋"), None);
    }

    #[test]
    fn signs_alone_at_either_end_are_not_spoken() {
        for text in [
            "— Elara war da.",
            "- Elara war da.",
            "—Elara war da. —",
            "… Elara war da.",
        ] {
            assert_eq!(speakable(text).as_deref(), Some("Elara war da."), "{text}");
        }
        // French has a space there.
        assert_eq!(speakable("Ça va ?").as_deref(), Some("Ça va ?"));
        for text in [
            "Sie kam — und blieb.",
            "-5 Grad sind kalt.",
            "„Ja“, sagte sie …und ging.",
        ] {
            assert_eq!(speakable(text).as_deref(), Some(text));
        }
        assert_eq!(speakable(" — "), None);
    }
}
