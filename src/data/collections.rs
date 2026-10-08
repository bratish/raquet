use super::storage;
use crate::models::collection::{
    create_default_collection, Collection, CollectionInfo, CollectionItem, SavedRequest,
};
use anyhow::{Context, Result};
use jiff::Timestamp;
use std::collections::HashMap;
use std::path::PathBuf;

mod v0_1;

#[derive(Clone)]
pub struct CollectionManager {
    collections_file: PathBuf,
    collections: HashMap<String, Collection>,
}

impl CollectionManager {
    pub fn in_memory() -> Self {
        let collection = create_default_collection();
        Self {
            collections_file: PathBuf::new(),
            collections: HashMap::from([(collection.info.name.clone(), collection)]),
        }
    }

    pub fn load_from(collections_file: PathBuf) -> Result<Self> {
        let mut manager = Self {
            collections_file,
            ..Self::in_memory()
        };
        if manager.collections_file.exists() {
            manager.load_collections()?;
        } else {
            manager.save_all_collections()?;
        }
        Ok(manager)
    }

    fn load_collections(&mut self) -> Result<()> {
        if self.collections_file.exists() {
            let json_value: serde_json::Value = storage::read_json(&self.collections_file)?;

            let records = match json_value {
                serde_json::Value::Array(items) => items,
                serde_json::Value::Object(items) => items.into_values().collect(),
                _ => anyhow::bail!("Invalid collection file: expected an array or legacy object"),
            };
            let mut collections = HashMap::new();
            for (index, record) in records.into_iter().enumerate() {
                let collection: Collection = if record.get("item").is_some() {
                    v0_1::convert(record)
                } else {
                    serde_json::from_value(record).map_err(Into::into)
                }
                .with_context(|| {
                    format!(
                        "Read collection {} in {}",
                        index + 1,
                        self.collections_file.display()
                    )
                })?;
                anyhow::ensure!(
                    collections
                        .insert(collection.info.name.clone(), collection)
                        .is_none(),
                    "Duplicate saved collection name; refusing to discard either copy"
                );
            }
            self.collections = collections;
        }
        Ok(())
    }

    fn save_all_collections(&self) -> Result<()> {
        // Sort collections by created_at in reverse order (newest first)
        let mut collections: Vec<_> = self.collections.values().collect();
        collections.sort_by_key(|collection| std::cmp::Reverse(collection.info.created_at));

        storage::write_json(&self.collections_file, &collections)
    }

    pub fn save_collection(&mut self, collection: &Collection) -> Result<()> {
        anyhow::ensure!(
            !collection.info.name.trim().is_empty(),
            "Collection name cannot be empty"
        );
        anyhow::ensure!(
            !self.collections.contains_key(&collection.info.name),
            "Collection already exists: {}",
            collection.info.name
        );
        let collection_with_timestamp = Collection {
            info: CollectionInfo {
                name: collection.info.name.clone(),
                description: collection.info.description.clone(),
                created_at: Timestamp::now(),
            },
            requests: collection.requests.clone(),
        };

        self.collections.insert(
            collection_with_timestamp.info.name.clone(),
            collection_with_timestamp,
        );
        if let Err(error) = self.save_all_collections() {
            self.collections.remove(&collection.info.name);
            return Err(error);
        }
        Ok(())
    }

    pub fn get_collections(&self) -> &HashMap<String, Collection> {
        &self.collections
    }

    pub fn get_collection(&self, name: &str) -> Option<&Collection> {
        self.collections.get(name)
    }

    pub fn save_request(&mut self, collection_name: &str, request: SavedRequest) -> Result<()> {
        let collection = self
            .collections
            .get_mut(collection_name)
            .ok_or_else(|| anyhow::anyhow!("Collection not found: {collection_name}"))?;
        collection.requests.push(CollectionItem::Request(request));
        if let Err(error) = self.save_all_collections() {
            self.collections
                .get_mut(collection_name)
                .unwrap()
                .requests
                .pop();
            return Err(error);
        }
        Ok(())
    }

    pub fn reload_collections(&mut self) -> Result<()> {
        self.load_collections()
    }

    pub fn import_postman_collection(&mut self, file_path: &str) -> Result<String> {
        self.import_collection(crate::data::importers::ImportFormat::Postman, file_path)
    }

    pub fn import_collection(
        &mut self,
        format: crate::data::importers::ImportFormat,
        file_path: &str,
    ) -> Result<String> {
        let path = crate::data::importers::expand_path(file_path)?;
        let imported = crate::data::importers::import_from_file(format, &path)?;
        self.save_imported_collection(imported)
    }

    pub fn import_collection_auto(
        &mut self,
        file_path: &str,
    ) -> Result<(crate::data::importers::ImportFormat, String)> {
        let path = crate::data::importers::expand_path(file_path)?;
        let (format, imported) = crate::data::importers::import_auto_from_file(&path)?;
        Ok((format, self.save_imported_collection(imported)?))
    }

    pub(crate) fn save_imported_collection(&mut self, mut imported: Collection) -> Result<String> {
        let base_name = imported.info.name.clone();
        let mut suffix = 2;
        while self.collections.contains_key(&imported.info.name) {
            imported.info.name = format!("{} ({})", base_name, suffix);
            suffix += 1;
        }
        let collection_name = imported.info.name.clone();
        self.save_collection(&imported)?;
        Ok(collection_name)
    }

    pub fn delete_collection(&mut self, name: &str) -> Result<()> {
        if let Some(collection) = self.collections.remove(name) {
            if let Err(error) = self.save_all_collections() {
                self.collections.insert(name.to_string(), collection);
                return Err(error);
            }
        }
        Ok(())
    }
}
