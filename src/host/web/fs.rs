//! Files in the browser, with `std::fs`'s names for what the platform layer uses: the game data
//! the server has (the page's manifest) and what the game writes. A data file is fetched when
//! first read (`wasm/web/files.js`), and the thread waits for it: the game opens each movie just
//! to see that it is there. What the game writes (saves, settings) the page keeps in the
//! browser's storage, and puts back before the next visit's game starts (`restore`).
//!
//! The data folder is `/data`; the game's folder is `/data/FCopLAPD`.

use crate::host::sync::Signal;
use crate::host::tree::Tree;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

pub const ROOT: &str = "/data";

#[link(wasm_import_module = "./files.js")]
unsafe extern "C" {
    /// fetch the data file at the path of `length` bytes at `path`; answer `id` with
    /// `arrived` or `failed`
    fn request(id: u32, path: *const u8, length: usize, size: u32);
    /// keep a file the game wrote, for the next visit
    fn keep(path: *const u8, length: usize, data: *const u8, size: usize);
    /// the game removed it
    fn forget(path: *const u8, length: usize);
}

/// A file's bytes, shared by every handle open on it.
type Data = Arc<Mutex<Vec<u8>>>;

/// A fetch asked for: nothing yet, or the answer (None: it failed).
type Answer = Option<Option<Vec<u8>>>;

struct Store {
    tree: Tree,
    /// the files in memory, by lower-case path
    held: BTreeMap<String, Data>,
    asked: BTreeMap<u32, Answer>,
    last_id: u32,
}

static STORE: Mutex<Store> = Mutex::new(Store { tree: Tree::new(), held: BTreeMap::new(), asked: BTreeMap::new(), last_id: 0 });
static ANSWERED: Signal = Signal::new();

fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(|e| e.into_inner())
}

fn bytes(data: &Data) -> MutexGuard<'_, Vec<u8>> {
    data.lock().unwrap_or_else(|e| e.into_inner())
}

fn not_found(p: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("{}: no such file", p.display()))
}

/// The path below the data folder, as the tree has it.
fn below(p: &Path) -> io::Result<String> {
    let rest = p.to_str().and_then(|s| s.strip_prefix(ROOT)).filter(|r| r.is_empty() || r.starts_with('/'));
    rest.map(|r| r.trim_matches('/').to_string()).ok_or_else(|| not_found(p))
}

/// The list of the server's files: `[["FCopLAPD/febmp.bin", 1234], ...]`. Refused when what the
/// game cannot do without is not in it.
pub fn set_manifest(json: &str) -> Result<(), String> {
    let list: Vec<(String, u64)> = serde_json::from_str(json).map_err(|e| format!("the file list: {e}"))?;
    let mut tree = Tree::new();
    for (path, size) in &list {
        tree.add_file(path, *size);
    }
    if tree.get("FCopLAPD/febmp.bin").is_none() {
        return Err("the game data lacks FCopLAPD/febmp.bin".into());
    }
    if tree.names("FCopLAPD/Missions").is_none_or(|n| n.is_empty()) {
        return Err("the game data lacks the mission files in FCopLAPD/Missions".into());
    }
    let mut s = store();
    s.tree = tree;
    s.held.clear();
    Ok(())
}

/// A file kept from an earlier visit, put back before the game starts.
pub fn restore(path: &str, data: Vec<u8>) {
    let mut s = store();
    s.tree.add_file(path, data.len() as u64);
    s.held.insert(path.to_ascii_lowercase(), Arc::new(Mutex::new(data)));
}

/// The page's answer to a `request`.
pub fn answer(id: u32, data: Option<Vec<u8>>) {
    if let Some(a) = store().asked.get_mut(&id) {
        *a = Some(data);
    }
    ANSWERED.notify_all();
}

/// The bytes of the file the tree has at `path`, fetched if not in memory yet.
fn content(path: &str, size: u64) -> io::Result<Data> {
    let key = path.to_ascii_lowercase();
    if let Some(d) = store().held.get(&key) {
        return Ok(d.clone());
    }
    let id = {
        let mut s = store();
        s.last_id += 1;
        let id = s.last_id;
        s.asked.insert(id, None);
        id
    };
    unsafe { request(id, path.as_ptr(), path.len(), size as u32) };
    let mut s = store();
    while matches!(s.asked.get(&id), Some(None)) {
        s = ANSWERED.wait(&STORE, s, None).0;
    }
    match s.asked.remove(&id).flatten().flatten() {
        // (another thread may have fetched it meanwhile: one copy)
        Some(data) => Ok(s.held.entry(key).or_insert_with(|| Arc::new(Mutex::new(data))).clone()),
        None => Err(io::Error::other(format!("{path}: could not be fetched"))),
    }
}

