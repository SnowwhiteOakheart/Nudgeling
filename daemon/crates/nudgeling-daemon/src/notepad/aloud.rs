//! What is on a sheet, as it is read aloud: in sentences, without the signs
//! that only mean something on paper.

use nudgeling_voice::chunker::{SentenceChunker, speakable};

/// Whether `line` goes on in the next one, as in a mail with fixed lines.
fn goes_on(line: &str, next: &str) -> bool {
    let ends = |c: char| ".!?:;…".contains(c);
    !line.trim_end().ends_with(ends) && next.starts_with(char::is_lowercase)
}

/// The line without the sign of a list, a heading or a quotation.
fn plain(line: &str) -> String {
    let mut line = line.trim();
    loop {
        // Only as a sign of its own: "-5 degrees" stays below zero.
        let is_sign = |rest: &str| rest.is_empty() || rest.starts_with([' ', '\t', '-', '+']);
        let rest = line
            .strip_prefix(['-', '+'])
            .filter(|rest| is_sign(rest))
            .or_else(|| line.strip_prefix(['•', '#', '>']));
        let Some(rest) = rest else { break };
        line = rest.trim_start();
    }
    let line = ["[ ]", "[x]", "[X]"]
        .iter()
        .find_map(|sign| line.strip_prefix(sign))
        .unwrap_or(line);
    // Between two stars there would be something to do instead of to say.
    line.replace('*', "").trim().to_owned()
}

/// `text` in the pieces it is spoken in.
#[must_use]
pub fn pieces(text: &str) -> Vec<String> {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut is_open = false;
    for line in text.lines().map(plain) {
        match paragraphs.last_mut().filter(|_| is_open) {
            Some(last) if goes_on(last, &line) => {
                last.push(' ');
                last.push_str(&line);
            }
            _ if !line.is_empty() => paragraphs.push(line.clone()),
            _ => {}
        }
        is_open = !line.is_empty();
    }
    let mut pieces = Vec::new();
    for paragraph in paragraphs {
        let mut chunker = SentenceChunker::default();
        let mut sentences = chunker.push(&paragraph);
        sentences.extend(chunker.finish());
        pieces.extend(sentences.iter().filter_map(|s| speakable(s)));
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::pieces;

    #[test]
    fn reads_what_a_person_would_read() {
        let text = "# Einkauf\n\n* Milch\n- [ ] **Eier**\n---\nLiebe Gäste, wir\nfreuen uns \
                    sehr. Schön, dass ihr da seid!\n";
        assert_eq!(
            pieces(text),
            [
                "Einkauf",
                "Milch",
                "Eier",
                "Liebe Gäste, wir freuen uns sehr.",
                "Schön, dass ihr da seid!"
            ]
        );
        assert!(pieces(" \n---\n").is_empty());
        assert_eq!(
            pieces("-5 Grad.\n- -3 Grad.\n+49 ist Deutschland.\n+ [X] Brot"),
            ["-5 Grad.", "-3 Grad.", "+49 ist Deutschland.", "Brot"]
        );
    }
}
