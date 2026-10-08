use super::storage;
use crate::app::HttpMethod;
use anyhow::Result;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct HistoryEntry {
    #[serde(deserialize_with = "crate::utils::timestamp::deserialize")]
    pub timestamp: Timestamp,
    pub request: RequestData,
    pub response: Option<ResponseData>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct RequestData {
    pub url: String,
    pub method: String,
    pub headers: std::collections::HashMap<String, String>,
    pub body: Option<String>,
}

pub use crate::models::ResponseData;

#[derive(Clone)]
pub struct History {
    entries: Vec<HistoryEntry>,
    max_entries: usize,
    file_path: PathBuf,
}

impl History {
    pub fn in_memory(max_entries: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_entries,
            file_path: PathBuf::new(),
        }
    }

    pub fn load_from(file_path: PathBuf, max_entries: usize) -> Result<Self> {
        let mut history = Self {
            file_path,
            ..Self::in_memory(max_entries)
        };
        if history.file_path.exists() {
            history.entries = storage::read_json(&history.file_path)?;
            let excess = history.entries.len().saturating_sub(max_entries);
            history.entries.drain(..excess);
        }
        Ok(history)
    }

    pub fn add_entry(
        &mut self,
        url: String,
        method: HttpMethod,
        headers: std::collections::HashMap<String, String>,
        body: Option<String>,
        response: Option<ResponseData>,
    ) -> Result<()> {
        if self.max_entries == 0 {
            return Ok(());
        }
        let entry = HistoryEntry {
            timestamp: Timestamp::now(),
            request: RequestData {
                url,
                method: method.as_str().to_string(),
                headers,
                body,
            },
            response,
        };

        self.entries.push(entry);

        // Keep only the most recent entries
        if self.entries.len() > self.max_entries {
            self.entries.remove(0);
        }

        self.save()
    }

    pub fn get_entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    pub fn delete_entry(&mut self, index: usize) -> Result<()> {
        if index < self.entries.len() {
            let entry = self.entries.remove(index);
            if let Err(error) = self.save() {
                self.entries.insert(index, entry);
                return Err(error);
            }
        }
        Ok(())
    }

    fn save(&self) -> Result<()> {
        storage::write_json(&self.file_path, &self.entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;

    fn temp_history_path() -> PathBuf {
        std::env::temp_dir().join(format!("raquet-history-{}.json", uuid::Uuid::new_v4()))
    }

    #[test]
    fn add_entry_persists_and_enforces_max_entries() {
        let file_path = temp_history_path();
        let mut history = History {
            entries: Vec::new(),
            max_entries: 2,
            file_path: file_path.clone(),
        };

        for index in 0..3 {
            history
                .add_entry(
                    format!("https://example.com/{}", index),
                    crate::app::HttpMethod::GET,
                    HashMap::new(),
                    None,
                    None,
                )
                .expect("history entry should save");
        }

        assert_eq!(history.get_entries().len(), 2);
        assert_eq!(
            history.get_entries()[0].request.url,
            "https://example.com/1"
        );

        let file_content = fs::read_to_string(&file_path).expect("history file should exist");
        let persisted: Vec<HistoryEntry> =
            serde_json::from_str(&file_content).expect("history JSON should parse");
        assert_eq!(persisted.len(), 2);

        fs::remove_file(file_path).ok();
    }
}