#[derive(Clone, Default)]
pub struct OpenOptions {
    read: bool,
    write: bool,
    create: bool,
    create_new: bool,
    truncate: bool,
}

impl OpenOptions {
    pub fn new() -> OpenOptions {
        OpenOptions::default()
    }

    pub fn read(&mut self, on: bool) -> &mut Self {
        self.read = on;
        self
    }

    pub fn write(&mut self, on: bool) -> &mut Self {
        self.write = on;
        self
    }

    pub fn create(&mut self, on: bool) -> &mut Self {
        self.create = on;
        self
    }

    pub fn create_new(&mut self, on: bool) -> &mut Self {
        self.create_new = on;
        self
    }

    pub fn truncate(&mut self, on: bool) -> &mut Self {
        self.truncate = on;
        self
    }

    pub fn open(&self, p: impl AsRef<Path>) -> io::Result<File> {
        let p = p.as_ref();
        let path = below(p)?;
        let found = store().tree.get(&path).map(|e| (e.path.to_string(), e.size, e.dir));
        let empty = |path: &str| {
            let data = Data::default();
            let mut s = store();
            s.tree.add_file(path, 0);
            s.held.insert(path.to_ascii_lowercase(), data.clone());
            data
        };
        let mut changed = false;
        let mut emptied = |path: &str| {
            changed = true;
            empty(path)
        };
        let (data, path, size) = match found {
            Some((_, _, true)) => return Err(io::Error::other(format!("{}: a folder", p.display()))),
            Some(_) if self.create_new => return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{}: there already", p.display()))),
            Some((path, _, false)) if self.truncate && self.write => (Some(emptied(&path)), path, 0),
            Some((path, size, false)) => (None, path, size),
            None if (self.create || self.create_new) && self.write => (Some(emptied(&path)), path, 0),
            None => return Err(not_found(p)),
        };
        Ok(File { data: data.map(OnceLock::from).unwrap_or_default(), path, size, at: 0, read: self.read, write: self.write, changed })
    }
}

pub struct File {
    /// the bytes, once fetched
    data: OnceLock<Data>,
    /// below the data folder
    path: String,
    /// as the server lists it
    size: u64,
    at: u64,
    read: bool,
    write: bool,
    /// written to: kept for the next visit when closed
    changed: bool,
}

/// What was written is kept, unless the file was removed or emptied anew meanwhile.
impl Drop for File {
    fn drop(&mut self) {
        let Some(data) = self.data.get().filter(|_| self.changed) else { return };
        let path = {
            let s = store();
            let there = s.held.get(&self.path.to_ascii_lowercase()).is_some_and(|held| Arc::ptr_eq(held, data));
            // (as the tree has it: one name for a file, however the game spells it)
            s.tree.get(&self.path).filter(|_| there).map(|e| e.path.to_string())
        };
        if let Some(path) = path {
            let data = bytes(data);
            unsafe { keep(path.as_ptr(), path.len(), data.as_ptr(), data.len()) };
        }
    }
}

impl File {
    /// The file's bytes, fetched now if they were not: the thread waits.
    fn data(&self) -> io::Result<&Data> {
        if let Some(data) = self.data.get() {
            return Ok(data);
        }
        let data = content(&self.path, self.size)?;
        Ok(self.data.get_or_init(|| data))
    }

    /// Fetch a shared file's bytes without holding its lock: another thread may want it
    /// meanwhile, and in the browser cannot wait for a lock.
    pub fn fetch(file: &Mutex<File>) -> io::Result<()> {
        let (path, size) = {
            let file = file.lock().unwrap_or_else(|e| e.into_inner());
            if file.data.get().is_some() {
                return Ok(());
            }
            (file.path.clone(), file.size)
        };
        let data = content(&path, size)?;
        file.lock().unwrap_or_else(|e| e.into_inner()).data.get_or_init(|| data);
        Ok(())
    }

