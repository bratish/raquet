use super::storage;
use anyhow::Result;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Environment {
    pub name: String,
    pub variables: HashMap<String, String>,
    pub is_active: bool,
    #[serde(deserialize_with = "crate::utils::timestamp::deserialize")]
    pub created_at: Timestamp,
}

#[derive(Clone)]
pub struct EnvironmentManager {
    environments_file: PathBuf,
    environments: Vec<Environment>,
    active_environment: Option<usize>,
}

impl EnvironmentManager {
    pub fn in_memory() -> Self {
        Self {
            environments_file: PathBuf::new(),
            environments: vec![Environment {
                name: "Default".to_string(),
                variables: HashMap::new(),
                is_active: true,
                created_at: Timestamp::now(),
            }],
            active_environment: Some(0),
        }
    }

    pub fn load_from(environments_file: PathBuf) -> Result<Self> {
        let mut manager = Self {
            environments_file,
            ..Self::in_memory()
        };
        if manager.environments_file.exists() {
            manager.environments = storage::read_json(&manager.environments_file)?;
            anyhow::ensure!(
                !manager.environments.is_empty(),
                "Environment file contains no environments"
            );
            manager.active_environment = manager.environments.iter().position(|env| env.is_active);
        } else {
            manager.save_environments()?;
        }
        Ok(manager)
    }

    fn save_environments(&self) -> Result<()> {
        storage::write_json(&self.environments_file, &self.environments)
    }

