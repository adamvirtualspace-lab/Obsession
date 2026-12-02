//! The vaults this computer has opened, most recent first, for the vault
//! switcher. The app keeps them in `%APPDATA%\Obsession\vaults.txt`, one
//! per line: the folder, then a tab and the name shown for it if it was
//! renamed in the switcher (the folder itself is never renamed).

use std::path::{Path, PathBuf};

/// How many vaults the list keeps.
pub const MAX: usize = 20;

/// How many colours the switcher cycles through for initials.
pub const COLORS: usize = 8;

const HEADER: &str = "# Obsession vaults, most recent first: folder, then a tab and its shown name.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub path: PathBuf,
    /// The name given in the switcher, if any.
    pub name: Option<String>,
}

impl Known {
    /// The given name, or the folder's own.
    pub fn shown_name(&self) -> String {
        if let Some(name) = &self.name {
            return name.clone();
        }
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.to_string_lossy().into_owned())
    }

    /// The first letter or digit of the shown name, upper case (`?` if
    /// there's none).
    pub fn initial(&self) -> String {
        self.shown_name()
            .chars()
            .find(|c| c.is_alphanumeric())
            .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect())
    }

    /// Which of `COLORS` colours its initial is drawn on: from the folder,
    /// so it stays the same across renames and restarts.
    pub fn color(&self) -> usize {
        // FNV-1a: stable across runs and Rust versions, unlike `Hash`.
        let mut hash: u32 = 0x811c_9dc5;
        for b in key(&self.path).bytes() {
            hash ^= u32::from(b);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        hash as usize % COLORS
    }
}

/// Two paths name the same folder if they match ignoring case and a
/// trailing separator (Windows folders don't care about case).
fn key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VaultList {
    pub vaults: Vec<Known>,
}

