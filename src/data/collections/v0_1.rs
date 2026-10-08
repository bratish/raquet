//! Read the native store emitted by Raquet 0.1.0. This is not a Postman import:
//! preserve names, timestamps and folders; never synthesize headers or environments.
use crate::models::collection::{
    Collection, CollectionInfo, CollectionItem, Folder, Request, SavedRequest,
};
use anyhow::{ensure, Result};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldCollection {
    info: CollectionInfo,
    item: Vec<OldItem>,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum OldItem {
    Saved {
        name: String,
        request: OldRequest,
        response: Vec<serde_json::Value>,
    },
    Folder {
        name: String,
        item: Vec<OldItem>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldRequest {
    method: String,
    url: String,
    header: Vec<OldHeader>,
    body: OldBody,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldHeader {
    key: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldBody {
    mode: String,
    raw: String,
}

pub(super) fn convert(record: serde_json::Value) -> Result<Collection> {
    let old: OldCollection = serde_json::from_value(record)?;
    Ok(Collection {
        info: old.info,
        requests: items(old.item)?,
    })
}

fn items(old: Vec<OldItem>) -> Result<Vec<CollectionItem>> {
    old.into_iter()
        .map(|item| {
            Ok(match item {
                OldItem::Folder { name, item } => CollectionItem::Folder(Folder {
                    name,
                    item: items(item)?,
                }),
                OldItem::Saved {
                    name,
                    request,
                    response,
                } => {
                    ensure!(
                        response.is_empty(),
                        "Cannot migrate embedded responses without losing data"
                    );
                    ensure!(
                        request.body.mode == "raw",
                        "Cannot migrate a non-raw 0.1 request body"
                    );
                    let mut headers = HashMap::new();
                    let mut names = HashSet::new();
                    for header in request.header {
                        ensure!(
                            names.insert(header.key.to_ascii_lowercase()),
                            "Cannot migrate duplicate request headers without losing data"
                        );
                        headers.insert(header.key, header.value);
                    }
                    CollectionItem::Request(SavedRequest {
                        name,
                        request: Request {
                            method: request.method,
                            url: request.url,
                            headers,
                            exact_headers: true,
                            require_resolved_variables: false,
                            encode_url_parameters: false,
                            folder_run_rank: None,
                            disabled_headers: Vec::new(),
                            body: Some(request.body.raw),
                            body_kind: None,
                        },
                    })
                }
            })
        })
        .collect()
}