    fn save_or_restore(&mut self, previous: Self) -> Result<()> {
        if let Err(error) = self.save_environments() {
            *self = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn rename_variable(
        &mut self,
        index: usize,
        old: Option<&str>,
        key: &str,
        value: &str,
    ) -> Result<()> {
        anyhow::ensure!(!key.trim().is_empty(), "Variable name cannot be empty");
        let previous = self.clone();
        let environment = self
            .environments
            .get_mut(index)
            .ok_or_else(|| anyhow::anyhow!("Environment index out of bounds"))?;
        if let Some(old) = old {
            if old != key {
                environment.variables.remove(old);
            }
        }
        environment
            .variables
            .insert(key.to_string(), value.to_string());
        self.save_or_restore(previous)
    }

    pub fn get_environments(&self) -> &Vec<Environment> {
        &self.environments
    }

    pub fn get_environment(&self, index: usize) -> Option<&Environment> {
        self.environments.get(index)
    }

    pub fn get_active_environment(&self) -> Option<&Environment> {
        self.active_environment
            .and_then(|idx| self.environments.get(idx))
    }

    pub fn set_active_environment(&mut self, index: usize) -> Result<()> {
        let previous = self.clone();
        if index < self.environments.len() {
            // Set all environments to inactive
            for env in &mut self.environments {
                env.is_active = false;
            }

            // Set the selected environment to active
            self.environments[index].is_active = true;
            self.active_environment = Some(index);
            self.save_or_restore(previous)?;
            Ok(())
        } else {
            Err(anyhow::anyhow!("Environment index out of bounds"))
        }
    }

    pub fn set_active_environment_by_name(&mut self, name: &str) -> Result<()> {
        let index = self
            .environments
            .iter()
            .position(|env| env.name == name)
            .ok_or_else(|| anyhow::anyhow!("Environment '{}' not found", name))?;
        self.set_active_environment(index)
    }

    pub fn add_environment(&mut self, name: &str) -> Result<()> {
        let previous = self.clone();
        anyhow::ensure!(!name.trim().is_empty(), "Environment name cannot be empty");
        // Check if environment with this name already exists
        if self.environments.iter().any(|env| env.name == name) {
            return Err(anyhow::anyhow!("Environment with this name already exists"));
        }

        let new_env = Environment {
            name: name.to_string(),
            variables: HashMap::new(),
            is_active: false,
            created_at: Timestamp::now(),
        };

        self.environments.push(new_env);
        self.save_or_restore(previous)?;
        Ok(())
    }

    pub fn import_environment(
        &mut self,
        name: &str,
        variables: HashMap<String, String>,
    ) -> Result<()> {
        if variables.is_empty() {
            return Ok(());
        }

        let previous = self.clone();

        if let Some(existing) = self.environments.iter_mut().find(|env| env.name == name) {
            existing.variables.extend(variables);
        } else {
            self.environments.push(Environment {
                name: name.to_string(),
                variables,
                is_active: false,
                created_at: Timestamp::now(),
            });
        }

        self.save_or_restore(previous)
    }

    pub fn delete_environment(&mut self, index: usize) -> Result<()> {
        let previous = self.clone();
        if index < self.environments.len() {
            // Don't allow deleting the last environment
            if self.environments.len() <= 1 {
                return Err(anyhow::anyhow!("Cannot delete the last environment"));
            }

            let was_active = self.environments[index].is_active;
            self.environments.remove(index);

            // Update active environment index
            if was_active {
                self.active_environment = Some(0);
                self.environments[0].is_active = true;
            } else if let Some(active_idx) = self.active_environment {
                if active_idx > index {
                    self.active_environment = Some(active_idx - 1);
                }
            }

            self.save_or_restore(previous)?;
            Ok(())
        } else {
            Err(anyhow::anyhow!("Environment index out of bounds"))
        }
    }

    pub(crate) fn import_bundle_environments(
        &mut self,
        imported: &[crate::data::importers::ImportedEnvironment],
    ) -> Result<()> {
        if imported.is_empty() {
            return Ok(());
        }
        let previous = self.clone();
        for environment in imported {
            anyhow::ensure!(
                !environment.name.trim().is_empty(),
                "Imported environment name cannot be empty"
            );
        }
        for environment in imported {
            let mut name = environment.name.clone();
            let mut suffix = 2;
            while self
                .environments
                .iter()
                .any(|existing| existing.name == name)
            {
                name = format!("{} ({suffix})", environment.name);
                suffix += 1;
            }
            self.environments.push(Environment {
                name,
                variables: environment.variables.clone(),
                is_active: false,
                created_at: Timestamp::now(),
            });
        }
        self.save_or_restore(previous)
    }

    pub fn add_variable(&mut self, env_index: usize, key: &str, value: &str) -> Result<()> {
        let previous = self.clone();
        if env_index < self.environments.len() {
            self.environments[env_index]
                .variables
                .insert(key.to_string(), value.to_string());
            self.save_or_restore(previous)?;
            Ok(())
        } else {
            Err(anyhow::anyhow!("Environment index out of bounds"))
        }
    }

    pub fn delete_variable(&mut self, env_index: usize, key: &str) -> Result<()> {
        let previous = self.clone();
        if env_index < self.environments.len() {
            self.environments[env_index].variables.remove(key);
            self.save_or_restore(previous)?;
            Ok(())
        } else {
            Err(anyhow::anyhow!("Environment index out of bounds"))
        }
    }

    pub fn get_variable_value(&self, key: &str) -> Option<String> {
        // First check active environment
        if let Some(active_env) = self.get_active_environment() {
            if let Some(value) = active_env.variables.get(key) {
                return Some(value.clone());
            }
        }
        None
    }

    pub fn process_variables(&self, input: &str) -> String {
        self.get_active_environment().map_or_else(
            || input.to_string(),
            |environment| crate::utils::variables::substitute(input, &environment.variables),
        )
    }
}

impl Default for EnvironmentManager {
    fn default() -> Self {
        Self::in_memory()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_variable_processing() {
        let manager = EnvironmentManager {
            environments: vec![Environment {
                name: "Test".to_string(),
                variables: {
                    let mut vars = HashMap::new();
                    vars.insert(
                        "base_url".to_string(),
                        "https://api.example.com".to_string(),
                    );
                    vars.insert("token".to_string(), "abc123".to_string());
                    vars
                },
                is_active: true,
                created_at: Timestamp::now(),
            }],
            environments_file: PathBuf::new(),
            active_environment: Some(0),
        };

        // Test URL processing
        let url = "{{base_url}}/users";
        let processed = manager.process_variables(url);
        assert_eq!(processed, "https://api.example.com/users");

        // Test header processing
        let auth_header = "Bearer {{token}}";
        let processed = manager.process_variables(auth_header);
        assert_eq!(processed, "Bearer abc123");

        // Test body processing
        let body = r#"{"url": "{{base_url}}", "token": "{{token}}"}"#;
        let processed = manager.process_variables(body);
        assert_eq!(
            processed,
            r#"{"url": "https://api.example.com", "token": "abc123"}"#
        );

        // Test no variables
        let no_vars = "https://example.com";
        let processed = manager.process_variables(no_vars);
        assert_eq!(processed, "https://example.com");
    }

    #[test]
    fn test_missing_variables() {
        let manager = EnvironmentManager {
            environments: vec![Environment {
                name: "Test".to_string(),
                variables: HashMap::new(),
                is_active: true,
                created_at: Timestamp::now(),
            }],
            environments_file: PathBuf::new(),
            active_environment: Some(0),
        };

        // Test missing variable (should remain unchanged)
        let url = "{{base_url}}/users";
        let processed = manager.process_variables(url);
        assert_eq!(processed, "{{base_url}}/users");
    }

    #[test]
    fn imports_merge_and_switches_environment_by_name() {
        let file_path =
            std::env::temp_dir().join(format!("raquet-environments-{}.json", uuid::Uuid::new_v4()));
        let mut manager = EnvironmentManager {
            environments_file: file_path.clone(),
            environments: vec![Environment {
                name: "Default".to_string(),
                variables: HashMap::new(),
                is_active: true,
                created_at: Timestamp::now(),
            }],
            active_environment: Some(0),
        };
        let name = "Merged Test";

        manager
            .import_environment(
                name,
                HashMap::from([("base_url".to_string(), "https://one.example".to_string())]),
            )
            .expect("environment should import");
        manager
            .import_environment(
                name,
                HashMap::from([("token".to_string(), "abc".to_string())]),
            )
            .expect("environment should merge");
        manager
            .set_active_environment_by_name(name)
            .expect("environment should switch");

        let active = manager
            .get_active_environment()
            .expect("active environment should exist");
        assert_eq!(active.name, name);
        assert_eq!(
            active.variables.get("base_url"),
            Some(&"https://one.example".to_string())
        );
        assert_eq!(active.variables.get("token"), Some(&"abc".to_string()));

        std::fs::remove_file(file_path).ok();
    }
}
