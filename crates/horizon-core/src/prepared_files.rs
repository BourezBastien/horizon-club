//! `horizon-data.bin`: the prepared folder's small files in one file.
//!
//! A start reads about 22,000 files of the prepared folder (recipes, tags,
//! models, textures...). Each costs a path lookup and an open, a seek on a hard
//! disk and, on Windows, a Defender scan: about 1 ms a file after a signature
//! update, over a minute at the first start (#1961). This file holds the same
//! bytes, written from the folder itself on the owner's machine (never
//! published), and is read through one open handle.
//!
//! A reader asks it first and falls back to the folder for what it doesn't hold
//! (sounds, the top-level tables), and for everything when it is missing,
//! written for another folder (a resource pack's or a content mod's mirror of
//! this one), from another preparation (its copy of `horizon-resources.json`
//! differs), or damaged. `HORIZON_NO_DATA_FILE=1` turns it off.
//!
//! The file is written for one folder, and serves it whatever name that folder
//! is reached by. On a network share one folder has several: the share's own
//! name, a drive mapped to it, the server's address, a name local to the
//! server. Read by another spelling than it was written with, the same 22,000
//! files were opened again, over the network. So the file keeps the folder's
//! identity too ([`Folder`]), and a reader that finds the same folder uses the
//! file. A file of version 2 keeps its path alone, byte for byte.
//!
//! From another computer, the file is read whole at its opening: there each
//! of a start's 22,000 small reads is a round trip, ten times as long as on a
//! disk; read once, the start takes as long as on one.
//!
//! A start also lists the folder (every kind of resource is asked for its
//! files) and stamps each texture (a cache is kept while they are the same):
//! both asked the disk for every folder and file again, about 88,000 requests
//! to a file server for one start by a share's name. So the file names the
//! files it leaves on the disk too (the sounds), each with no bytes and
//! [`LEFT`] for its data offset: a listing of a folder under its folders is
//! answered from the file ([`listed`]), and a file it gives is stamped by the
//! file itself ([`PreparedFiles::fingerprint`]).
//!
//! Layout, little-endian, every part 8-aligned:
//! - `HZDATA\0\0`, the version (u32), the file count (u32), the lengths (u64)
//!   of the root's path, of `horizon-resources.json` and of the name pool;
//! - (version 3 and later) the root folder's identity: three numbers (u64
//!   each), zeros when the file system gives none;
//! - the root's canonical path and the bytes of `horizon-resources.json`;
//! - the entries, in name order: name offset (u32) and length (u32) in the
//!   pool, data offset (u64, from the start of the file) and length (u64); a
//!   file left on the disk (version 4 and later) has [`LEFT`] for its offset;
//! - the name pool: `/`-separated paths from the root;
//! - the files' bytes, those the file gives, in their order among the entries.
use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufWriter, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::SystemTime,
};

/// The file, in the prepared folder's root.
pub const FILE_NAME: &str = "horizon-data.bin";
/// The file it checks its preparation against.
const SOURCE: &str = "horizon-resources.json";
/// The folders it holds, with their subfolders: the resources, and the
/// structure templates world generation loads one by one.
const FOLDERS: [&str; 3] = ["data", "assets", "worldgen/structure"];
const MAGIC: [u8; 8] = *b"HZDATA\0\0";
/// 4: the file names the files it leaves on the disk too ([`LEFT`]).
const VERSION: u32 = 4;
/// 3: the root folder's identity joined its path ([`Folder`]).
const VERSION_IDENTITY: u32 = 3;
/// A file of version 2 (`worldgen/structure` in, the root's path alone) is read as well.
const VERSION_PATH: u32 = 2;
const HEADER: usize = 40;
/// What version 3 adds after the header: the root folder's identity, three numbers.
const IDENTITY: usize = 24;
const ENTRY: usize = 24;
/// The data offset of an entry naming a file the folder keeps (a sound): the
/// file says the file is there, and gives nothing for it.
const LEFT: u64 = u64::MAX;

/// Whether `name` (from the root) is a file this holds: under its folders,
/// and not a sound (hundreds of MB, read one at a time while playing).
fn holds_file(name: &str) -> bool {
    holds_folder(name) && !name.ends_with(".ogg")
}

/// Whether `dir` (from the root) is one of the folders this holds, or under one.
fn holds_folder(dir: &str) -> bool {
    FOLDERS
        .iter()
        .any(|f| dir == *f || dir.strip_prefix(f).is_some_and(|r| r.starts_with('/')))
}

struct Entry {
    name: (u32, u32),
    data: (u64, u64),
}

/// A folder's identity, as its file system gives it without asking the folder's
/// name: one folder keeps it under every name it is reached by, and a copy or
/// a mirror of it has another. On Unix, its device and its own number. On
/// Windows, where a folder's number is had only through the system's own
/// interfaces, the times its three top-level folders were created: a copy
/// makes new folders, at another time, and a renamed or shared folder is still
/// the one it was. Not the root's own time: writing this file changes it, on
/// a file system that keeps no creation time and answers the last write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Folder(u64, u64, u64);

/// The folders whose creation times are a root's identity on Windows.
const IDENTITY_FOLDERS: [&str; 3] = ["data", "assets", "worldgen"];

impl Folder {
    /// What no folder is: a file system that gives none, or the same to all.
    const NONE: Self = Self(0, 0, 0);