    pub fn open(p: impl AsRef<Path>) -> io::Result<File> {
        OpenOptions::new().read(true).open(p)
    }

    pub fn create(p: impl AsRef<Path>) -> io::Result<File> {
        OpenOptions::new().write(true).create(true).truncate(true).open(p)
    }

    /// (memory is all there is to write to)
    pub fn sync_all(&self) -> io::Result<()> {
        Ok(())
    }

    pub fn set_len(&mut self, length: u64) -> io::Result<()> {
        if !self.write {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        bytes(self.data()?).resize(length as usize, 0);
        self.changed = true;
        store().tree.add_file(&self.path, length);
        Ok(())
    }
}

impl Read for File {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !self.read {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let data = self.data()?.clone();
        let data = bytes(&data);
        let from = (self.at as usize).min(data.len());
        let n = buf.len().min(data.len() - from);
        buf[..n].copy_from_slice(&data[from..from + n]);
        self.at += n as u64;
        Ok(n)
    }
}

impl Write for File {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if !self.write {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let data = self.data()?.clone();
        let length = {
            let mut data = bytes(&data);
            let (from, to) = (self.at as usize, self.at as usize + buf.len());
            if data.len() < to {
                data.resize(to, 0);
            }
            data[from..to].copy_from_slice(buf);
            data.len()
        };
        self.at += buf.len() as u64;
        self.changed = true;
        store().tree.add_file(&self.path, length as u64);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for File {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let length = self.data.get().map_or(self.size, |data| bytes(data).len() as u64);
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(d) => self.at.checked_add_signed(d),
            SeekFrom::End(d) => length.checked_add_signed(d),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

/// The server's path (below the data folder) of the file beside `p` with another extension, if
/// there is one.
pub fn beside(p: &Path, extension: &str) -> Option<String> {
    let path = below(&p.with_extension(extension)).ok()?;
    store().tree.get(&path).filter(|e| !e.dir).map(|e| e.path.to_string())
}

pub fn read(p: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    File::open(p)?.read_to_end(&mut out)?;
    Ok(out)
}

pub fn read_to_string(p: impl AsRef<Path>) -> io::Result<String> {
    String::from_utf8(read(p)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn write(p: impl AsRef<Path>, data: impl AsRef<[u8]>) -> io::Result<()> {
    File::create(p)?.write_all(data.as_ref())
}

pub fn remove_file(p: impl AsRef<Path>) -> io::Result<()> {
    let p = p.as_ref();
    let path = below(p)?;
    let mut s = store();
    let there = s.tree.get(&path).map(|e| e.path.to_string());
    if !s.tree.remove(&path) {
        return Err(not_found(p));
    }
    s.held.remove(&path.to_ascii_lowercase());
    if let Some(path) = there {
        unsafe { forget(path.as_ptr(), path.len()) };
    }
    Ok(())
}

pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    let data = read(from.as_ref())?;
    write(to, data)?;
    remove_file(from)
}

/// Folders are there when something is in them.
pub fn create_dir_all(p: impl AsRef<Path>) -> io::Result<()> {
    below(p.as_ref()).map(|_| ())
}

pub struct DirEntry {
    path: PathBuf,
    name: OsString,
}

impl DirEntry {
    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }

    pub fn file_name(&self) -> OsString {
        self.name.clone()
    }
}

pub fn read_dir(p: impl AsRef<Path>) -> io::Result<std::vec::IntoIter<io::Result<DirEntry>>> {
    let p = p.as_ref();
    let path = below(p)?;
    let s = store();
    let names = s.tree.names(&path).ok_or_else(|| not_found(p))?;
    let entries: Vec<io::Result<DirEntry>> = names.into_iter().map(|n| Ok(DirEntry { path: p.join(n), name: n.into() })).collect();
    Ok(entries.into_iter())
}

fn dir_there(p: &Path) -> Option<bool> {
    let path = below(p).ok()?;
    store().tree.get(&path).map(|e| e.dir)
}

pub fn exists(p: &Path) -> bool {
    dir_there(p).is_some()
}

pub fn is_dir(p: &Path) -> bool {
    dir_there(p) == Some(true)
}

pub fn is_file(p: &Path) -> bool {
    dir_there(p) == Some(false)
}
