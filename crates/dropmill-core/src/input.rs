use crate::Cancel;
use anyhow::Result;
use serde::Serialize;
use std::{
    cmp::Ordering,
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
use walkdir::WalkDir;

#[derive(Clone, Debug, Serialize)]
pub struct Input {
    #[serde(skip)]
    pub id: u64,
    pub path: PathBuf,
    pub source: PathBuf,
    pub bytes: u64,
    #[serde(skip)]
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Default, Debug, Serialize)]
pub struct Inputs {
    pub files: Vec<Input>,
    pub origin: Option<PathBuf>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Notice {
    pub path: PathBuf,
    pub code: Skip,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Listed,
    Name,
    Path,
    Modified,
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub fn natural(a: &Path, b: &Path) -> Ordering {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shlwapi")]
    unsafe extern "system" {
        fn StrCmpLogicalW(a: *const u16, b: *const u16) -> i32;
    }
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let lhs = wide(a);
    let rhs = wide(b);
    // SAFETY: Both pointers reference live, NUL-terminated UTF-16 slices for the duration of the call.
    unsafe { StrCmpLogicalW(lhs.as_ptr(), rhs.as_ptr()) }
        .cmp(&0)
        .then(a.cmp(b))
}
#[cfg(not(windows))]
pub fn natural(a: &Path, b: &Path) -> Ordering {
    let (x, y) = (
        a.to_string_lossy().to_lowercase(),
        b.to_string_lossy().to_lowercase(),
    );
    let (mut x, mut y) = (x.as_str(), y.as_str());
    while !x.is_empty() && !y.is_empty() {
        let digits = |c: char| c.is_ascii_digit();
        let cmp = if x.starts_with(digits) && y.starts_with(digits) {
            let (i, j) = (
                x.find(|c| !digits(c)).unwrap_or(x.len()),
                y.find(|c| !digits(c)).unwrap_or(y.len()),
            );
            let (m, n) = (
                x[..i].trim_start_matches('0'),
                y[..j].trim_start_matches('0'),
            );
            x = &x[i..];
            y = &y[j..];
            m.len().cmp(&n.len()).then(m.cmp(n))
        } else {
            let (m, n) = (x.chars().next().unwrap(), y.chars().next().unwrap());
            x = &x[m.len_utf8()..];
            y = &y[n.len_utf8()..];
            m.cmp(&n)
        };
        if !cmp.is_eq() {
            return cmp;
        }
    }
    x.len().cmp(&y.len()).then(a.cmp(b))
}

pub(crate) fn key(path: &Path) -> PathBuf {
    if cfg!(windows) {
        path.to_string_lossy().to_lowercase().into()
    } else {
        path.to_owned()
    }
}
fn skip_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}
impl Inputs {
    pub fn sort(&mut self, sort: Sort) {
        self.files.sort_by(|a, b| match sort {
            Sort::Listed => a.id.cmp(&b.id),
            Sort::Name => natural(
                Path::new(a.path.file_name().unwrap()),
                Path::new(b.path.file_name().unwrap()),
            ),
            Sort::Path => natural(&a.path, &b.path),
            Sort::Modified => a.modified.cmp(&b.modified),
        });
    }
    pub fn retain(&mut self, keep: impl FnMut(&Input) -> bool) {
        self.files.retain(keep);
        if self.files.is_empty() {
            self.origin = None;
        }
    }
    pub fn append(
        &mut self,
        paths: &[PathBuf],
        extensions: &[&str],
        recursive: bool,
        gui: bool,
        cancel: &Cancel,
    ) -> Result<Vec<Notice>> {
        let mut seen: HashSet<_> = self.files.iter().map(|f| key(&f.path)).collect();
        let mut rejected = vec![];
        let mut batch = vec![];
        for path in paths {
            cancel.check()?;
            let root = match path.canonicalize() {
                Ok(p) => p,
                Err(e) => {
                    rejected.push(Notice {
                        path: path.clone(),
                        code: Skip::Io,
                        reason: e.to_string(),
                    });
                    continue;
                }
            };
            let directory = root.is_dir();
            let source = if directory {
                root.as_path()
            } else {
                root.parent().unwrap_or(&root)
            };
            let mut group = vec![];
            let before = rejected.len();
            let mut entries = WalkDir::new(&root)
                .max_depth(if recursive { usize::MAX } else { 1 })
                .into_iter();
            while let Some(entry) = entries.next() {
                cancel.check()?;
                let e = match entry {
                    Ok(e) => e,
                    Err(e) => {
                        rejected.push(Notice {
                            path: e.path().unwrap_or(path).into(),
                            code: Skip::Io,
                            reason: e.to_string(),
                        });
                        continue;
                    }
                };
                let p = e.path();
                let meta = match e.metadata() {
                    Ok(m) => m,
                    Err(err) => {
                        rejected.push(Notice {
                            path: p.into(),
                            code: Skip::Io,
                            reason: err.to_string(),
                        });
                        continue;
                    }
                };
                if skip_link(&meta) {
                    if e.file_type().is_dir() {
                        entries.skip_current_dir();
                    }
                    rejected.push(Notice {
                        path: p.into(),
                        code: Skip::Link,
                        reason: "link".into(),
                    });
                    continue;
                }
                if meta.is_dir() {
                    continue;
                }
                let ext = p.extension().unwrap_or_default().to_string_lossy();
                let code =
                    if !meta.is_file() || !extensions.iter().any(|v| ext.eq_ignore_ascii_case(v)) {
                        Skip::Unsupported
                    } else if !seen.insert(key(p)) {
                        Skip::Duplicate
                    } else {
                        group.push(Input {
                            id: 0,
                            path: p.into(),
                            source: source.into(),
                            bytes: meta.len(),
                            modified: meta.modified().ok(),
                        });
                        continue;
                    };
                rejected.push(Notice {
                    path: p.into(),
                    code,
                    reason: format!("{code:?}"),
                });
            }
            if directory && group.is_empty() && before == rejected.len() {
                rejected.push(Notice {
                    path: root,
                    code: Skip::Empty,
                    reason: "empty directory".into(),
                });
            }
            group.sort_by(|a, b| natural(&a.path, &b.path));
            batch.extend(group);
        }
        if gui {
            batch.sort_by(|a, b| {
                natural(&a.source, &b.source).then_with(|| natural(&a.path, &b.path))
            });
        }
        if self.origin.is_none() {
            self.origin = batch.first().map(|f| f.source.clone());
        }
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        for file in &mut batch {
            file.id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        self.files.extend(batch);
        Ok(rejected)
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Skip {
    Io,
    Link,
    Duplicate,
    Unsupported,
    Empty,
}