    /// `root`'s identity, when its file system gives it one.
    fn of(root: &Path) -> Option<Self> {
        folder_of(root).filter(|folder| *folder != Self::NONE)
    }

    /// The identity as the file keeps it.
    fn in_bytes(bytes: &[u8]) -> Self {
        let number = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        Self(number(0), number(8), number(16))
    }
}

#[cfg(windows)]
fn folder_of(root: &Path) -> Option<Folder> {
    use std::os::windows::fs::MetadataExt;
    let created = |folder: &str| {
        fs::metadata(root.join(folder))
            .ok()
            .map(|meta| meta.creation_time())
    };
    let [data, assets, worldgen] = IDENTITY_FOLDERS.map(created);
    let folder = Folder(data?, assets?, worldgen?);
    // A file system that keeps no creation time gives none.
    (folder.0 != 0 && folder.1 != 0 && folder.2 != 0).then_some(folder)
}

#[cfg(unix)]
fn folder_of(root: &Path) -> Option<Folder> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::metadata(root).ok()?;
    Some(Folder(meta.dev(), meta.ino(), 0))
}

#[cfg(not(any(windows, unix)))]
fn folder_of(_root: &Path) -> Option<Folder> {
    None
}

/// Whether a file was written for the folder at `canonical`: for its folder,
/// found again whatever its name; else for its name alone (a file of version
/// 2, a folder whose file system gives no identity).
fn written_for(folder: Folder, path: &[u8], canonical: &Path) -> bool {
    if Folder::of(canonical).is_some_and(|now| now == folder) {
        return true;
    }
    path == canonical.as_os_str().as_encoded_bytes()
}

