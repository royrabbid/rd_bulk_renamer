//! Files in the list: conflicts between new names, renaming and undoing.
//! Nothing here ever overwrites or deletes a file.
use crate::rules::{Dates, Rules};
use chrono::{DateTime, Local, NaiveDateTime};
use rustix::fs::{CWD, RenameFlags};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub folder: bool,
    pub size: u64,
    pub dates: Dates,
    /// The date in the picture was looked for.
    pub looked: bool,
    /// Empty when the name stays the same.
    pub new: String,
    pub problem: Option<&'static str>,
}

impl Item {
    pub fn new(path: &Path) -> io::Result<Item> {
        let path = std::path::absolute(path)?;
        let m = path.symlink_metadata()?;
        let name = path.file_name().ok_or_else(|| io::Error::other("it has no name"))?.to_string_lossy().into_owned();
        let local = |t: io::Result<std::time::SystemTime>| t.ok().map(DateTime::<Local>::from);
        let dates = Dates { accessed: local(m.accessed()), modified: local(m.modified()), taken: None };
        Ok(Item { name, folder: m.is_dir(), size: m.len(), dates, looked: false, new: String::new(), problem: None, path })
    }

    /// The file has another path now.
    pub fn go(&mut self, to: PathBuf) {
        self.name = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.path = to;
    }
}

/// When a photo was taken, from the photo itself.
pub fn taken(path: &Path) -> Option<DateTime<Local>> {
    let f = std::fs::File::open(path).ok()?;
    let e = exif::Reader::new().read_from_container(&mut io::BufReader::new(f)).ok()?;
    let field = [exif::Tag::DateTimeOriginal, exif::Tag::DateTimeDigitized, exif::Tag::DateTime].into_iter().find_map(|t| e.get_field(t, exif::In::PRIMARY))?;
    let exif::Value::Ascii(v) = &field.value else { return None };
    let text = String::from_utf8_lossy(v.first()?);
    NaiveDateTime::parse_from_str(text.trim_end_matches('\0').trim(), "%Y:%m:%d %H:%M:%S").ok()?.and_local_timezone(Local).earliest()
}

/// What is in the folders of the listed files, to find conflicts while typing
/// without reading the drive each time.
#[derive(Default)]
pub struct Folders(HashMap<PathBuf, Folder>);

struct Folder {
    names: HashSet<String>,
    windows: bool,
}

impl Folders {
    pub fn forget(&mut self) {
        self.0.clear();
    }

    fn get(&mut self, dir: &Path) -> &Folder {
        self.0.entry(dir.into()).or_insert_with(|| {
            let windows = windows(dir);
            let names = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| fold(&e.file_name().to_string_lossy(), windows)).collect();
            Folder { names, windows }
        })
    }
}

/// On these drives "A.txt" and "a.txt" are the same file, and Windows cannot
/// open names with some characters.
fn windows(dir: &Path) -> bool {
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.into());
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let kinds = mounts.lines().filter_map(|l| {
        let mut w = l.split(' ');
        let at = w.nth(1)?.replace("\\040", " ").replace("\\011", "\t").replace("\\134", "\\");
        dir.starts_with(&at).then_some((at.len(), w.next()?))
    });
    // The last one mounted there counts.
    kinds.max_by_key(|k| k.0).is_some_and(|k| ["ntfs", "ntfs3", "fuseblk", "vfat", "msdos", "exfat", "cifs", "smb3"].contains(&k.1))
}

fn fold(name: &str, windows: bool) -> String {
    if windows { name.to_lowercase() } else { name.into() }
}

