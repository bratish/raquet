use anyhow::{Context, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn data_dir() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("RAQUET_DATA_DIR").filter(|path| !path.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    dirs::home_dir()
        .map(|home| home.join(".raquet"))
        .context("Cannot find the home directory; set RAQUET_DATA_DIR")
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let contents = std::fs::read(path).with_context(|| format!("Read {}", path.display()))?;
    serde_json::from_slice(&contents).with_context(|| format!("Parse {}", path.display()))
}

// Serialize before replacing the file so a failed write cannot truncate saved data.
pub fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    write(path, &serde_json::to_vec_pretty(value)?)
}

pub fn write(path: &Path, contents: &[u8]) -> Result<()> {
    // Empty paths belong to in-memory managers used by tests.
    if path.as_os_str().is_empty() {
        return Ok(());
    }
    let parent = path.parent().context("Data file has no parent directory")?;
    std::fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(contents)?;
    file.as_file().sync_all()?;
    file.persist(path)
        .with_context(|| format!("Save {}", path.display()))?;
    Ok(())
}