/// Whether a canonical path names a folder of another computer: Windows
/// spells a network share's `\\?\UNC\…`. A disk's is `\\?\C:\…`.
fn on_another_computer(canonical: &Path) -> bool {
    canonical
        .as_os_str()
        .as_encoded_bytes()
        .starts_with(br"\\?\UNC\")
}

/// The most read whole ([`PreparedFiles::whole`]).
const WHOLE_MOST: u64 = 1 << 30;

/// An open `horizon-data.bin`.
pub struct PreparedFiles {
    file: File,
    /// The file's bytes when they were read whole: from another computer,
    /// where each of a start's 22,000 small reads is a round trip.
    whole: Option<Vec<u8>>,
    names: Box<str>,
    entries: Box<[Entry]>,
    /// The file's own length and last write: what the files it gives are stamped by.
    own: (u64, Option<SystemTime>),
    /// Whether the file names the files it leaves on the disk too ([`PreparedFiles::listed`]).
    lists_left: bool,
}

impl PreparedFiles {
    fn name(&self, entry: &Entry) -> &str {
        &self.names[entry.name.0 as usize..][..entry.name.1 as usize]
    }
    /// The bytes of `name` (`/`-separated, from the root); `None` when this
    /// doesn't hold it (read it from the folder).
    pub fn read(&self, name: &str) -> Option<io::Result<Vec<u8>>> {
        self.read_head(name, u64::MAX)
    }
    /// At most the first `max` bytes of `name`, as [`PreparedFiles::read`].
    pub fn read_head(&self, name: &str, max: u64) -> Option<io::Result<Vec<u8>>> {
        let i = self
            .entries
            .binary_search_by(|e| self.name(e).cmp(name))
            .ok()?;
        let (offset, len) = self.entries[i].data;
        if offset == LEFT {
            return None;
        }
        let mut bytes = vec![0; len.min(max) as usize];
        if let Some(whole) = &self.whole {
            let at = offset as usize;
            let end = at + bytes.len();
            bytes.copy_from_slice(&whole[at..end]);
            return Some(Ok(bytes));
        }
        Some(read_at(&self.file, &mut bytes, offset).map(|()| bytes))
    }
    /// The files under `dir` (`/`-separated, from the root) and its
    /// subfolders, in name order, by their names from the root; `None` when
    /// this doesn't hold that folder or has no file in it (list the folder).
    pub fn list(&self, dir: &str) -> Option<Vec<&str>> {
        if !holds_folder(dir) {
            return None;
        }
        let prefix = format!("{dir}/");
        let start = self
            .entries
            .partition_point(|e| self.name(e) < prefix.as_str());
        let names: Vec<&str> = self.entries[start..]
            .iter()
            .map(|e| self.name(e))
            .take_while(|n| n.starts_with(&prefix))
            .collect();
        (!names.is_empty()).then_some(names)
    }
    /// What [`Self::list`] holds, with the files the folder keeps, when the file names
    /// those too: a folder's whole listing, without asking the disk for it. `None` when
    /// it doesn't, or has nothing under `dir` (walk the folder).
    pub fn listed(&self, dir: &str) -> Option<Vec<String>> {
        if !self.lists_left {
            return None;
        }
        let names = self.list(dir)?;
        Some(names.into_iter().map(str::to_owned).collect())
    }
    /// What a cache made of `name`'s bytes is keyed to: the name, its length and the
    /// stamp of this file, so that the cache holds while the file gives the same. `None`
    /// for a file the folder gives.
    pub fn fingerprint(&self, name: &str) -> Option<u64> {
        let i = self
            .entries
            .binary_search_by(|e| self.name(e).cmp(name))
            .ok()?;
        let (offset, len) = self.entries[i].data;
        (offset != LEFT).then(|| {
            let mut hash = DefaultHasher::new();
            (name, len, self.own).hash(&mut hash);
            hash.finish()
        })
    }
    /// `root`'s file, read whole when the folder is on another computer.
    fn open(root: &Path) -> io::Result<Option<Self>> {
        let read_whole =
            fs::canonicalize(root).is_ok_and(|canonical| on_another_computer(&canonical));
        Self::open_as(root, read_whole)
    }

    /// [`Self::open`], the file read whole when `read_whole`.
    fn open_as(root: &Path, read_whole: bool) -> io::Result<Option<Self>> {
        let path = root.join(FILE_NAME);
        // A mirror's link to another root's file.
        if fs::symlink_metadata(&path)?.file_type().is_symlink() {
            return Ok(None);
        }
        let mut file = File::open(&path)?;
        let meta = file.metadata()?;
        let size = meta.len();
        let mut header = [0; HEADER];
        file.read_exact(&mut header)?;
        let u32_at = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
        let u64_at = |at: usize| u64::from_le_bytes(header[at..at + 8].try_into().unwrap());
        if header[..8] != MAGIC {
            return Ok(None);
        }
        // After the header: version 3 names its root's folder before its path.
        let (identity_len, lists_left) = match u32_at(8) {
            VERSION => (IDENTITY as u64, true),
            VERSION_IDENTITY => (IDENTITY as u64, false),
            VERSION_PATH => (0, false),
            _ => return Ok(None),
        };
        let (count, root_len, source_len, pool_len) =
            (u32_at(12) as u64, u64_at(16), u64_at(24), u64_at(32));
        let index_len = count * ENTRY as u64;
        let index_end = HEADER as u64
            + identity_len
            + pad(root_len)
            + pad(source_len)
            + index_len
            + pad(pool_len);
        if index_end > size {
            return Ok(None);
        }
        let mut index = vec![0; (index_end - HEADER as u64) as usize];
        file.read_exact(&mut index)?;
        let (written_folder, rest) = index.split_at(identity_len as usize);
        let written_folder = if identity_len == 0 {
            Folder::NONE
        } else {
            Folder::in_bytes(written_folder)
        };
        let (written_root, rest) = rest.split_at(pad(root_len) as usize);
        let (source, rest) = rest.split_at(pad(source_len) as usize);
        let (raw_entries, pool) = rest.split_at(index_len as usize);
        let canonical = fs::canonicalize(root)?;
        if !written_for(
            written_folder,
            &written_root[..root_len as usize],
            &canonical,
        ) || source[..source_len as usize] != *fs::read(root.join(SOURCE))?
        {
            return Ok(None);
        }
        let Ok(names) = std::str::from_utf8(&pool[..pool_len as usize]) else {
            return Ok(None);
        };
        let entries: Box<[Entry]> = raw_entries
            .as_chunks::<ENTRY>()
            .0
            .iter()
            .map(|e| {
                let at = |i: usize, n: usize| {
                    let mut b = [0; 8];
                    b[..n].copy_from_slice(&e[i..i + n]);
                    u64::from_le_bytes(b)
                };
                Entry {
                    name: (at(0, 4) as u32, at(4, 4) as u32),
                    data: (at(8, 8), at(16, 8)),
                }
            })
            .collect();
        let mut files = Self {
            file,
            whole: None,
            names: names.into(),
            entries,
            own: (size, meta.modified().ok()),
            lists_left,
        };
        // Every name in the pool, in strict order; every file's bytes inside the
        // file (a file left on the disk has none).
        let mut last: Option<&str> = None;
        for e in files.entries.iter() {
            let (at, len) = (e.name.0 as usize, e.name.1 as usize);
            let name = files.names.get(at..at + len);
            let in_file = e.data.0 == LEFT
                || e.data
                    .0
                    .checked_add(e.data.1)
                    .is_some_and(|end| end <= size);
            if name.is_none_or(|n| last.is_some_and(|l| l >= n)) || !in_file {
                return Ok(None);
            }
            last = name;
        }
        // From another computer, read whole, one request: a start makes about
        // 22,000 small reads, and there each took ten times as long as on a disk.
        if read_whole && size <= WHOLE_MOST {
            let mut bytes = Vec::with_capacity(size as usize);
            files.file.rewind()?;
            files.file.read_to_end(&mut bytes)?;
            files.whole = Some(bytes);
        }
        Ok(Some(files))
    }
}

/// `root`'s file, opened once per process; `None` when it has no usable one.
pub fn open(root: &Path) -> Option<Arc<PreparedFiles>> {
    type Opened = Vec<(PathBuf, Option<Arc<PreparedFiles>>)>;
    static OPENED: Mutex<Opened> = Mutex::new(Vec::new());
    let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, files)) = opened.iter().find(|(r, _)| r == root) {
        return files.clone();
    }
    let files = if std::env::var_os("HORIZON_NO_DATA_FILE").is_some() {
        None
    } else {
        match PreparedFiles::open(root) {
            Ok(files) => files.map(Arc::new),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => {
                eprintln!("Horizon: {} not used: {e}", root.join(FILE_NAME).display());
                None
            }
        }
    };
    opened.push((root.to_owned(), files.clone()));
    files
}

