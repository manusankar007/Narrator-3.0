//! Saved words and phrases with simple spaced-repetition practice.
use crate::state::{data_dir, write_atomic};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

pub fn now() -> u64 {
    now_ms() / 1000
}

#[derive(Serialize, Deserialize, Clone)]
pub struct VocabItem {
    pub id: u64,
    pub text: String,
    pub context: String,
    pub book_id: String,
    pub book_title: String,
    pub track: usize,
    pub t0: f32,
    pub t1: f32,
    pub added: u64,
    #[serde(default)]
    pub level: u8,
    #[serde(default)]
    pub due: u64,
    #[serde(default)]
    pub right: u32,
    #[serde(default)]
    pub wrong: u32,
}

#[derive(Default)]
pub struct Vocab {
    pub items: Vec<VocabItem>,
}

const DAYS: [u64; 6] = [1, 2, 4, 8, 16, 32];

impl Vocab {
    fn path() -> std::path::PathBuf {
        data_dir().join("vocab.json")
    }

    pub fn load() -> Self {
        let p = Self::path();
        let items = match std::fs::read_to_string(&p) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|_| {
                // Keep the unreadable file instead of letting the next save overwrite it.
                let _ = std::fs::copy(&p, p.with_extension("bad"));
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        Self { items }
    }

    fn save(&self) {
        if cfg!(test) {
            return; // never touch the real vocabulary file from tests
        }
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.items) {
            let _ = write_atomic(&p, json);
        }
    }

    pub fn add(&mut self, item: VocabItem) {
        let dup = self.items.iter().any(|i| {
            i.book_id == item.book_id && i.text.eq_ignore_ascii_case(&item.text) && (i.t0 - item.t0).abs() < 1.0
        });
        if !dup {
            self.items.push(item);
            self.save();
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.items.retain(|i| i.id != id);
        self.save();
    }

    pub fn review(&mut self, id: u64, knew: bool) {
        if let Some(i) = self.items.iter_mut().find(|i| i.id == id) {
            if knew {
                i.level = (i.level + 1).min(6);
                i.right += 1;
                i.due = now() + DAYS[(i.level - 1) as usize] * 86_400;
            } else {
                i.level = 0;
                i.wrong += 1;
                i.due = now() + 600;
            }
        }
        self.save();
    }
}

pub enum VocAct {
    Play(u64),
    Delete(u64),
    Review(u64, bool),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64) -> VocabItem {
        VocabItem { id, text: "word".into(), context: "a word".into(), book_id: "b".into(), book_title: "B".into(), track: 0, t0: 1.0, t1: 2.0, added: 0, level: 0, due: 0, right: 0, wrong: 0 }
    }

    #[test]
    fn review_schedules_and_resets() {
        let mut v = Vocab { items: vec![item(1)] };
        v.review(1, true);
        assert_eq!(v.items[0].level, 1);
        assert!(v.items[0].due > now() + 80_000);
        v.review(1, false);
        assert_eq!((v.items[0].level, v.items[0].wrong), (0, 1));
        assert!(v.items[0].due <= now() + 601);
    }
}