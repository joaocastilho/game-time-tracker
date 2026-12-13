use serde::{de::DeserializeOwned, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;
use thiserror::Error;

/// Monotonic counter incremented on every `save()` so `CachedFile` invalidates
/// immediately on in-process writes even if filesystem mtime granularity matches.
static STORE_EPOCH: AtomicU64 = AtomicU64::new(0);

#[derive(Error, Debug)]
pub enum StoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    path: PathBuf,
    modified: Option<SystemTime>,
    len: u64,
    epoch: u64,
}

/// Lightweight stat-validated JSON cache.
/// Avoids re-reading and re-parsing unchanged files on frequent polling ticks
/// while picking up both external manual edits and in-process saves immediately.
#[derive(Debug)]
pub struct CachedFile<T> {
    stamp: Option<FileStamp>,
    value: Option<T>,
}

impl<T> Default for CachedFile<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> CachedFile<T> {
    pub const fn new() -> Self {
        Self {
            stamp: None,
            value: None,
        }
    }

    pub fn invalidate(&mut self) {
        self.stamp = None;
        self.value = None;
    }
}

impl<T: DeserializeOwned + Clone> CachedFile<T> {
    /// Load `path`, returning a cached clone if the file metadata and store epoch
    /// are unchanged since the last successful load. Returns `Ok(None)` when the
    /// file does not exist.
    pub fn load_or_refresh<P: AsRef<Path>>(&mut self, path: P) -> Result<Option<T>, StoreError> {
        let path = path.as_ref();
        let meta = match std::fs::metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.invalidate();
                return Ok(None);
            }
            Err(e) => {
                self.invalidate();
                return Err(e.into());
            }
        };

        let stamp = FileStamp {
            path: path.to_path_buf(),
            modified: meta.modified().ok(),
            len: meta.len(),
            epoch: STORE_EPOCH.load(Ordering::Acquire),
        };

        if self.stamp.as_ref() == Some(&stamp) {
            if let Some(val) = self.value.as_ref() {
                return Ok(Some(val.clone()));
            }
        }

        let loaded: Option<T> = load(path)?;
        match loaded {
            Some(v) => {
                self.stamp = Some(stamp);
                self.value = Some(v.clone());
                Ok(Some(v))
            }
            None => {
                self.invalidate();
                Ok(None)
            }
        }
    }
}

pub fn load<T: DeserializeOwned, P: AsRef<Path>>(path: P) -> Result<Option<T>, StoreError> {
    let path = path.as_ref();
    let contents = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let data = serde_json::from_str(&contents)?;
    Ok(Some(data))
}

