use jiff::{tz::TimeZone, Timestamp};
use raquet::data::{environments::EnvironmentManager, storage};
use raquet::utils::timestamp::format_history;
use raquet::{CollectionManager, History, HttpMethod};
use serde_json::{json, Value};
use std::collections::HashMap;

// These are the RFC3339 forms emitted/accepted by the former Chrono-backed
// stores. Keep them literal: generating fixtures with Jiff would only test
// Jiff against itself. All data is synthetic and stays in temporary directories.
const LEGACY_TIMESTAMPS: &[(&str, &str)] = &[
    ("2026-11-18T12:34:56Z", "2026-11-18T12:34:56Z"),
    ("2026-11-18T12:34:56.120Z", "2026-11-18T12:34:56.12Z"),
    ("2026-11-18T12:34:56.123456Z", "2026-11-18T12:34:56.123456Z"),
    (
        "2026-11-18T12:34:56.123456789Z",
        "2026-11-18T12:34:56.123456789Z",
    ),
    (
        "2026-11-18T18:04:56.123456789+05:30",
        "2026-11-18T12:34:56.123456789Z",
    ),
    ("2026-11-18T05:34:56-07:00", "2026-11-18T12:34:56Z"),
    (
        "1969-12-31T23:59:59.999999999Z",
        "1969-12-31T23:59:59.999999999Z",
    ),
    ("2000-02-29T00:00:00Z", "2000-02-29T00:00:00Z"),
];

fn collection(timestamp: &str) -> Value {
    json!({"info": {"name": "legacy", "description": "kept", "created_at": timestamp},
        "requests": []})
}

fn environment(timestamp: &str) -> Value {
    json!({"name": "legacy", "variables": {"base_url": "http://127.0.0.1"},
        "is_active": true, "created_at": timestamp})
}

fn history_entry(timestamp: &str) -> Value {
    json!({"timestamp": timestamp, "request": {"url": "http://127.0.0.1/health",
        "method": "GET", "headers": {}, "body": null}, "response": null})
}

#[test]
fn legacy_collections_load_and_save_without_losing_instants() {
    for &(text, normalized) in LEGACY_TIMESTAMPS {
        for legacy_map in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("collections.json");
            let record = collection(text);
            storage::write_json(
                &path,
                &if legacy_map {
                    json!({"legacy": record})
                } else {
                    json!([record])
                },
            )
            .unwrap();
            let mut manager = CollectionManager::load_from(path.clone()).unwrap();
            assert_eq!(
                manager
                    .get_collection("legacy")
                    .unwrap()
                    .info
                    .created_at
                    .to_string(),
                normalized
            );
            // An unrelated save exercises the real persistence path.
            let new = raquet::models::Collection {
                info: raquet::models::CollectionInfo {
                    name: "new".into(),
                    description: String::new(),
                    created_at: Timestamp::now(),
                },
                requests: vec![],
            };
            manager.save_collection(&new).unwrap();
            let reopened = CollectionManager::load_from(path).unwrap();
            let old = reopened.get_collection("legacy").unwrap();
            assert_eq!(old.info.created_at.to_string(), normalized);
            assert_eq!(old.info.description, "kept");
        }
    }
}

#[test]
fn legacy_history_survives_append_save_and_reload() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.json");
    let records: Vec<_> = LEGACY_TIMESTAMPS
        .iter()
        .map(|(text, _)| history_entry(text))
        .collect();
    storage::write_json(&path, &records).unwrap();
    let mut history = History::load_from(path.clone(), 100).unwrap();
    history
        .add_entry(
            "http://127.0.0.1/new".into(),
            HttpMethod::GET,
            HashMap::new(),
            None,
            None,
        )
        .unwrap();
    let reopened = History::load_from(path.clone(), 100).unwrap();
    assert_eq!(reopened.get_entries().len(), LEGACY_TIMESTAMPS.len() + 1);
    for (entry, (_, normalized)) in reopened.get_entries().iter().zip(LEGACY_TIMESTAMPS) {
        assert_eq!(entry.timestamp.to_string(), *normalized);
        assert_eq!(entry.request.url, "http://127.0.0.1/health");
    }
    let saved: Value = storage::read_json(&path).unwrap();
    assert!(saved[0]["timestamp"].is_string());
}

#[test]
fn legacy_environments_keep_timestamps_and_variables() {
    for &(text, normalized) in LEGACY_TIMESTAMPS {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("environments.json");
        storage::write_json(&path, &json!([environment(text)])).unwrap();
        let mut manager = EnvironmentManager::load_from(path.clone()).unwrap();
        manager.set_active_environment(0).unwrap();
        let reopened = EnvironmentManager::load_from(path).unwrap();
        let active = reopened.get_active_environment().unwrap();
        assert_eq!(active.created_at.to_string(), normalized);
        assert_eq!(active.variables["base_url"], "http://127.0.0.1");
    }
}

#[test]
fn unsupported_timestamps_fail_without_overwriting_any_store() {
    // Leap seconds must not be silently clamped; extended years outside Jiff's
    // range must not be discarded or replaced with an empty/default store.
    for text in [
        "2016-12-31T23:59:60Z",
        "+10000-01-01T00:00:00Z",
        "not a date",
    ] {
        let directory = tempfile::tempdir().unwrap();
        for (filename, record) in [
            ("collections.json", collection(text)),
            ("environments.json", environment(text)),
            ("history.json", history_entry(text)),
        ] {
            let path = directory.path().join(filename);
            storage::write_json(&path, &json!([record])).unwrap();
            let original = std::fs::read(&path).unwrap();
            let failed = match filename {
                "collections.json" => CollectionManager::load_from(path.clone()).is_err(),
                "environments.json" => EnvironmentManager::load_from(path.clone()).is_err(),
                _ => History::load_from(path.clone(), 100).is_err(),
            };
            assert!(failed, "{filename}: {text}");
            assert_eq!(std::fs::read(&path).unwrap(), original);
        }
    }
}

#[test]
fn history_display_uses_supplied_zone_and_dst_rules() {
    let zone = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
    let winter: Timestamp = "2026-01-15T12:34:56Z".parse().unwrap();
    let summer: Timestamp = "2026-07-15T12:34:56Z".parse().unwrap();
    assert_eq!(format_history(winter, &zone), "2026-01-15 07:34:56");
    assert_eq!(format_history(summer, &zone), "2026-07-15 08:34:56");
    assert_eq!(
        format_history(summer, &TimeZone::UTC),
        "2026-07-15 12:34:56"
    );
}

#[test]
fn history_display_respects_system_time_zone() {
    if let Ok(expected) = std::env::var("RAQUET_TIMESTAMP_ZONE_EXPECTED") {
        let timestamp: Timestamp = "2026-11-18T12:34:56Z".parse().unwrap();
        assert_eq!(format_history(timestamp, &TimeZone::system()), expected);
        return;
    }
    // Isolate TZ and Jiff's zone cache in children; never mutate the process
    // environment while the multithreaded test harness is running.
    for (zone, expected) in [
        ("UTC0", "2026-11-18 12:34:56"),
        ("IST-5:30", "2026-11-18 18:04:56"),
    ] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "history_display_respects_system_time_zone"])
            .env("TZ", zone)
            .env("RAQUET_TIMESTAMP_ZONE_EXPECTED", expected)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
}
