//! Stored timestamps remain UTC RFC3339 strings; display uses the system zone.

use jiff::{tz::TimeZone, Timestamp};
use serde::{de::Error, Deserialize, Deserializer};

pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Timestamp, D::Error> {
    let text = String::deserialize(deserializer)?;
    // Jiff constrains leap seconds to 59. Refuse instead of silently changing
    // a manually supplied legacy value. Normal system-clock timestamps never
    // contain second 60. The caller's storage loader preserves files on error.
    let seconds = text
        .split_once(['T', 't', ' '])
        .and_then(|(_, time)| time.split(':').nth(2));
    if seconds.is_some_and(|seconds| seconds.starts_with("60")) {
        return Err(D::Error::custom("leap-second timestamps are not supported"));
    }
    text.parse().map_err(D::Error::custom)
}

pub fn format_history(timestamp: Timestamp, time_zone: &TimeZone) -> String {
    timestamp
        .to_zoned(time_zone.clone())
        .strftime("%Y-%m-%d %H:%M:%S")
        .to_string()
}