pub fn save<T: Serialize, P: AsRef<Path>>(data: &T, path: P) -> Result<(), StoreError> {
    let path = path.as_ref();

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data")
        .to_string();

    // Use a unique temp name to avoid TOCTOU races between concurrent
    // tracker + UI writers saving the same file (e.g. sessions.json).
    let tmp_path = {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let cnt = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mut p = path.to_path_buf();
        p.set_file_name(format!(
            "{}.tmp.{}-{}-{}",
            file_name,
            std::process::id(),
            nanos,
            cnt
        ));
        p
    };

    let json = serde_json::to_string_pretty(data)?;

    // Write + fsync the temp file so a power-loss does not leave a torn write.
    let write_res: Result<(), std::io::Error> = (|| {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp_path)?;
        f.write_all(json.as_bytes())?;
        f.flush()?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e.into());
    }

    // Temp file lives in the same directory as the destination, so `rename`
    // is atomic and always on the same filesystem (no cross-device case).
    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e.into());
    }

    STORE_EPOCH.fetch_add(1, Ordering::Release);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};
    use std::collections::HashMap;

    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
    struct TestData {
        name: String,
        value: i32,
    }

    fn unique_temp_dir(label: &str) -> PathBuf {
        static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "gtt_store_test_{}_{}_{}",
            label,
            std::process::id(),
            id
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_save_and_load() {
        let dir = unique_temp_dir("save_load");
        let test_path = dir.join("test_store.json");

        let data = TestData {
            name: "test".to_string(),
            value: 42,
        };

        save(&data, &test_path).unwrap();
        let loaded: TestData = load(&test_path).unwrap().expect("Failed to load data");

        assert_eq!(data, loaded);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_load_nonexistent() {
        let dir = unique_temp_dir("nonexistent");
        let test_path = dir.join("nonexistent_file_12345.json");

        let result: Result<Option<TestData>, _> = load(&test_path);
        assert!(result.unwrap().is_none());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_save_and_load_hashmap() {
        let dir = unique_temp_dir("hashmap");
        let test_path = dir.join("test_hashmap.json");

        let mut data: HashMap<String, Vec<TestData>> = HashMap::new();
        data.insert(
            "key1".to_string(),
            vec![
                TestData {
                    name: "a".to_string(),
                    value: 1,
                },
                TestData {
                    name: "b".to_string(),
                    value: 2,
                },
            ],
        );

        save(&data, &test_path).unwrap();
        let loaded: HashMap<String, Vec<TestData>> =
            load(&test_path).unwrap().expect("Failed to load data");

        assert_eq!(data, loaded);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_load_malformed_json() {
        let dir = unique_temp_dir("malformed");
        let test_path = dir.join("malformed_test.json");

        std::fs::write(&test_path, "{invalid json").unwrap();

        let result: Result<Option<TestData>, _> = load(&test_path);
        assert!(result.is_err());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_save_overwrites_existing() {
        let dir = unique_temp_dir("overwrite");
        let test_path = dir.join("overwrite_test.json");

        let data1 = TestData {
            name: "first".to_string(),
            value: 1,
        };
        save(&data1, &test_path).unwrap();

        let data2 = TestData {
            name: "second".to_string(),
            value: 2,
        };
        save(&data2, &test_path).unwrap();

        let loaded: TestData = load(&test_path).unwrap().expect("Failed to load data");
        assert_eq!(loaded.name, "second");
        assert_eq!(loaded.value, 2);

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_save_creates_nested_parent_directories() {
        let dir = unique_temp_dir("nested");
        let test_path = dir.join("a").join("b").join("c").join("nested.json");
        let data = TestData {
            name: "nested".to_string(),
            value: 7,
        };

        save(&data, &test_path).unwrap();
        let loaded: TestData = load(&test_path).unwrap().unwrap();
        assert_eq!(loaded, data);
        // No leftover temp files in destination directory
        let entries: Vec<_> = std::fs::read_dir(test_path.parent().unwrap())
            .unwrap()
            .collect();
        assert_eq!(entries.len(), 1);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_cached_file_hits_and_invalidates_on_save_and_delete() {
        let dir = unique_temp_dir("cache");
        let path = dir.join("cached.json");
        let mut cache: CachedFile<TestData> = CachedFile::new();

        // Missing file -> Ok(None)
        assert!(cache.load_or_refresh(&path).unwrap().is_none());

        // Save v1 and populate cache
        let v1 = TestData {
            name: "v1".to_string(),
            value: 1,
        };
        save(&v1, &path).unwrap();
        assert_eq!(cache.load_or_refresh(&path).unwrap(), Some(v1.clone()));
        // Repeated read hits cache cleanly
        assert_eq!(cache.load_or_refresh(&path).unwrap(), Some(v1));

        // Same-length in-process overwrite still invalidates via STORE_EPOCH
        let v2 = TestData {
            name: "v2".to_string(),
            value: 2,
        };
        save(&v2, &path).unwrap();
        assert_eq!(cache.load_or_refresh(&path).unwrap(), Some(v2));

        // External write with different content length invalidates via metadata
        std::fs::write(&path, r#"{"name":"external_edit","value":999}"#).unwrap();
        let ext = cache.load_or_refresh(&path).unwrap().unwrap();
        assert_eq!(ext.name, "external_edit");
        assert_eq!(ext.value, 999);

        // Removing the file clears the cache
        std::fs::remove_file(&path).unwrap();
        assert!(cache.load_or_refresh(&path).unwrap().is_none());

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_cached_file_returns_error_on_malformed_json() {
        let dir = unique_temp_dir("cache_bad");
        let path = dir.join("bad.json");
        let mut cache: CachedFile<TestData> = CachedFile::new();

        std::fs::write(&path, "not valid json").unwrap();
        assert!(cache.load_or_refresh(&path).is_err());

        // Recovering with valid JSON succeeds immediately
        let good = TestData {
            name: "ok".to_string(),
            value: 10,
        };
        save(&good, &path).unwrap();
        assert_eq!(cache.load_or_refresh(&path).unwrap(), Some(good));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_concurrent_saves_remain_valid_json() {
        let dir = unique_temp_dir("concurrent");
        let path = std::sync::Arc::new(dir.join("shared.json"));

        let handles: Vec<_> = (0..6)
            .map(|i| {
                let p = path.clone();
                std::thread::spawn(move || {
                    for iter in 0..10 {
                        let d = TestData {
                            name: format!("thread-{i}"),
                            value: iter,
                        };
                        // On Windows, simultaneous renames over the same destination can occasionally
                        // collide with ERROR_ACCESS_DENIED; tolerate transient contention, verify
                        // no corrupt/partial file is ever observed.
                        let _ = save(&d, p.as_ref());
                    }
                })
            })
            .collect();

        for h in handles {
            h.join().unwrap();
        }

        let loaded: TestData = load(path.as_ref()).unwrap().expect("file must exist");
        assert!(loaded.name.starts_with("thread-"));
        std::fs::remove_dir_all(dir).ok();
    }
}