/// The file holding `path` (a file or folder under a prepared root) and
/// `path` from that root; `None` when no root above it has a usable file.
pub fn find(path: &Path) -> Option<(Arc<PreparedFiles>, String)> {
    path.ancestors().skip(1).find_map(|root| {
        // Only a root holding one of the folders: no lookup for other paths.
        let rel = path.strip_prefix(root).ok()?;
        let rel = rel.to_str()?.replace(std::path::MAIN_SEPARATOR, "/");
        holds_folder(&rel).then_some(())?;
        Some((open(root)?, rel))
    })
}

/// `path`'s bytes: from its prepared root's data file when that holds it,
/// where a file the data file doesn't have is missing (`NotFound`, without
/// asking the disk: a texture's `.mcmeta` or LabPBR maps, mostly absent);
/// else from the disk.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    match find(path) {
        Some((files, rel)) if holds_file(&rel) => files
            .read(&rel)
            .unwrap_or_else(|| Err(io::ErrorKind::NotFound.into())),
        _ => fs::read(path),
    }
}

/// The files under `dir` (a folder of a prepared root) and its subfolders, as
/// `/`-separated paths from `dir` in name order, from the root's data file
/// without listing the disk: empty when it holds none there. `None` when no
/// data file holds `dir` (walk the folder).
pub fn files_under(dir: &Path) -> Option<Vec<String>> {
    let (files, rel) = find(dir)?;
    let names = files.list(&rel).unwrap_or_default();
    Some(
        names
            .into_iter()
            .map(|name| name[rel.len() + 1..].to_owned())
            .collect(),
    )
}

/// The files under `dir` and its subfolders, named from the root, when a data file
/// that names what it leaves on the disk holds that folder: the folder's whole
/// listing, without the disk. `None` otherwise (walk the folder).
pub fn listed(dir: &Path) -> Option<Vec<String>> {
    let (files, rel) = find(dir)?;
    files.listed(&rel)
}

/// The stamp of `path` in its prepared root's data file
/// ([`PreparedFiles::fingerprint`]): `None` when no file holds it.
pub fn fingerprint(path: &Path) -> Option<u64> {
    let (files, rel) = find(path)?;
    files.fingerprint(&rel)
}

/// At most the first `max` bytes of `path`, from where [`read`] takes them:
/// a header, without reading the whole file.
pub fn read_head(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    match find(path) {
        Some((files, rel)) if holds_file(&rel) => files
            .read_head(&rel, max)
            .unwrap_or_else(|| Err(io::ErrorKind::NotFound.into())),
        _ => {
            let mut bytes = Vec::new();
            io::Read::read_to_end(&mut io::Read::take(File::open(path)?, max), &mut bytes)?;
            Ok(bytes)
        }
    }
}

