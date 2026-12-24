use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use crate::{paths, sync};

/// A glyph's bytes, from island's own or a file.
pub fn load(path: &str) -> Option<Cow<'static, [u8]>> {
    if let Some(bytes) = sync::lock(&BUNDLED).get(path).copied() {
        return Some(Cow::Borrowed(bytes));
    }
    fs::read(path).ok().map(Cow::Owned)
}

const TARGET_SIZE: u32 = 64;

static INDEX: LazyLock<Mutex<Index>> = LazyLock::new(|| {
    Mutex::new(Index::new(
        roots(),
        "hicolor".to_owned(),
        PathBuf::from("/usr/share/pixmaps"),
    ))
});
/// Glyphs island carries itself, by the path they are drawn from.
static BUNDLED: LazyLock<Mutex<HashMap<String, &'static [u8]>>> = LazyLock::new(Mutex::default);

/// Makes `svg` drawable as a glyph from the returned path, such as for parts of an icon that no
/// theme draws separately.
pub fn bundle(name: &str, svg: &'static str) -> PathBuf {
    let path = format!("bundled/{name}.svg");
    sync::lock(&BUNDLED).insert(path.clone(), svg.as_bytes());
    PathBuf::from(path)
}

/// Icons are looked up in `theme` from now on; those found before stay as they were.
pub fn set_theme(theme: &str) {
    sync::lock(&INDEX).set_theme(theme);
}

fn roots() -> Vec<PathBuf> {
    paths::home()
        .map(|home| home.join(".icons"))
        .into_iter()
        .chain(paths::data_dirs().into_iter().map(|dir| dir.join("icons")))
        .chain([PathBuf::from("/usr/share/pixmaps")])
        .collect()
}

fn inherits(roots: &[PathBuf], theme: &str) -> Vec<String> {
    roots
        .iter()
        .filter_map(|root| fs::read_to_string(root.join(theme).join("index.theme")).ok())
        .find_map(|index| {
            index.lines().find_map(|line| {
                line.strip_prefix("Inherits=").map(|parents| {
                    parents
                        .split(',')
                        .map(|parent| parent.trim().to_owned())
                        .filter(|parent| !parent.is_empty())
                        .collect()
                })
            })
        })
        .unwrap_or_default()
}

fn chain(roots: &[PathBuf], theme: &str) -> Vec<String> {
    let mut themes: Vec<String> = Vec::new();
    let mut pending = vec![theme.to_owned()];
    while let Some(next) = pending.pop() {
        if themes.contains(&next) {
            continue;
        }
        let parents = inherits(roots, &next);
        themes.push(next);
        pending.extend(parents.into_iter().rev());
    }
    if !themes.iter().any(|theme| theme == "hicolor") {
        themes.push("hicolor".to_owned());
    }
    themes
}

fn dir_size(path: &Path) -> u32 {
    let mut size = 0;
    let mut scale = 1;
    for component in path.components() {
        let Some(s) = component.as_os_str().to_str() else {
            continue;
        };
        let (dims, rest) = s
            .split_once('@')
            .map_or((s, None), |(dims, rest)| (dims, Some(rest)));
        if let Ok(d) = dims
            .split_once('x')
            .map_or(dims, |(width, _)| width)
            .parse::<u32>()
        {
            size = d;
        }
        if let Some(sc) = rest
            .and_then(|rest| rest.strip_suffix('x'))
            .and_then(|x| x.parse::<u32>().ok())
        {
            scale = sc;
        }
    }
    size * scale
}

fn dir_rank(path: &Path) -> (u8, u32) {
    let s = path.to_string_lossy();
    if s.contains("scalable") {
        return (0, 0);
    }
    let size = dir_size(path);
    let penalty = if size >= TARGET_SIZE {
        u32::MAX - size
    } else {
        u32::MAX / 2 + (TARGET_SIZE - size)
    };
    (1, penalty)
}

fn sort_by_rank(directories: &mut [PathBuf]) {
    directories.sort_by(|a, b| dir_rank(a).cmp(&dir_rank(b)).then_with(|| a.cmp(b)));
}

