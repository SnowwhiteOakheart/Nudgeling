//! Puts together what two wrote into the same text at the same time, line by
//! line. Where both changed the same lines, the first one wins.

/// More pairs of lines are not compared: then all between the first and the
/// last difference counts as changed.
const MOST_PAIRS: usize = 4_000_000;

/// `mine` and `theirs` both began with `base`.
#[must_use]
pub fn merge(base: &str, mine: &str, theirs: &str) -> String {
    if mine == theirs || theirs == base {
        return mine.to_owned();
    }
    if mine == base {
        return theirs.to_owned();
    }
    let lines = |text: &'_ str| -> Vec<String> { text.split('\n').map(str::to_owned).collect() };
    let (base, mine, theirs) = (lines(base), lines(mine), lines(theirs));
    let (in_mine, in_theirs) = (kept(&base, &mine), kept(&base, &theirs));
    let mut all: Vec<&str> = Vec::new();
    let (mut b, mut m, mut t) = (0, 0, 0);
    for i in 0..=base.len() {
        // The next line that both kept, or the end.
        let (to_m, to_t) = if i == base.len() {
            (mine.len(), theirs.len())
        } else if let (Some(to_m), Some(to_t)) = (in_mine[i], in_theirs[i]) {
            (to_m, to_t)
        } else {
            continue;
        };
        all.extend(between(&base[b..i], &mine[m..to_m], &theirs[t..to_t]));
        if let Some(line) = base.get(i) {
            all.push(line);
        }
        (b, m, t) = (i + 1, to_m + 1, to_t + 1);
    }
    all.join("\n")
}

/// What becomes of the lines between two that both kept.
fn between<'a>(base: &[String], mine: &'a [String], theirs: &'a [String]) -> Vec<&'a str> {
    let both = |a: &'a [String], b: &'a [String]| a.iter().chain(b).map(String::as_str).collect();
    if mine == base {
        return both(theirs, &[]);
    }
    if theirs == base || mine == theirs {
        return both(mine, &[]);
    }
    // Nothing was there: both began to write.
    if base.iter().all(|line| line.trim().is_empty()) {
        return both(mine, theirs);
    }
    // One of them only added something before or after: there is room for both.
    if let Some(added) = theirs.strip_prefix(base) {
        return both(mine, added);
    }
    if let Some(added) = theirs.strip_suffix(base) {
        return both(added, mine);
    }
    if let Some(added) = mine.strip_prefix(base) {
        return both(theirs, added);
    }
    if let Some(added) = mine.strip_suffix(base) {
        return both(added, theirs);
    }
    both(mine, &[])
}

/// For every line of `base` its place in `other`, if it is still there: the
/// longest common subsequence.
fn kept(base: &[String], other: &[String]) -> Vec<Option<usize>> {
    let mut places = vec![None; base.len()];
    let same = |(a, b): &(&String, &String)| a == b;
    let start = base.iter().zip(other).take_while(same).count();
    let most = base.len().min(other.len()) - start;
    let backwards = base.iter().rev().zip(other.iter().rev());
    let end = backwards.take(most).take_while(same).count();
    for (i, place) in places.iter_mut().enumerate().take(start) {
        *place = Some(i);
    }
    for i in 0..end {
        places[base.len() - 1 - i] = Some(other.len() - 1 - i);
    }
    let a = &base[start..base.len() - end];
    let b = &other[start..other.len() - end];
    if a.is_empty() || b.is_empty() || a.len().saturating_mul(b.len()) > MOST_PAIRS {
        return places;
    }
    // `longest[i][j]`: of what follows from line i and line j on.
    let width = b.len() + 1;
    let mut longest = vec![0_u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            longest[i * width + j] = if a[i] == b[j] {
                longest[(i + 1) * width + j + 1] + 1
            } else {
                longest[(i + 1) * width + j].max(longest[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            places[start + i] = Some(start + j);
            (i, j) = (i + 1, j + 1);
        } else if longest[(i + 1) * width + j] >= longest[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_both_wrote_in_different_places() {
        let base = "Titel\neins\nzwei\ndrei\nEnde";
        let mine = "Titel!\neins\nzwei\ndrei\nEnde";
        let theirs = "Titel\neins\n2\ndrei\nEnde\nPS";
        assert_eq!(merge(base, mine, theirs), "Titel!\neins\n2\ndrei\nEnde\nPS");
    }

    #[test]
    fn the_first_one_wins_the_same_line() {
        assert_eq!(merge("a\nb\nc", "a\nich\nc", "a\ndu\nc"), "a\nich\nc");
        assert_eq!(merge("a\nb", "", "a\nB"), "", "all deleted");
    }

    #[test]
    fn typing_at_the_end_does_not_lose_what_is_added_there() {
        assert_eq!(merge("foo", "foo bar", "foo\nneu"), "foo bar\nneu");
        assert_eq!(merge("", "ich", "du"), "ich\ndu");
        assert_eq!(merge("a\nb", "a\nb\nich", "a\nB"), "a\nB\nich");
    }

    #[test]
    fn one_change_is_simply_taken() {
        for text in ["", "x", "a\n\nb\n", "b\na"] {
            assert_eq!(merge("a\nb", text, "a\nb"), text);
            assert_eq!(merge("a\nb", "a\nb", text), text);
            assert_eq!(merge("a\nb", text, text), text);
        }
    }

    #[test]
    fn repeated_lines_and_long_texts_are_no_trouble() {
        assert_eq!(merge("x\nx\nx", "x\nx", "x\nx\nx\ny"), "x\nx\ny");
        let long = |line: &str| vec![line; 5000].join("\n");
        let (mine, theirs) = (long("b"), long("c"));
        assert_eq!(merge(&long("a"), &mine, &theirs), mine);
    }
}