/// [`read`] as UTF-8 text.
pub fn read_to_string(path: &Path) -> io::Result<String> {
    String::from_utf8(read(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Write `root`'s file from its folders: through a temporary file renamed
/// into place, so a reader sees the old file or the new one. Nothing is
/// written for a root without `horizon-resources.json`.
pub fn write(root: &Path) -> io::Result<()> {
    write_with_readers(root, 1)
}

/// [`write`], reading the folders' files on `readers` threads: a virus scanner
/// delays each file's first open, and scans several at once when several are
/// asked for. The threads run at normal priority: not for a game being played.
pub fn write_with_readers(root: &Path, readers: usize) -> io::Result<()> {
    let source = fs::read(root.join(SOURCE))?;
    let canonical = fs::canonicalize(root)?;
    let root_bytes = canonical.as_os_str().as_encoded_bytes();
    let identity = folder_of(root).unwrap_or(Folder::NONE);
    let mut files = Vec::new();
    for folder in FOLDERS {
        walk(&root.join(folder), folder, &mut files)?;
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let pool_len: usize = files.iter().map(|(n, _, _)| n.len()).sum();
    let data_start = HEADER as u64
        + IDENTITY as u64
        + pad(root_bytes.len() as u64)
        + pad(source.len() as u64)
        + (files.len() * ENTRY) as u64
        + pad(pool_len as u64);
    let tmp = root.join(format!("{FILE_NAME}.{}.tmp", std::process::id()));
    remove_abandoned(root);
    let result = (|| {
        let mut out = BufWriter::new(File::create(&tmp)?);
        out.write_all(&MAGIC)?;
        out.write_all(&VERSION.to_le_bytes())?;
        out.write_all(
            &u32::try_from(files.len())
                .map_err(io::Error::other)?
                .to_le_bytes(),
        )?;
        for len in [root_bytes.len(), source.len(), pool_len] {
            out.write_all(&(len as u64).to_le_bytes())?;
        }
        out.write_all(&identity.0.to_le_bytes())?;
        out.write_all(&identity.1.to_le_bytes())?;
        out.write_all(&identity.2.to_le_bytes())?;
        write_padded(&mut out, root_bytes)?;
        write_padded(&mut out, &source)?;
        let (mut name_at, mut data_at) = (0u32, data_start);
        for (name, _, len) in &files {
            // A file the folder keeps (a sound) is named, with no bytes of its own.
            let data = if holds_file(name) {
                let at = data_at;
                data_at += len;
                at
            } else {
                LEFT
            };
            out.write_all(&name_at.to_le_bytes())?;
            out.write_all(&(name.len() as u32).to_le_bytes())?;
            out.write_all(&data.to_le_bytes())?;
            out.write_all(&len.to_le_bytes())?;
            name_at += name.len() as u32;
        }
        write_padded(
            &mut out,
            files
                .iter()
                .flat_map(|(n, _, _)| n.bytes())
                .collect::<Vec<_>>()
                .as_slice(),
        )?;
        // The bytes of the files the file gives, in their order among all the files.
        let given: Vec<&(String, PathBuf, u64)> = files
            .iter()
            .filter(|(name, _, _)| holds_file(name))
            .collect();
        for batch in given.chunks(READ_BATCH) {
            for bytes in read_listed(batch, readers)? {
                out.write_all(&bytes)?;
            }
        }
        out.into_inner()
            .map_err(io::IntoInnerError::into_error)?
            .sync_all()?;
        fs::rename(&tmp, root.join(FILE_NAME))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// How many files [`write_with_readers`] holds in memory at once.
const READ_BATCH: usize = 512;

/// `files`' bytes in their order, read on `readers` threads.
fn read_listed(files: &[&(String, PathBuf, u64)], readers: usize) -> io::Result<Vec<Vec<u8>>> {
    if readers <= 1 {
        return files.iter().map(|file| read_listed_file(file)).collect();
    }
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..readers)
            .map(|_| {
                scope.spawn(|| -> io::Result<Vec<(usize, Vec<u8>)>> {
                    let mut read = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(file) = files.get(at) else {
                            return Ok(read);
                        };
                        read.push((at, read_listed_file(file)?));
                    }
                })
            })
            .collect();
        let mut bytes = vec![Vec::new(); files.len()];
        for worker in workers {
            let read = worker
                .join()
                .map_err(|_| io::Error::other("a reader stopped"))??;
            for (at, file) in read {
                bytes[at] = file;
            }
        }
        Ok(bytes)
    })
}

fn read_listed_file((_, path, len): &(String, PathBuf, u64)) -> io::Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    // Changed since it was listed: the offsets would be wrong.
    if bytes.len() as u64 != *len {
        return Err(io::Error::other(format!("{} changed", path.display())));
    }
    Ok(bytes)
}

/// Removes the temporary files of writers that stopped midway (the game or the
/// launcher closed). One still being written on Windows can't be removed; on
/// Unix its writer's rename fails, and a later start writes the file.
fn remove_abandoned(root: &Path) {
    let prefix = format!("{FILE_NAME}.");
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if name
            .to_str()
            .is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".tmp"))
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The files under `dir` (named `name` from the root), with their paths and sizes:
/// those the file gives and those it leaves on the disk.
fn walk(dir: &Path, name: &str, out: &mut Vec<(String, PathBuf, u64)>) -> io::Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        let Some(file_name) = entry.file_name().to_str().map(str::to_owned) else {
            // A name a reader of the file couldn't ask for: list the folder instead.
            return Err(io::Error::other(format!("{} is not UTF-8", path.display())));
        };
        let child = format!("{name}/{file_name}");
        let meta = fs::metadata(&path)?;
        if meta.is_dir() {
            walk(&path, &child, out)?;
        } else {
            out.push((child, path, meta.len()));
        }
    }
    Ok(())
}

fn pad(len: u64) -> u64 {
    len.next_multiple_of(8)
}

fn write_padded(out: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    out.write_all(bytes)?;
    out.write_all(&[0; 8][..(pad(bytes.len() as u64) as usize - bytes.len())])
}