fn score(path: &Path) -> u32 {
    let svg = is_svg(path);
    if svg && path.to_string_lossy().contains("scalable") {
        return 0;
    }
    let size = dir_size(path);
    if svg {
        if size >= TARGET_SIZE {
            1 + (size - TARGET_SIZE)
        } else if size > 0 {
            200 + (TARGET_SIZE - size) * 4
        } else {
            100
        }
    } else if size >= TARGET_SIZE {
        1000 + (size - TARGET_SIZE)
    } else if size > 0 {
        2000 + (TARGET_SIZE - size) * 4
    } else {
        1500
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    device: u64,
    inode: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Stamp {
    fn read(path: &Path) -> Option<Self> {
        let metadata = fs::metadata(path).ok()?;
        Some(Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
        })
    }
}

#[derive(Default)]
struct Directory {
    stamp: Option<Stamp>,
    children: Vec<PathBuf>,
}

#[derive(Default)]
struct Catalog {
    initialized: bool,
    index: Option<Stamp>,
    declared: bool,
    directories: Vec<PathBuf>,
    tree: HashMap<PathBuf, Directory>,
    /// Each file in [`Self::directories`] by name, with the places of the directories holding it.
    files: HashMap<OsString, Vec<usize>>,
    /// Each directory's stamp when `files` was read, in the same order.
    stamps: Vec<Option<Stamp>>,
    checked: Option<Instant>,
}

impl Catalog {
    /// The theme's files by name, read again once a directory changed, checked at most every
    /// `fresh`.
    fn files(
        &mut self,
        root: &Path,
        fresh: Duration,
    ) -> (&[PathBuf], &HashMap<OsString, Vec<usize>>) {
        if self.checked.is_none_or(|at| at.elapsed() >= fresh) {
            self.checked = Some(Instant::now());
            self.directories(root);
            let stamps: Vec<Option<Stamp>> = self
                .directories
                .iter()
                .map(|dir| Stamp::read(dir))
                .collect();
            if stamps != self.stamps {
                self.stamps = stamps;
                self.files.clear();
                for (place, directory) in self.directories.iter().enumerate() {
                    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
                        let Ok(kind) = entry.file_type() else {
                            continue;
                        };
                        if kind.is_file() || (kind.is_symlink() && entry.path().is_file()) {
                            self.files.entry(entry.file_name()).or_default().push(place);
                        }
                    }
                }
            }
        }
        (&self.directories, &self.files)
    }

    fn directories(&mut self, root: &Path) -> &[PathBuf] {
        let index_path = root.join("index.theme");
        let stamp = Stamp::read(&index_path);
        if !self.initialized || self.index != stamp {
            self.initialized = true;
            self.index = stamp;
            self.directories.clear();
            self.declared = false;
            if let Ok(index) = fs::read_to_string(index_path) {
                for line in index.lines() {
                    if let Some(value) = line
                        .strip_prefix("Directories=")
                        .or_else(|| line.strip_prefix("ScaledDirectories="))
                    {
                        self.declared = true;
                        self.directories.extend(
                            value
                                .split(',')
                                .map(str::trim)
                                .filter(|dir| !dir.is_empty())
                                .map(|dir| root.join(dir)),
                        );
                    }
                }
            }
            if self.declared {
                self.directories.push(root.to_path_buf());
                sort_by_rank(&mut self.directories);
                self.directories.dedup();
                self.tree.clear();
            }
        }
        if !self.declared {
            self.directories.clear();
            collect_directories(
                root,
                &mut self.tree,
                &mut HashSet::new(),
                &mut self.directories,
            );
            sort_by_rank(&mut self.directories);
            let found: HashSet<&PathBuf> = self.directories.iter().collect();
            self.tree.retain(|path, _| found.contains(path));
        }
        &self.directories
    }
}

