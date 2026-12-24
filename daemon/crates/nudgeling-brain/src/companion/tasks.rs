//! The user's list of things to do.

use serde::{Deserialize, Serialize};

const MOST: usize = 40;
const MOST_CHARS: usize = 100;

/// Something to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    /// Number, for the menu.
    pub id: u32,
    /// In the user's words.
    pub text: String,
}

/// Open tasks, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskList {
    tasks: Vec<Task>,
    next: u32,
}

impl TaskList {
    /// All of them.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Task> {
        self.tasks.iter()
    }

    /// Notes something; `None` if there are no words or too many tasks. The
    /// same one twice counts once.
    pub(super) fn add(&mut self, text: &str) -> Option<Task> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let text: String = words.join(" ").chars().take(MOST_CHARS).collect();
        let text = text
            .trim_matches([' ', '.', ',', '"', '„', '“', '!'])
            .to_owned();
        if text.is_empty() {
            return None;
        }
        if let Some(known) = self.tasks.iter().find(|t| t.text == text) {
            return Some(known.clone());
        }
        if self.tasks.len() >= MOST {
            return None;
        }
        self.next = self.next.wrapping_add(1);
        let task = Task {
            id: self.next,
            text,
        };
        self.tasks.push(task.clone());
        Some(task)
    }

    pub(super) fn remove(&mut self, id: u32) -> Option<Task> {
        let index = self.tasks.iter().position(|t| t.id == id)?;
        Some(self.tasks.remove(index))
    }

    /// The task the user means by `text`, the one with the most words in common;
    /// `None` if it could be several.
    #[must_use]
    pub fn meant(&self, text: &str) -> Option<&Task> {
        let wanted = words(text);
        let mut like: Vec<(usize, &Task)> = self
            .tasks
            .iter()
            .map(|task| {
                let same = words(&task.text)
                    .iter()
                    .filter(|w| wanted.contains(w))
                    .count();
                (same, task)
            })
            .filter(|(same, _)| *same > 0)
            .collect();
        like.sort_by_key(|(same, task)| (std::cmp::Reverse(*same), task.id));
        match like[..] {
            [(best, _), (next, _), ..] if best == next => None,
            _ => like.first().map(|(_, task)| *task),
        }
    }
}

/// Lower-case words without articles; a text without spaces is one word.
fn words(text: &str) -> Vec<String> {
    const ARTICLES: [&str; 14] = [
        "der", "die", "das", "den", "dem", "ein", "eine", "the", "le", "la", "el", "il", "o", "a",
    ];
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !ARTICLES.contains(w))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_and_finds_tasks() {
        let mut list = TaskList::default();
        let milk = list.add(" Milch  kaufen. ").expect("noted");
        assert_eq!(milk.text, "Milch kaufen");
        assert_eq!(list.add("Milch kaufen"), Some(milk.clone()));
        list.add("Brot kaufen").expect("noted");
        assert_eq!(list.add("  "), None);
        assert_eq!(list.meant("milch"), Some(&milk));
        assert_eq!(list.meant("kaufen"), None, "two of them");
        assert_eq!(list.remove(milk.id), Some(milk));
        assert_eq!(list.iter().len(), 1);
        for i in 0..100 {
            list.add(&format!("Nr {i}"));
        }
        assert_eq!(list.iter().len(), MOST);
    }
}