/// Works out all new names, and marks those that cannot be used.
pub fn preview(items: &mut [Item], rules: &Rules, folders: &mut Folders) -> Result<(), String> {
    let ready = rules.ready();
    for (i, item) in items.iter_mut().enumerate() {
        item.problem = None;
        item.new = match &ready {
            Ok(r) => r.name(&item.name, item.folder, i, &item.dates),
            Err(_) => String::new(),
        };
        if item.new == item.name {
            item.new.clear();
        } else if ready.is_ok() && item.new.is_empty() {
            item.problem = Some("The name would be empty");
        }
    }
    ready?;
    let dir = |i: &Item| i.path.parent().unwrap_or(Path::new("/")).to_path_buf();
    let mut leaving: HashSet<(PathBuf, String)> = HashSet::new();
    let mut wanted: HashMap<(PathBuf, String), u32> = HashMap::new();
    for i in items.iter().filter(|i| !i.new.is_empty()) {
        let d = dir(i);
        let w = folders.get(&d).windows;
        leaving.insert((d.clone(), fold(&i.name, w)));
        *wanted.entry((d, fold(&i.new, w))).or_default() += 1;
    }
    for i in items.iter_mut().filter(|i| !i.new.is_empty()) {
        let d = dir(i);
        let f = folders.get(&d);
        let key = fold(&i.new, f.windows);
        let taken = f.names.contains(&key);
        i.problem = if i.path.to_str().is_none() {
            Some("The old name has characters that cannot be read")
        } else if i.new == "." || i.new == ".." || i.new.contains(['/', '\0']) {
            Some("A name cannot contain “/”")
        } else if i.new.trim().is_empty() {
            Some("The name would be empty")
        } else if i.new.len() > 255 {
            Some("The name is too long")
        } else if f.windows && (i.new.contains(['<', '>', ':', '"', '\\', '|', '?', '*']) || i.new.contains(char::is_control) || i.new.ends_with(['.', ' '])) {
            Some("Not allowed on a Windows drive: < > : \" \\ | ? * or a dot or space at the end")
        } else if wanted[&(d.clone(), key.clone())] > 1 {
            Some("Another file in the list would get the same name")
        } else if taken && !leaving.contains(&(d, key)) {
            Some("There is already a file with this name")
        } else {
            None
        };
    }
    Ok(())
}

/// What to do when a file cannot be renamed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Skip,
    /// Give the files renamed so far their old names back.
    Revert,
    /// Stop, and leave the files renamed so far as they are.
    Cancel,
}

pub type Steps = Vec<(PathBuf, PathBuf)>;

/// Renames without ever replacing another file.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    match rustix::fs::renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(e) if [rustix::io::Errno::INVAL, rustix::io::Errno::NOSYS, rustix::io::Errno::NOTSUP].contains(&e) => {
            // This drive cannot check it by itself.
            if to.symlink_metadata().is_ok() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            std::fs::rename(from, to)
        }
        Err(e) => Err(e.into()),
    }
}

fn spare(path: &Path) -> PathBuf {
    (0..).map(|n| path.with_file_name(format!(".rd_bulk_renamer-{}-{n}", std::process::id()))).find(|p| p.symlink_metadata().is_err()).unwrap()
}