fn collect_directories(
    path: &Path,
    tree: &mut HashMap<PathBuf, Directory>,
    seen: &mut HashSet<(u64, u64)>,
    directories: &mut Vec<PathBuf>,
) {
    let Some(stamp) = Stamp::read(path) else {
        return;
    };
    if !seen.insert((stamp.device, stamp.inode)) {
        return;
    }
    directories.push(path.to_path_buf());
    let directory = tree.entry(path.to_path_buf()).or_default();
    if directory.stamp != Some(stamp) {
        directory.stamp = Some(stamp);
        directory.children.clear();
        if let Ok(entries) = fs::read_dir(path) {
            directory
                .children
                .extend(entries.flatten().filter_map(|entry| {
                    let kind = entry.file_type().ok()?;
                    (kind.is_dir() || (kind.is_symlink() && entry.path().is_dir()))
                        .then(|| entry.path())
                }));
        }
        directory.children.sort();
    }
    let children = std::mem::take(&mut directory.children);
    for child in &children {
        collect_directories(child, tree, seen, directories);
    }
    tree.get_mut(path).unwrap().children = children;
}

const MAX_SUCCESSES: usize = 2048;
const MAX_MISSES: usize = 2048;
const MAX_CATALOGS: usize = 128;
/// How long what was found, or not, is taken as it is before the files are looked at again.
const FRESH: Duration = if cfg!(test) {
    Duration::ZERO
} else {
    Duration::from_secs(2)
};

/// A name found: where, as the theme names it and as it resolves, and when that was checked.
struct Found {
    logical: PathBuf,
    current: PathBuf,
    checked: Instant,
}

struct Index {
    roots: Vec<PathBuf>,
    theme: String,
    pixmaps: PathBuf,
    root_stamps: Vec<Option<Stamp>>,
    roots_checked: Option<Instant>,
    catalogs: HashMap<PathBuf, Catalog>,
    successes: HashMap<String, Found>,
    /// Names no theme has, with when that was found.
    misses: HashMap<String, Instant>,
    pixmap_stamp: Option<Stamp>,
    pixmap_extensions: Vec<Option<OsString>>,
    fresh: Duration,
}

impl Index {
    fn new(roots: Vec<PathBuf>, theme: String, pixmaps: PathBuf) -> Self {
        let root_stamps = roots
            .iter()
            .chain([&pixmaps])
            .map(|root| Stamp::read(root))
            .collect();
        Self {
            roots,
            theme,
            pixmaps,
            root_stamps,
            roots_checked: None,
            catalogs: HashMap::new(),
            successes: HashMap::new(),
            misses: HashMap::new(),
            pixmap_stamp: None,
            pixmap_extensions: Vec::new(),
            fresh: FRESH,
        }
    }

    /// Each theme's catalog stays, as it holds whichever theme is looked in.
    fn set_theme(&mut self, theme: &str) {
        if self.theme == theme {
            return;
        }
        theme.clone_into(&mut self.theme);
        self.successes.clear();
        self.misses.clear();
    }

    fn refresh_roots(&mut self) {
        if self
            .roots_checked
            .is_some_and(|at| at.elapsed() < self.fresh)
        {
            return;
        }
        self.roots_checked = Some(Instant::now());
        let mut changed = false;
        for (root, previous) in self
            .roots
            .iter()
            .chain([&self.pixmaps])
            .zip(&mut self.root_stamps)
        {
            let stamp = Stamp::read(root);
            if stamp != *previous {
                *previous = stamp;
                changed = true;
            }
        }
        if changed {
            self.successes.clear();
            self.misses.clear();
        }
    }

    fn in_directory(&mut self, root: &Path, name: &str) -> Option<(u32, PathBuf)> {
        if !self.catalogs.contains_key(root) {
            if self.catalogs.len() == MAX_CATALOGS {
                self.catalogs.clear();
            }
            self.catalogs.insert(root.to_path_buf(), Catalog::default());
        }
        let catalog = self.catalogs.get_mut(root).unwrap();
        let (directories, files) = catalog.files(root, self.fresh);
        let mut held: Vec<(usize, &str)> = Vec::new();
        for extension in ["svg", "png"] {
            if let Some(places) = files.get(OsStr::new(&format!("{name}.{extension}"))) {
                held.extend(places.iter().map(|place| (*place, extension)));
            }
        }
        held.sort_by_key(|(place, extension)| (*place, *extension != "svg"));
        let mut best: Option<(u32, PathBuf)> = None;
        for (place, extension) in held {
            let candidate = directories[place].join(format!("{name}.{extension}"));
            let rank = score(&candidate);
            if rank == 0 {
                return Some((0, candidate));
            }
            if best.as_ref().is_none_or(|(current, _)| rank < *current) {
                best = Some((rank, candidate));
            }
        }
        best
    }

