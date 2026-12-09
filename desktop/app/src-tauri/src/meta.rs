// SPDX-License-Identifier: GPL-3.0-only
//! What UniClip knows about clips beyond the files: favorites, tags, collections and markers.
//! One JSON file in the app's data folder, keyed by the clip's full path (lowercase).
// shortcut: one JSON file rewritten on every change; move to SQLite if libraries reach tens of thousands of clips.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ClipMeta {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fav: bool,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub tags: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub collections: BTreeSet<String>,
    /// Seconds into the clip.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<f64>,
    /// Times opened in the clip view.
    #[serde(skip_serializing_if = "is_zero")]
    pub views: u32,
    /// When a Discord copy was made, in seconds since 1970.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shares: Vec<u64>,
    /// Clip Carousel: 1 pinned, -1 hidden, 0 picked automatically.
    #[serde(skip_serializing_if = "is_zero")]
    pub feature: i8,
}

fn is_zero<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

impl ClipMeta {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    clips: BTreeMap<String, ClipMeta>,
    /// Every collection, including empty ones.
    collections: BTreeSet<String>,
}

pub struct Meta {
    path: PathBuf,
    data: Mutex<Data>,
}

fn key(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").to_lowercase()
}

/// A change to apply to some clips; fields left out stay as they are.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Change {
    pub fav: Option<bool>,
    pub add_tag: Option<String>,
    pub remove_tag: Option<String>,
    pub add_collection: Option<String>,
    pub remove_collection: Option<String>,
    pub feature: Option<i8>,
}

impl Meta {
    pub fn load(path: PathBuf) -> Self {
        let data = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Self { path, data: Mutex::new(data) }
    }

    fn save(&self, d: &Data) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        // Write then rename, so a crash never leaves half a file.
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(d).map_err(|e| e.to_string())?).and_then(|_| std::fs::rename(&tmp, &self.path)).map_err(|e| e.to_string())
    }

    pub fn get(&self, p: &Path) -> ClipMeta {
        self.data.lock().unwrap().clips.get(&key(p)).cloned().unwrap_or_default()
    }

    pub fn collections(&self) -> Vec<String> {
        self.data.lock().unwrap().collections.iter().cloned().collect()
    }

    pub fn change(&self, paths: &[PathBuf], c: &Change) -> Result<(), String> {
        let clean = |s: &Option<String>| s.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| s.chars().take(40).collect::<String>());
        let (add_tag, remove_tag, add_col, remove_col) = (clean(&c.add_tag), clean(&c.remove_tag), clean(&c.add_collection), clean(&c.remove_collection));
        let mut d = self.data.lock().unwrap();
        if let Some(col) = &add_col {
            d.collections.insert(col.clone());
        }
        for p in paths {
            let m = d.clips.entry(key(p)).or_default();
            if let Some(f) = c.fav {
                m.fav = f;
            }
            if let Some(t) = &add_tag {
                m.tags.insert(t.to_lowercase());
            }
            if let Some(t) = &remove_tag {
                m.tags.remove(&t.to_lowercase());
            }
            if let Some(col) = &add_col {
                m.collections.insert(col.clone());
            }
            if let Some(col) = &remove_col {
                m.collections.remove(col);
            }
            if let Some(f) = c.feature {
                m.feature = f.clamp(-1, 1);
            }
        }
        d.clips.retain(|_, m| !m.is_empty());
        self.save(&d)
    }

    pub fn add_marker(&self, p: &Path, at: f64) -> Result<(), String> {
        let mut d = self.data.lock().unwrap();
        d.clips.entry(key(p)).or_default().markers.push(at);
        self.save(&d)
    }

    /// Counts a view, or a share (a Discord copy) at `now`.
    pub fn count(&self, p: &Path, share: Option<u64>) {
        let mut d = self.data.lock().unwrap();
        let m = d.clips.entry(key(p)).or_default();
        match share {
            Some(t) => m.shares.push(t),
            None => m.views += 1,
        }
        let _ = self.save(&d);
    }

    pub fn new_collection(&self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("give the collection a name".into());
        }
        let mut d = self.data.lock().unwrap();
        d.collections.insert(name.chars().take(40).collect());
        self.save(&d)
    }

    /// Removes the collection; its clips stay in the library.
    pub fn delete_collection(&self, name: &str) -> Result<(), String> {
        let mut d = self.data.lock().unwrap();
        d.collections.remove(name);
        for m in d.clips.values_mut() {
            m.collections.remove(name);
        }
        d.clips.retain(|_, m| !m.is_empty());
        self.save(&d)
    }

    /// Follows a file or folder that moved: everything at or under `from` now lives under `to`.
    pub fn moved(&self, from: &Path, to: &Path) {
        let (from, to) = (key(from), key(to));
        let mut d = self.data.lock().unwrap();
        let hits: Vec<String> = d.clips.keys().filter(|k| **k == from || k.starts_with(&format!("{from}\\"))).cloned().collect();
        if hits.is_empty() {
            return;
        }
        for k in hits {
            let m = d.clips.remove(&k).unwrap();
            d.clips.insert(format!("{to}{}", &k[from.len()..]), m);
        }
        let _ = self.save(&d);
    }

    pub fn forget(&self, p: &Path) {
        let mut d = self.data.lock().unwrap();
        if d.clips.remove(&key(p)).is_some() {
            let _ = self.save(&d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_moves_and_collections() {
        let dir = std::env::temp_dir().join(format!("uniclip-meta-{}", std::process::id()));
        let m = Meta::load(dir.join("library.json"));
        let a = PathBuf::from(r"C:\Clips\Valorant\A.mp4");
        let b = PathBuf::from(r"C:\Clips\Valorant\B.mp4");
        m.change(&[a.clone(), b.clone()], &Change { fav: Some(true), add_tag: Some(" Ace ".into()), add_collection: Some("Ranked".into()), ..Default::default() }).unwrap();
        m.change(std::slice::from_ref(&b), &Change { fav: Some(false), remove_tag: Some("ace".into()), remove_collection: Some("Ranked".into()), ..Default::default() }).unwrap();
        assert!(m.get(&a).fav && m.get(&a).tags.contains("ace"));
        assert!(m.get(&b).is_empty()); // empty entries are dropped

        m.moved(Path::new(r"C:\Clips\Valorant"), Path::new(r"C:\Clips\VALORANT"));
        assert!(m.get(Path::new(r"c:\clips\valorant\a.mp4")).fav); // keys ignore case
        m.moved(&a, Path::new(r"C:\Clips\Apex\A.mp4"));
        assert!(m.get(Path::new(r"C:\Clips\Apex\A.mp4")).fav);

        // Reloads from disk.
        let m2 = Meta::load(dir.join("library.json"));
        assert_eq!(m2.collections(), vec!["Ranked".to_string()]);
        m2.delete_collection("Ranked").unwrap();
        assert!(m2.get(Path::new(r"C:\Clips\Apex\A.mp4")).collections.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
