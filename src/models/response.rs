use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct ResponseData {
    pub status: Option<u16>,
    pub status_text: Option<String>,
    pub headers: HashMap<String, String>,
    pub body: String,
    pub time_ms: u128,
    pub size_bytes: usize,
}

#[derive(Debug, Clone)]
pub struct ResponseMetadata {
    pub status: u16,
    pub status_text: String,
    pub time_ms: u128,
    pub size_bytes: usize,
    pub response_url: String,
    pub response_headers: HashMap<String, String>,
    pub response_cookies: Vec<String>,
    pub timestamp: Timestamp,
}