    fn in_pixmaps(&mut self, name: &str) -> Option<PathBuf> {
        let stamp = Stamp::read(&self.pixmaps);
        if stamp != self.pixmap_stamp {
            self.pixmap_stamp = stamp;
            self.pixmap_extensions.clear();
            if let Ok(entries) = fs::read_dir(&self.pixmaps) {
                self.pixmap_extensions.extend(
                    entries
                        .flatten()
                        .map(|entry| entry.path().extension().map(ToOwned::to_owned)),
                );
                self.pixmap_extensions.sort();
                self.pixmap_extensions.dedup();
            }
        }
        self.pixmap_extensions.iter().find_map(|extension| {
            let mut filename = OsString::from(name);
            if let Some(extension) = extension {
                filename.push(".");
                filename.push(extension);
            }
            let path = self.pixmaps.join(filename);
            path.exists().then_some(path)
        })
    }

    fn lookup(&mut self, name: &str) -> Option<PathBuf> {
        let path = Path::new(name);
        if name.is_empty() {
            return None;
        }
        if path.is_absolute() {
            return path.exists().then(|| path.to_path_buf());
        }
        if path.file_name() != Some(std::ffi::OsStr::new(name)) {
            return None;
        }
        self.refresh_roots();
        if let Some(found) = self.successes.get_mut(name) {
            if found.checked.elapsed() < self.fresh {
                return Some(found.current.clone());
            }
            // Retain logical paths so Nix generation switches change the image asset key.
            if let Ok(current) = fs::canonicalize(&found.logical) {
                found.current.clone_from(&current);
                found.checked = Instant::now();
                return Some(current);
            }
            self.successes.remove(name);
        }
        if self
            .misses
            .get(name)
            .is_some_and(|at| at.elapsed() < self.fresh)
        {
            return None;
        }
        let Some(current) = self.search(name) else {
            if self.misses.len() == MAX_MISSES {
                self.misses.clear();
            }
            self.misses.insert(name.to_owned(), Instant::now());
            return None;
        };
        self.misses.remove(name);
        Some(current)
    }

    fn search(&mut self, name: &str) -> Option<PathBuf> {
        let mut found = None;
        for theme in chain(&self.roots, &self.theme) {
            let mut best: Option<(u32, PathBuf)> = None;
            for index in 0..self.roots.len() {
                let directory = self.roots[index].join(&theme);
                if let Some(candidate) = self.in_directory(&directory, name) {
                    if best.as_ref().is_none_or(|(rank, _)| candidate.0 < *rank) {
                        best = Some(candidate);
                    }
                    if best.as_ref().is_some_and(|(rank, _)| *rank == 0) {
                        break;
                    }
                }
            }
            if let Some((_, path)) = best {
                found = Some(path);
                break;
            }
        }
        let logical = found.or_else(|| self.in_pixmaps(name))?;
        let current = fs::canonicalize(&logical).ok()?;
        if self.successes.len() == MAX_SUCCESSES {
            self.successes.clear();
        }
        self.successes.insert(
            name.to_owned(),
            Found {
                logical,
                current: current.clone(),
                checked: Instant::now(),
            },
        );
        Some(current)
    }
}

pub fn lookup(name: &str) -> Option<PathBuf> {
    sync::lock(&INDEX).lookup(name)
}

pub fn lookup_in(dir: &str, name: &str) -> Option<PathBuf> {
    let mut index = sync::lock(&INDEX);
    if !dir.is_empty()
        && Path::new(name).file_name() == Some(std::ffi::OsStr::new(name))
        && let Some((_, path)) = index.in_directory(Path::new(dir), name)
        && let Ok(path) = fs::canonicalize(path)
    {
        return Some(path);
    }
    index.lookup(name)
}

pub fn is_svg(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "svg")
}

#[cfg(test)]
#[path = "icons_test.rs"]
mod tests;
