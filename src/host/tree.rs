//! The files the browser build knows: those the server has (the page's manifest) and those the
//! game writes. Paths are '/'-separated from the data folder's top and match without case, as on
//! Windows. Plain logic, so that the tests run it natively.

use std::collections::BTreeMap;

struct Node {
    /// its path, each part as it was first given
    path: String,
    size: u64,
    /// by lower-case name; None for a file
    children: Option<BTreeMap<String, Node>>,
}

pub struct Tree {
    root: BTreeMap<String, Node>,
}

/// What a path names.
pub struct Entry<'a> {
    pub path: &'a str,
    pub size: u64,
    pub dir: bool,
}

impl Default for Tree {
    fn default() -> Tree {
        Tree::new()
    }
}

fn parts(path: &str) -> impl Iterator<Item = &str> {
    path.split('/').filter(|p| !p.is_empty())
}

impl Tree {
    pub const fn new() -> Tree {
        Tree { root: BTreeMap::new() }
    }

    /// A file of `size` bytes at `path`, its folders with it; one already there gets the size.
    pub fn add_file(&mut self, path: &str, size: u64) {
        let names: Vec<&str> = parts(path).collect();
        let mut at = &mut self.root;
        let mut so_far = String::new();
        for (k, name) in names.iter().enumerate() {
            if !so_far.is_empty() {
                so_far.push('/');
            }
            so_far.push_str(name);
            let last = k + 1 == names.len();
            let node = at.entry(name.to_ascii_lowercase()).or_insert_with(|| Node { path: so_far.clone(), size: 0, children: (!last).then(BTreeMap::new) });
            so_far = node.path.clone();
            if last {
                node.size = size;
                return;
            }
            // (a file where a folder is wanted: nothing to add below it)
            let Some(children) = &mut node.children else { return };
            at = children;
        }
    }

    pub fn get(&self, path: &str) -> Option<Entry<'_>> {
        let mut found: Option<&Node> = None;
        for name in parts(path) {
            let among = match found {
                None => &self.root,
                Some(n) => n.children.as_ref()?,
            };
            found = Some(among.get(&name.to_ascii_lowercase())?);
        }
        Some(match found {
            None => Entry { path: "", size: 0, dir: true },
            Some(n) => Entry { path: &n.path, size: n.size, dir: n.children.is_some() },
        })
    }

    /// The names in a folder, sorted.
    pub fn names(&self, dir: &str) -> Option<Vec<&str>> {
        let mut among = &self.root;
        for name in parts(dir) {
            among = among.get(&name.to_ascii_lowercase())?.children.as_ref()?;
        }
        let mut names: Vec<&str> = among.values().map(|n| n.path.rsplit('/').next().unwrap_or(&n.path)).collect();
        names.sort_unstable();
        Some(names)
    }

    /// Remove a file; whether there was one.
    pub fn remove(&mut self, path: &str) -> bool {
        let names: Vec<String> = parts(path).map(str::to_ascii_lowercase).collect();
        let Some((last, folders)) = names.split_last() else { return false };
        let mut among = &mut self.root;
        for name in folders {
            let Some(children) = among.get_mut(name).and_then(|n| n.children.as_mut()) else { return false };
            among = children;
        }
        if among.get(last).is_some_and(|n| n.children.is_none()) {
            among.remove(last);
            return true;
        }
        false
    }
}