#[cfg(unix)]
fn read_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, buf, offset)
}
#[cfg(windows)]
fn read_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
    while !buf.is_empty() {
        match std::os::windows::fs::FileExt::seek_read(file, buf, offset) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => {
                buf = &mut buf[n..];
                offset += n as u64;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
#[cfg(not(any(unix, windows)))]
fn read_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _held = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut file = file;
    file.seek(io::SeekFrom::Start(offset))?;
    file.read_exact(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A prepared root with a few files, as `horizon-prepare` leaves it.
    fn root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("hz-prepared-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (name, bytes) in [
            (SOURCE, &b"{\"client_sha256\":\"a\"}"[..]),
            ("data/minecraft/recipe/stick.json", b"{\"stick\":1}"),
            ("data/minecraft/recipe/brewing/awkward.json", b"{}"),
            ("data/minecraft/tags/item/logs.json", b"[1,2,3]"),
            ("assets/minecraft/textures/block/stone.png", b"\x89PNG..."),
            ("assets/minecraft/sounds/ambient/cave1.ogg", b"OggS"),
            (
                "worldgen/structure/minecraft/fossil/spine_1.nbt",
                b"\x1f\x8b",
            ),
            ("worldgen/biomes.json", b"{}"),
            ("facts.json", b"{}"),
        ] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        root
    }

    /// A writer that stopped midway leaves its temporary file: the next write
    /// removes it, and nothing else.
    #[test]
    fn a_write_removes_what_a_stopped_writer_left() {
        let root = root("abandoned");
        let left = root.join(format!("{FILE_NAME}.1.tmp"));
        let other = root.join("other.tmp");
        fs::write(&left, b"cut short").unwrap();
        fs::write(&other, b"not ours").unwrap();
        write(&root).unwrap();
        assert!(!left.exists());
        assert!(other.exists());
        assert!(PreparedFiles::open(&root).unwrap().is_some());
        fs::remove_dir_all(&root).unwrap();
    }

    /// Several readers write the same file as one, past a batch's worth of files.
    #[test]
    fn readers_write_the_file_one_reader_writes() {
        let root = root("readers");
        for at in 0..READ_BATCH + 3 {
            let name = root.join(format!("data/minecraft/recipe/r{at}.json"));
            fs::write(name, format!("{{\"at\":{at}}}")).unwrap();
        }
        write(&root).unwrap();
        let one = fs::read(root.join(FILE_NAME)).unwrap();
        write_with_readers(&root, 4).unwrap();
        assert!(one == fs::read(root.join(FILE_NAME)).unwrap());
        fs::remove_dir_all(&root).unwrap();
    }

    /// A file that can't be read is an error however many readers there are.
    #[test]
    fn a_reader_error_stops_the_write() {
        let root = root("reader-error");
        let gone = root.join("gone");
        let listed = ("gone".to_owned(), gone, 1);
        let listed = [&listed];
        assert!(read_listed(&listed, 1).is_err());
        assert!(read_listed(&listed, 4).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    /// Every file of its folders reads back as the folder has it; the sounds
    /// and the top-level tables are left to the folder.
    #[test]
    fn the_file_reads_and_lists_what_the_folders_hold() {
        let root = root("reads");
        write(&root).unwrap();
        let files = PreparedFiles::open(&root).unwrap().unwrap();
        for name in [
            "data/minecraft/recipe/stick.json",
            "data/minecraft/recipe/brewing/awkward.json",
            "data/minecraft/tags/item/logs.json",
            "assets/minecraft/textures/block/stone.png",
        ] {
            assert_eq!(
                files.read(name).unwrap().unwrap(),
                fs::read(root.join(name)).unwrap()
            );
        }
        assert!(
            files
                .read("assets/minecraft/sounds/ambient/cave1.ogg")
                .is_none()
        );
        // Named all the same, so that the folder is listed without the disk.
        assert_eq!(
            files.listed("assets/minecraft/sounds"),
            Some(vec!["assets/minecraft/sounds/ambient/cave1.ogg".to_owned()])
        );
        assert!(files.read("facts.json").is_none());
        assert!(files.read("worldgen/biomes.json").is_none());
        assert_eq!(
            files
                .read("worldgen/structure/minecraft/fossil/spine_1.nbt")
                .unwrap()
                .unwrap(),
            b"\x1f\x8b"
        );
        assert!(files.read("data/minecraft/recipe/missing.json").is_none());
        assert_eq!(
            files.list("data/minecraft/recipe").unwrap(),
            [
                "data/minecraft/recipe/brewing/awkward.json",
                "data/minecraft/recipe/stick.json"
            ]
        );
        // `recipe` is not a prefix of `recipes`.
        assert!(files.list("data/minecraft/recipes").is_none());
        assert!(files.list("worldgen").is_none());
        let _ = fs::remove_dir_all(&root);
    }

    /// A folder is listed from the file, sounds with the rest, and a file the file
    /// gives is stamped by the file: nothing of it asked of the disk. A file of
    /// version 3 names no sound and stamps nothing.
    #[test]
    fn a_folder_is_listed_and_its_files_stamped_by_the_file() {
        let root = root("listed");
        write(&root).unwrap();
        let files = PreparedFiles::open(&root).unwrap().unwrap();
        assert_eq!(
            files.listed("assets"),
            Some(vec![
                "assets/minecraft/sounds/ambient/cave1.ogg".to_owned(),
                "assets/minecraft/textures/block/stone.png".to_owned(),
            ])
        );
        assert!(files.listed("facts.json").is_none());
        assert_eq!(
            listed(&root.join("assets/minecraft/sounds")),
            Some(vec!["assets/minecraft/sounds/ambient/cave1.ogg".to_owned()])
        );
        let texture = "assets/minecraft/textures/block/stone.png";
        let stamp = fingerprint(&root.join(texture)).unwrap();
        assert_eq!(files.fingerprint(texture), Some(stamp));
        assert!(
            files
                .fingerprint("assets/minecraft/sounds/ambient/cave1.ogg")
                .is_none()
        );
        // Changed on the folder since, it is still what the file gives, and stamped the same.
        fs::write(root.join(texture), b"changed on the disk").unwrap();
        assert_eq!(read(&root.join(texture)).unwrap(), b"\x89PNG...");
        assert_eq!(fingerprint(&root.join(texture)), Some(stamp));
        // Written again, the file gives the new bytes, under another stamp.
        write(&root).unwrap();
        let again = PreparedFiles::open(&root).unwrap().unwrap();
        assert_eq!(
            again.read(texture).unwrap().unwrap(),
            b"changed on the disk"
        );
        assert_ne!(again.fingerprint(texture), Some(stamp));
        // A file of version 3: read for its folder, naming nothing it leaves.
        let file = root.join(FILE_NAME);
        let mut old = fs::read(&file).unwrap();
        old[8..12].copy_from_slice(&VERSION_IDENTITY.to_le_bytes());
        fs::write(&file, &old).unwrap();
        let old = PreparedFiles::open(&root)
            .unwrap()
            .expect("a file of version 3");
        assert_eq!(old.read(texture).unwrap().unwrap(), b"changed on the disk");
        assert!(old.listed("assets").is_none());
        assert!(
            old.read("assets/minecraft/sounds/ambient/cave1.ogg")
                .is_none()
        );
        let _ = fs::remove_dir_all(&root);
    }

    /// A file from another preparation, damaged, or a link from another
    /// root's mirror is not used: the folder is read instead.
    #[test]
    fn a_file_that_does_not_match_its_root_is_not_used() {
        let root = root("stale");
        write(&root).unwrap();
        fs::write(root.join(SOURCE), b"{\"client_sha256\":\"b\"}").unwrap();
        assert!(
            PreparedFiles::open(&root).unwrap().is_none(),
            "another preparation"
        );

        write(&root).unwrap();
        let bin = root.join(FILE_NAME);
        let bytes = fs::read(&bin).unwrap();
        fs::write(&bin, &bytes[..bytes.len() - 3]).unwrap();
        assert!(PreparedFiles::open(&root).unwrap().is_none(), "cut short");

        write(&root).unwrap();
        // A mirror of the root (a resource pack's, a content mod's) holding a
        // copy of its file and its horizon-resources.json.
        let mirror =
            std::env::temp_dir().join(format!("hz-prepared-mirror-{}", std::process::id()));
        let _ = fs::remove_dir_all(&mirror);
        fs::create_dir_all(&mirror).unwrap();
        fs::copy(&bin, mirror.join(FILE_NAME)).unwrap();
        fs::copy(root.join(SOURCE), mirror.join(SOURCE)).unwrap();
        assert!(
            PreparedFiles::open(&mirror).unwrap().is_none(),
            "another root's copy"
        );
        #[cfg(unix)]
        {
            fs::remove_file(mirror.join(FILE_NAME)).unwrap();
            std::os::unix::fs::symlink(&bin, mirror.join(FILE_NAME)).unwrap();
            assert!(
                PreparedFiles::open(&mirror).unwrap().is_none(),
                "another root's link"
            );
        }
        let _ = fs::remove_dir_all(&mirror);
        let _ = fs::remove_dir_all(&root);
    }

    /// `root`, by another name: the same folder, renamed. On Windows a virus
    /// scanner may still hold the folder a moment after a file of it was
    /// written: the rename is tried again until it lets go.
    fn renamed(root: &Path, tag: &str) -> PathBuf {
        let elsewhere =
            std::env::temp_dir().join(format!("hz-prepared-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&elsewhere);
        let mut waits = 0;
        loop {
            match fs::rename(root, &elsewhere) {
                Ok(()) => break,
                Err(e) if waits < 40 => {
                    waits += 1;
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    eprintln!("Horizon: {e}");
                }
                Err(e) => panic!("{e}"),
            }
        }
        elsewhere
    }

    /// One folder serves its file whatever name it is reached by: on a share,
    /// the share's own name, a drive mapped to it and the server's address.
    /// Renamed after its file was written, the path written is no longer its,
    /// and its file is used all the same.
    #[test]
    fn a_folder_keeps_its_file_whatever_its_name() {
        let root = root("renamed");
        write(&root).unwrap();
        let elsewhere = renamed(&root, "renamed-elsewhere");
        let files = PreparedFiles::open(&elsewhere)
            .unwrap()
            .expect("the same folder by another name");
        assert_eq!(
            files
                .read("data/minecraft/recipe/stick.json")
                .unwrap()
                .unwrap(),
            b"{\"stick\":1}"
        );
        fs::remove_dir_all(&elsewhere).unwrap();
    }

    /// Only a folder of another computer has its file read whole; and read
    /// whole, the file gives what it gives read one piece at a time.
    #[test]
    fn a_file_read_whole_gives_what_read_one_piece_at_a_time_gives() {
        assert!(on_another_computer(Path::new(
            r"\\?\UNC\quartz\tice\Minecraft\core\club-1-abc1234"
        )));
        assert!(!on_another_computer(Path::new(r"\\?\C:\Horizon\26.3")));
        assert!(!on_another_computer(Path::new(
            "/home/bastien/Horizon/26.3"
        )));

        let root = root("whole");
        write(&root).unwrap();
        let pieces = PreparedFiles::open_as(&root, false).unwrap().unwrap();
        let whole = PreparedFiles::open_as(&root, true).unwrap().unwrap();
        assert!(whole.whole.is_some() && pieces.whole.is_none());
        for name in [
            "data/minecraft/recipe/stick.json",
            "data/minecraft/tags/item/logs.json",
            "assets/minecraft/textures/block/stone.png",
            "worldgen/structure/minecraft/fossil/spine_1.nbt",
        ] {
            // An error told as text: two errors of a kind compare no further than that.
            let read = |files: &PreparedFiles| {
                files
                    .read(name)
                    .map(|read| read.map_err(|error| error.to_string()))
            };
            assert_eq!(read(&whole), read(&pieces), "{name}");
            assert_eq!(read(&pieces), Some(Ok(fs::read(root.join(name)).unwrap())));
        }
        assert_eq!(
            whole
                .read_head("data/minecraft/recipe/stick.json", 4)
                .unwrap()
                .unwrap(),
            b"{\"st"
        );
        assert_eq!(
            whole.list("data/minecraft/recipe"),
            pieces.list("data/minecraft/recipe")
        );
        assert!(whole.read("facts.json").is_none());
        assert!(whole.read("data/minecraft/recipe/none.json").is_none());
        let _ = fs::remove_dir_all(&root);
    }

    /// A file of version 2 keeps its path alone: read while its folder keeps
    /// that name, and by no other.
    #[test]
    fn a_file_of_version_2_is_read_by_its_path_alone() {
        let root = root("version-2");
        write(&root).unwrap();
        // The file as writers before 0.6.0 left it: no identity after the
        // header, and every file 24 bytes nearer.
        let bytes = fs::read(root.join(FILE_NAME)).unwrap();
        let word = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let count = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let first = HEADER + IDENTITY + pad(word(16)) as usize + pad(word(24)) as usize;
        let mut old = Vec::with_capacity(bytes.len() - IDENTITY);
        old.extend_from_slice(&bytes[..HEADER]);
        old.extend_from_slice(&bytes[HEADER + IDENTITY..first]);
        for i in 0..count {
            let at = first + i * ENTRY;
            old.extend_from_slice(&bytes[at..at + 8]);
            let data = word(at + 8);
            let data = if data == LEFT {
                data
            } else {
                data - IDENTITY as u64
            };
            old.extend_from_slice(&data.to_le_bytes());
            old.extend_from_slice(&bytes[at + 16..at + ENTRY]);
        }
        old.extend_from_slice(&bytes[first + count * ENTRY..]);
        old[8..12].copy_from_slice(&VERSION_PATH.to_le_bytes());
        fs::write(root.join(FILE_NAME), &old).unwrap();
        // Let go of the file before the folder is renamed: Windows refuses a
        // folder with a file of it open.
        {
            let named = PreparedFiles::open(&root)
                .unwrap()
                .expect("the name it was written with");
            assert_eq!(
                named
                    .read("data/minecraft/recipe/stick.json")
                    .unwrap()
                    .unwrap(),
                b"{\"stick\":1}"
            );
        }
        let elsewhere = renamed(&root, "version-2-elsewhere");
        assert!(
            PreparedFiles::open(&elsewhere).unwrap().is_none(),
            "another name"
        );
        fs::remove_dir_all(&elsewhere).unwrap();
    }

    /// A folder's files come from the file, without the disk: one added since
    /// isn't listed (as `read` doesn't find it), and a folder it holds nothing
    /// in is empty. Outside its folders, the disk is walked.
    #[test]
    fn files_under_lists_a_folder_from_the_file() {
        let root = root("under");
        write(&root).unwrap();
        fs::write(root.join("assets/minecraft/textures/block/added.png"), b"x").unwrap();
        assert_eq!(
            files_under(&root.join("assets/minecraft/textures")).unwrap(),
            ["block/stone.png"]
        );
        assert_eq!(
            files_under(&root.join("worldgen/structure")).unwrap(),
            ["minecraft/fossil/spine_1.nbt"]
        );
        assert!(
            files_under(&root.join("assets/minecraft/textures/entity"))
                .unwrap()
                .is_empty()
        );
        assert_eq!(files_under(&root.join("worldgen")), None);
        let _ = fs::remove_dir_all(&root);
    }

    /// `find` gives the file and the path from its root for a folder under a
    /// root that has one, and nothing elsewhere.
    #[test]
    fn find_walks_up_to_the_root_with_a_file() {
        let root = root("find");
        write(&root).unwrap();
        let (_, rel) = find(&root.join("data/minecraft/recipe")).unwrap();
        assert_eq!(rel, "data/minecraft/recipe");
        let (_, rel) = find(&root.join("worldgen/structure/minecraft")).unwrap();
        assert_eq!(rel, "worldgen/structure/minecraft");
        // The top-level tables beside the structures stay on the disk.
        assert!(find(&root.join("worldgen")).is_none());
        assert!(find(&root.join("worldgen/biomes.json")).is_none());
        let _ = fs::remove_dir_all(&root);
    }

    /// Under a root with a file, a file it holds reads from it and a file it
    /// doesn't is missing even when the disk has one now; a file outside its
    /// folders, or a sound, reads from the disk.
    #[test]
    fn read_takes_the_file_for_what_it_holds() {
        let root = root("read");
        write(&root).unwrap();
        let stick = root.join("data/minecraft/recipe/stick.json");
        fs::write(&stick, b"changed on disk").unwrap();
        assert_eq!(read(&stick).unwrap(), b"{\"stick\":1}");
        let added = root.join("assets/minecraft/textures/block/stone_n.png");
        fs::write(&added, b"added after").unwrap();
        assert_eq!(read(&added).unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(read(&root.join("facts.json")).unwrap(), b"{}");
        let sound = root.join("assets/minecraft/sounds/ambient/cave1.ogg");
        assert_eq!(read(&sound).unwrap(), b"OggS");
        assert_eq!(read_to_string(&stick).unwrap(), "{\"stick\":1}");
        // A header: from the file for what it holds, from the disk for the rest.
        assert_eq!(read_head(&stick, 4).unwrap(), b"{\"st");
        assert_eq!(read_head(&stick, 100).unwrap(), b"{\"stick\":1}");
        assert_eq!(read_head(&sound, 2).unwrap(), b"Og");
        assert_eq!(
            read_head(&added, 2).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        let _ = fs::remove_dir_all(&root);
    }
}