impl VaultList {
    pub fn parse(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let (path, name) = match line.split_once('\t') {
                Some((path, name)) => (path, Some(name.trim()).filter(|n| !n.is_empty()).map(str::to_owned)),
                None => (line, None),
            };
            let path = PathBuf::from(path.trim());
            if out.find(&path).is_none() && out.vaults.len() < MAX {
                out.vaults.push(Known { path, name });
            }
        }
        out
    }

    pub fn to_text(&self) -> String {
        let mut out = format!("{HEADER}\n");
        for v in &self.vaults {
            out.push_str(&v.path.to_string_lossy());
            if let Some(name) = &v.name {
                out.push('\t');
                out.push_str(name);
            }
            out.push('\n');
        }
        out
    }

    pub fn find(&self, path: &Path) -> Option<usize> {
        let k = key(path);
        self.vaults.iter().position(|v| key(&v.path) == k)
    }

    pub fn get(&self, path: &Path) -> Option<&Known> {
        self.find(path).map(|i| &self.vaults[i])
    }

    /// `path` was opened: it goes first (keeping its name), the oldest
    /// past `MAX` drops off. Returns whether the list changed.
    pub fn opened(&mut self, path: &Path) -> bool {
        let known = match self.find(path) {
            Some(0) => return false,
            Some(i) => self.vaults.remove(i),
            None => Known { path: path.to_path_buf(), name: None },
        };
        self.vaults.insert(0, known);
        self.vaults.truncate(MAX);
        true
    }

    /// Shows `path` as `name` (an empty name, or the folder's own, goes back
    /// to the folder's name). Tabs and line breaks become spaces. Returns
    /// whether the list changed.
    pub fn rename(&mut self, path: &Path, name: &str) -> bool {
        let Some(i) = self.find(path) else { return false };
        let name: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let name = name.trim();
        let own = Known { path: self.vaults[i].path.clone(), name: None }.shown_name();
        let name = (!name.is_empty() && name != own).then(|| name.to_owned());
        if self.vaults[i].name == name {
            return false;
        }
        self.vaults[i].name = name;
        true
    }

    /// Takes `path` off the list (the folder stays where it is). Returns
    /// whether it was there.
    pub fn remove(&mut self, path: &Path) -> bool {
        match self.find(path) {
            Some(i) => {
                self.vaults.remove(i);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opened_goes_first_once_and_keeps_its_name() {
        let mut list = VaultList::default();
        assert!(list.opened(Path::new(r"C:\vaults\Work")));
        assert!(list.opened(Path::new(r"D:\Home")));
        assert!(!list.opened(Path::new(r"D:\Home")), "already first");
        assert!(list.rename(Path::new(r"c:\VAULTS\work\"), "Studio"));
        assert!(list.opened(Path::new(r"C:\Vaults\Work")));
        assert_eq!(list.vaults.len(), 2);
        assert_eq!(list.vaults[0].shown_name(), "Studio");
        assert_eq!(list.vaults[0].path, PathBuf::from(r"C:\vaults\Work"), "the first spelling stays");
        assert_eq!(list.vaults[1].shown_name(), "Home");
    }

    #[test]
    fn keeps_at_most_max() {
        let mut list = VaultList::default();
        for i in 0..MAX + 5 {
            list.opened(&PathBuf::from(format!(r"C:\v{i}")));
        }
        assert_eq!(list.vaults.len(), MAX);
        assert_eq!(list.vaults[0].path, PathBuf::from(format!(r"C:\v{}", MAX + 4)));
    }

    #[test]
    fn rename_and_remove() {
        let mut list = VaultList::default();
        list.opened(Path::new(r"C:\notes\ep04"));
        assert!(list.rename(Path::new(r"C:\notes\ep04"), " Episode\t4 "));
        assert_eq!(list.vaults[0].name.as_deref(), Some("Episode 4"));
        assert!(!list.rename(Path::new(r"C:\notes\ep04"), "Episode 4"), "no change");
        assert!(list.rename(Path::new(r"C:\notes\ep04"), "ep04"), "the folder's own name clears it");
        assert_eq!(list.vaults[0].name, None);
        assert!(!list.rename(Path::new(r"C:\nowhere"), "x"));
        assert!(!list.remove(Path::new(r"C:\nowhere")));
        assert!(list.remove(Path::new(r"c:\notes\EP04")));
        assert!(list.vaults.is_empty());
    }

    #[test]
    fn round_trips_through_text() {
        let mut list = VaultList::default();
        list.opened(Path::new(r"C:\a b\Vault One"));
        list.opened(Path::new(r"D:\two"));
        list.rename(Path::new(r"D:\two"), "Second");
        let text = list.to_text();
        assert!(text.contains("D:\\two\tSecond\n"));
        assert_eq!(VaultList::parse(&text), list);
        // Repeats and blank lines are dropped.
        let again = VaultList::parse(&format!("{text}\nd:\\TWO\n\n"));
        assert_eq!(again, list);
    }

    #[test]
    fn initials_and_colours() {
        let k = |p: &str, n: Option<&str>| Known { path: PathBuf::from(p), name: n.map(str::to_owned) };
        assert_eq!(k(r"C:\x\obsessionTest", None).initial(), "O");
        assert_eq!(k(r"C:\x\_ep04", None).initial(), "E");
        assert_eq!(k(r"C:\x\a", Some("ébauche")).initial(), "É");
        assert_eq!(k(r"C:\x\___", None).initial(), "?");
        // The colour comes from the folder: stable, the same for any case,
        // not changed by a rename, and spread over the palette.
        assert_eq!(k(r"C:\Work", None).color(), k(r"c:\work\", Some("Renamed")).color());
        let colours: std::collections::HashSet<usize> =
            (0..40).map(|i| k(&format!(r"C:\vault{i}"), None).color()).collect();
        assert!(colours.len() >= COLORS - 1, "{colours:?}");
        assert!(colours.iter().all(|&c| c < COLORS));
    }
}
