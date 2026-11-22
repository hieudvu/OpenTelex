//! Remembers Vietnamese / English per app (bundle id).
//!
//! Stored in UserDefaults as the blob OpenKey used (key `smartSwitchKey`), so
//! existing settings carry over: u16 count (little endian), then per app
//! u8 length, bundle id bytes, u8 value (bit 0: Vietnamese; the old code table
//! sits in the upper bits and is ignored).

use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppMemory {
    apps: BTreeMap<String, u8>,
}

impl AppMemory {
    /// Read the saved blob; anything after a truncated entry is dropped.
    pub fn decode(data: &[u8]) -> AppMemory {
        let mut apps = BTreeMap::new();
        if data.len() >= 2 {
            let count = u16::from_le_bytes([data[0], data[1]]) as usize;
            let mut i = 2;
            for _ in 0..count {
                let Some(&len) = data.get(i) else { break };
                let (s, e) = (i + 1, i + 1 + len as usize);
                let (Some(id), Some(&v)) = (data.get(s..e), data.get(e)) else { break };
                apps.insert(String::from_utf8_lossy(id).into_owned(), v);
                i = e + 1;
            }
        }
        AppMemory { apps }
    }

    pub fn encode(&self) -> Vec<u8> {
        let apps: Vec<(&String, &u8)> = self.apps.iter().filter(|(k, _)| k.len() <= 255).take(u16::MAX as usize).collect();
        let mut out = Vec::new();
        out.extend_from_slice(&(apps.len() as u16).to_le_bytes());
        for (id, &v) in apps {
            out.push(id.len() as u8);
            out.extend_from_slice(id.as_bytes());
            out.push(v);
        }
        out
    }

    pub fn get(&self, app: &str) -> Option<u8> {
        self.apps.get(app).copied()
    }

    pub fn set(&mut self, app: &str, value: u8) {
        self.apps.insert(app.to_string(), value);
    }

    /// Forget one entry, or everything (`None`).
    pub fn remove(&mut self, app: Option<&str>) {
        match app {
            Some(a) => {
                self.apps.remove(a);
            }
            None => self.apps.clear(),
        }
    }

    pub fn len(&self) -> usize {
        self.apps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }

    /// The `i`-th entry in key order.
    pub fn entry(&self, i: usize) -> Option<(&str, u8)> {
        self.apps.iter().nth(i).map(|(k, &v)| (k.as_str(), v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_legacy_format() {
        let mut m = AppMemory::default();
        m.set("com.apple.Terminal", 0);
        m.set("com.apple.Notes", 1);
        let blob = m.encode();
        assert_eq!(&blob[..3], &[2, 0, 15]); // count 2, then "com.apple.Notes" (sorted first)
        assert_eq!(AppMemory::decode(&blob), m);
        assert_eq!(AppMemory::decode(&blob[..blob.len() - 1]).get("com.apple.Terminal"), None);
        assert_eq!(AppMemory::decode(&[]), AppMemory::default());
    }

    #[test]
    fn list_and_remove() {
        let mut m = AppMemory::default();
        m.set("com.apple.Safari", 1);
        m.set("com.apple.Safari|github.com", 0);
        assert_eq!(m.len(), 2);
        assert_eq!(m.entry(1), Some(("com.apple.Safari|github.com", 0)));
        m.remove(Some("com.apple.Safari|github.com"));
        assert_eq!(m.get("com.apple.Safari|github.com"), None);
        assert_eq!(m.get("com.apple.Safari"), Some(1));
        m.remove(None);
        assert!(m.is_empty());
    }
}
