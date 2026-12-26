//! One JSON file per setting. Storage failures leave the in-memory value usable.
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    str::FromStr,
    sync::atomic::{AtomicU64, Ordering},
};

fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_added_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = fs::File::create_new(&temp)?;
    let result = file.write_all(bytes).and_then(|_| {
        drop(file);
        fs::rename(&temp, path)
    });
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

pub struct Setting<T> {
    path: PathBuf,
    value: T,
}

impl<T: Serialize + DeserializeOwned> Setting<T> {
    pub fn load(path: impl Into<PathBuf>, default: T) -> Self {
        let path = path.into();
        Self {
            value: read(&path).unwrap_or(default),
            path,
        }
    }
    pub fn get(&self) -> &T {
        &self.value
    }
    /// Serialization errors leave both copies untouched. Returns false when disk storage was unavailable.
    pub fn set(&mut self, value: T) -> serde_json::Result<bool> {
        let json = serde_json::to_vec(&value)?;
        self.value = value;
        Ok(write(&self.path, &json).is_ok())
    }
    pub fn update(&mut self, f: impl FnOnce(&T) -> T) -> serde_json::Result<bool> {
        self.set(f(self.get()))
    }
    /// Explicit removal is distinct from storing JSON null.
    pub fn remove(&mut self, fallback: T) -> bool {
        self.value = fallback;
        match fs::remove_file(&self.path) {
            Ok(()) => true,
            Err(e) => e.kind() == io::ErrorKind::NotFound,
        }
    }
}

/// Insertion order and the array-of-string-pairs wire format match the source hook.
/// Implement Display and FromStr for custom key and value codecs.
pub struct PersistedMap<K = String, V = String> {
    path: PathBuf,
    entries: Vec<(K, V)>,
}

impl<K: Eq + ToString + FromStr, V: ToString + FromStr> PersistedMap<K, V> {
    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let mut map = Self {
            path,
            entries: Vec::new(),
        };
        if let Some(pairs) = read::<Vec<(String, String)>>(&map.path) {
            for (k, v) in pairs {
                let (Ok(key), Ok(value)) = (k.parse(), v.parse()) else {
                    map.entries.clear();
                    break;
                };
                map.insert(key, value);
            }
        }
        map
    }
    fn insert(&mut self, key: K, value: V) {
        if let Some((_, v)) = self.entries.iter_mut().find(|(k, _)| k == &key) {
            *v = value;
        } else {
            self.entries.push((key, value));
        }
    }
    fn save(&self) -> bool {
        let pairs: Vec<_> = self
            .entries
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        write(
            &self.path,
            &serde_json::to_vec(&pairs).expect("string pairs are serializable"),
        )
        .is_ok()
    }
    pub fn entries(&self) -> &[(K, V)] {
        &self.entries
    }
    pub fn get(&self, key: &K) -> Option<&V> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    pub fn has(&self, key: &K) -> bool {
        self.get(key).is_some()
    }
    pub fn set(&mut self, key: K, value: V) -> bool {
        self.insert(key, value);
        self.save()
    }
    pub fn remove(&mut self, key: &K) -> bool {
        let before = self.entries.len();
        self.entries.retain(|(k, _)| k != key);
        before == self.entries.len() || self.save()
    }
    pub fn clear(&mut self) -> bool {
        self.entries.clear();
        self.save()
    }
}

pub struct PersistedSet<T = String> {
    path: PathBuf,
    values: Vec<T>,
}

impl<T: Eq + ToString + FromStr> PersistedSet<T> {
    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let mut values = Vec::new();
        if let Some(items) = read::<Vec<String>>(&path) {
            for item in items {
                let Ok(value) = item.parse() else {
                    values.clear();
                    break;
                };
                if !values.contains(&value) {
                    values.push(value);
                }
            }
        }
        Self { path, values }
    }
    fn save(&self) -> bool {
        let values: Vec<_> = self.values.iter().map(ToString::to_string).collect();
        write(
            &self.path,
            &serde_json::to_vec(&values).expect("strings are serializable"),
        )
        .is_ok()
    }
    pub fn values(&self) -> &[T] {
        &self.values
    }
    pub fn has(&self, value: &T) -> bool {
        self.values.contains(value)
    }
    pub fn add(&mut self, value: T) -> bool {
        if self.has(&value) {
            return true;
        }
        self.values.push(value);
        self.save()
    }
    pub fn remove(&mut self, value: &T) -> bool {
        let before = self.values.len();
        self.values.retain(|v| v != value);
        before == self.values.len() || self.save()
    }
    pub fn toggle(&mut self, value: T) -> bool {
        if self.has(&value) {
            self.remove(&value)
        } else {
            self.add(value)
        }
    }
    pub fn clear(&mut self) -> bool {
        self.values.clear();
        self.save()
    }
}
