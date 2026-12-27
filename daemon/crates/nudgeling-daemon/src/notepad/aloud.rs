//! What is on a sheet, as it is read aloud: in sentences, without the signs
//! that only mean something on paper.

use nudgeling_voice::chunker::{SentenceChunker, speakable};

/// Whether `line` goes on in the next one, as in a mail with fixed lines.
fn goes_on(line: &str, next: &str) -> bool {
    let ends = |c: char| ".!?:;…".contains(c);
    !line.trim_end().ends_with(ends) && next.starts_with(char::is_lowercase)
}

/// The line without the sign of a list, a heading or a quotation, and whether
/// it stands for itself because of that.
fn plain(line: &str) -> (String, bool) {
    let mut line = line.trim();
    if line.chars().all(|c| "-+*_=".contains(c)) {
        // Only a rule between two parts.
        return (String::new(), true);
    }
    let mut stands_alone = false;
    loop {
        // Only as a sign of its own: "-5 degrees" stays below zero.
        let is_sign = |rest: &str| rest.is_empty() || rest.starts_with(char::is_whitespace);
        let item = line
            .strip_prefix(['-', '+', '*', '•'])
            .or_else(|| {
                let rest = line.trim_start_matches('#');
                (rest.len() < line.len()).then_some(rest)
            })
            .filter(|rest| is_sign(rest));
        let quoted = || line.strip_prefix('>').filter(|rest| !starts_a_number(rest));
        let Some(rest) = item.or_else(quoted) else {
            break;
        };
        stands_alone |= item.is_some();
        line = rest.trim_start();
    }
    let line = ["[ ]", "[x]", "[X]", "[]"]
        .iter()
        .find_map(|sign| line.strip_prefix(sign))
        .unwrap_or(line);
    // Between two stars there would be something to do instead of to say.
    let line = line.replace(" * ", " × ").replace('*', "");
    (line.trim().to_owned(), stands_alone)
}

fn starts_a_number(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit())
}

/// `text` in the pieces it is spoken in.
#[must_use]
pub fn pieces(text: &str) -> Vec<String> {
    let mut paragraphs: Vec<String> = Vec::new();
    let (mut is_open, mut was_quoted) = (false, false);
    for whole in text.lines() {
        let (line, stands_alone) = plain(whole);
        let is_quoted = whole.trim_start().starts_with('>');
        let goes_with = is_open && !stands_alone && is_quoted == was_quoted;
        was_quoted = is_quoted;
        match paragraphs.last_mut().filter(|_| goes_with) {
            Some(last) if goes_on(last, &line) => {
                last.push(' ');
                last.push_str(&line);
            }
            _ if !line.is_empty() => paragraphs.push(line.clone()),
            _ => {}
        }
        // An entry of a list may go on in the next line, a heading does not.
        is_open = !line.is_empty() && !whole.trim_start().starts_with('#');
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
        assert_eq!(
            pieces("- einkaufen\n- kochen\n  und essen\n* putzen\n- [] lesen"),
            ["einkaufen", "kochen und essen", "putzen", "lesen"]
        );
        assert_eq!(
            pieces("# Rechnen\n3 * 4 = 12\n> das hat\n> sie gesagt"),
            ["Rechnen", "3 × 4 = 12", "das hat sie gesagt"]
        );
        assert_eq!(pieces("--flag hilft"), ["--flag hilft"]);
    }
}