/// Renames the files, and returns every step that was done, for `undo`.
/// `moves` holds old paths with new names. A file whose new name still belongs
/// to another one in the list waits for it.
pub fn run(moves: &[(PathBuf, String)], mut ask: impl FnMut(&Path, &str, &str) -> Answer) -> (Steps, Option<String>) {
    // What is inside a folder comes before the folder.
    let mut order: Vec<usize> = (0..moves.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(moves[*i].0.components().count()));
    let mut kinds: HashMap<PathBuf, bool> = HashMap::new();
    let folded: Vec<bool> = moves.iter().map(|m| *kinds.entry(m.0.parent().unwrap().into()).or_insert_with_key(|d| windows(d))).collect();
    let key = |i: usize, name: &str| (moves[i].0.parent().unwrap().to_path_buf(), fold(name, folded[i]));
    let mut owner: HashMap<(PathBuf, String), usize> = (0..moves.len()).map(|i| (key(i, &moves[i].0.file_name().unwrap().to_string_lossy()), i)).collect();
    let mut now: Vec<PathBuf> = moves.iter().map(|m| m.0.clone()).collect();
    let (mut done, mut waiting) = (vec![false; moves.len()], vec![false; moves.len()]);
    let mut steps = Steps::new();
    for first in order {
        let mut chain = vec![first];
        while let Some(&i) = chain.last() {
            if done[i] {
                chain.pop();
                continue;
            }
            waiting[i] = true;
            let old = moves[i].0.file_name().unwrap().to_string_lossy().into_owned();
            let to = moves[i].0.with_file_name(&moves[i].1);
            let blocker = owner.get(&key(i, &moves[i].1)).copied().filter(|j| !done[*j]);
            let result = match blocker {
                Some(j) if j != i && !waiting[j] => {
                    chain.push(j);
                    continue;
                }
                // A circle, or only capitals change on a Windows drive: one
                // file steps aside with a passing name.
                Some(j) => {
                    let aside = spare(&now[j]);
                    rename(&now[j], &aside).map(|()| {
                        steps.push((std::mem::replace(&mut now[j], aside.clone()), aside));
                        owner.retain(|_, o| *o != j);
                        false
                    })
                }
                None => rename(&now[i], &to).map(|()| {
                    steps.push((now[i].clone(), to.clone()));
                    true
                }),
            };
            match result {
                Ok(false) => continue,
                Ok(true) => {
                    owner.remove(&key(i, &old));
                }
                Err(e) => {
                    // Out of the way of nobody: it gets its own name back.
                    if now[i] != moves[i].0 && rename(&now[i], &moves[i].0).is_ok() {
                        steps.push((now[i].clone(), moves[i].0.clone()));
                    }
                    match ask(&moves[i].0, &moves[i].1, &explain(&e)) {
                        Answer::Skip => {}
                        stop => {
                            // Nobody keeps a passing name.
                            for j in (0..moves.len()).filter(|j| !done[*j] && *j != i && now[*j] != moves[*j].0) {
                                if rename(&now[j], &moves[j].0).is_ok() {
                                    steps.push((now[j].clone(), moves[j].0.clone()));
                                }
                            }
                            let error = if stop == Answer::Revert { undo(&mut steps).err() } else { None };
                            return (steps, error);
                        }
                    }
                }
            }
            done[i] = true;
            chain.pop();
        }
    }
    (steps, None)
}

/// Takes the steps back, the last first. Those it could not take back stay.
pub fn undo(steps: &mut Steps) -> Result<(), String> {
    while let Some((from, to)) = steps.last() {
        rename(to, from).map_err(|e| format!("“{}” could not get its old name “{}” back: {}", show(to), show(from), explain(&e)))?;
        steps.pop();
    }
    Ok(())
}

/// Where a file is after the steps.
pub fn follow(path: &Path, steps: &[(PathBuf, PathBuf)]) -> PathBuf {
    steps.iter().fold(path.to_path_buf(), |p, (from, to)| match p.strip_prefix(from) {
        Ok(rest) if rest.as_os_str().is_empty() => to.clone(),
        Ok(rest) => to.join(rest),
        Err(_) => p,
    })
}

fn show(p: &Path) -> String {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned()
}

fn explain(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::AlreadyExists => "there is already a file with this name".into(),
        io::ErrorKind::PermissionDenied => "you are not allowed to rename it".into(),
        io::ErrorKind::NotFound => "it is no longer there".into(),
        io::ErrorKind::ReadOnlyFilesystem => "the drive is read-only".into(),
        _ => e.to_string(),
    }
}

/// The letter without its accent, for sorting.
fn plain(c: char) -> char {
    let marked = "áàâäãåāéèêëēíìîïīóòôöõøōúùûüūñńçćčýÿšśžźż";
    let bare = "aaaaaaaeeeeeiiiiiooooooouuuuunncccyysszzz";
    marked.chars().position(|m| m == c).and_then(|i| bare.chars().nth(i)).unwrap_or(c)
}

/// Orders "2" before "10", and capitals beside small letters.
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let key = |s: &str| {
        let mut out: Vec<(bool, usize, String)> = Vec::new();
        for c in s.to_lowercase().chars().map(plain) {
            let digit = c.is_ascii_digit();
            match out.last_mut() {
                Some(l) if l.0 != digit => l.2.push(c),
                _ => out.push((!digit, 0, c.into())),
            }
        }
        for part in out.iter_mut().filter(|p| !p.0) {
            part.2 = part.2.trim_start_matches('0').into();
            part.1 = part.2.len();
        }
        out
    };
    key(a).cmp(&key(b)).then_with(|| a.cmp(b))
}
