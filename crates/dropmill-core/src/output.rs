use crate::{Cancel, Inputs, key};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};
use tempfile::{Builder, NamedTempFile};

#[derive(Debug, Clone, Default)]
pub struct Destination {
    pub dir: Option<PathBuf>,
    pub name: Option<String>,
    pub suffix: Option<String>,
    pub preserve: bool,
}
pub fn valid_name(s: &str) -> bool {
    !s.trim().is_empty()
        && !s.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\0'])
        && !s.ends_with([' ', '.'])
        && !s.chars().any(char::is_control)
}
fn label(dir: &Path) -> String {
    dir.file_name()
        .and_then(|s| s.to_str())
        .filter(|s| valid_name(s))
        .unwrap_or("merged")
        .into()
}
fn resolve(dir: &Path) -> Result<PathBuf> {
    let p = std::path::absolute(dir)?;
    let mut parent = p.as_path();
    while !parent.try_exists()? {
        parent = parent.parent().context("无效输出目录")?;
    }
    ensure!(parent.is_dir(), "不是目录 {}", parent.display());
    ensure!(
        !fs::metadata(parent)?.permissions().readonly() || cfg!(windows),
        "目录只读，请改选输出目录 {}",
        parent.display()
    );
    Ok(parent.canonicalize()?.join(p.strip_prefix(parent)?))
}
impl Destination {
    pub fn targets(&self, inputs: &Inputs, map: bool, ext: &str) -> Result<Vec<PathBuf>> {
        let origin = inputs.origin.as_ref().context("没有输入文件")?;
        ensure!(valid_name(ext), "无效格式");
        if !map {
            let name = self.name.clone().unwrap_or_else(|| label(origin));
            ensure!(valid_name(&name), "文件名无效");
            return Ok(vec![
                resolve(self.dir.as_ref().unwrap_or(origin))?.join(format!("{name}.{ext}")),
            ]);
        }
        let suffix =
            self.suffix
                .as_deref()
                .unwrap_or(if self.dir.is_some() { "" } else { "_processed" });
        ensure!(
            valid_name(suffix) || (self.dir.is_some() && suffix.is_empty()),
            "源文件旁需要有效的非空后缀"
        );
        ensure!(
            !self.preserve || self.dir.is_some(),
            "保留目录结构需要指定输出目录"
        );
        let mut roots = HashMap::new();
        let mut labels = HashSet::new();
        for f in &inputs.files {
            roots.entry(&f.source).or_insert_with(|| {
                let name = label(&f.source);
                let mut s = name.clone();
                let mut n = 2;
                while !labels.insert(s.to_lowercase()) {
                    s = format!("{name} ({n})");
                    n += 1
                }
                s
            });
        }
        let sources: HashSet<_> = inputs.files.iter().map(|f| key(&f.path)).collect();
        inputs
            .files
            .iter()
            .map(|f| {
                let parent = f.path.parent().unwrap();
                let mut dir = self.dir.clone().unwrap_or_else(|| parent.into());
                if self.preserve {
                    if roots.len() > 1 {
                        dir.push(&roots[&f.source])
                    }
                    dir.push(parent.strip_prefix(&f.source)?);
                }
                let mut name = f.path.file_stem().unwrap().to_owned();
                name.push(suffix);
                name.push(format!(".{ext}"));
                let path = resolve(&dir)?.join(name);
                ensure!(
                    !sources.contains(&key(&path)),
                    "输出与输入重合，请修改后缀或目录 {}",
                    path.display()
                );
                Ok(path)
            })
            .collect()
    }
}

static ACTIVE: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);
fn allocate(base: &Path, used: &mut HashSet<PathBuf>) -> Result<PathBuf> {
    for n in 1u64.. {
        let mut path = base.to_owned();
        if n > 1 {
            let mut s = base.file_stem().context("无效输出名称")?.to_owned();
            s.push(format!(" ({n})."));
            s.push(base.extension().context("缺少扩展名")?);
            path.set_file_name(s);
        }
        match fs::symlink_metadata(&path) {
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        if used.insert(key(&path)) {
            return Ok(path);
        }
    }
    unreachable!()
}
pub fn preview(bases: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut used = ACTIVE.lock().unwrap().clone();
    bases.iter().map(|b| allocate(b, &mut used)).collect()
}
pub struct Reservation {
    base: PathBuf,
    pub path: PathBuf,
}
impl Drop for Reservation {
    fn drop(&mut self) {
        ACTIVE.lock().unwrap().remove(&key(&self.path));
    }
}
impl Reservation {
    pub fn reserve(bases: &[PathBuf]) -> Result<Vec<Self>> {
        let mut active = ACTIVE.lock().unwrap();
        let mut used = active.clone();
        let paths: Vec<_> = bases
            .iter()
            .map(|b| allocate(b, &mut used))
            .collect::<Result<_>>()?;
        *active = used;
        Ok(bases
            .iter()
            .cloned()
            .zip(paths)
            .map(|(base, path)| Self { base, path })
            .collect())
    }
    pub fn temporary(&self) -> Result<NamedTempFile> {
        let parent = self.path.parent().unwrap();
        fs::create_dir_all(parent)?;
        Builder::new()
            .prefix(".dropmill-")
            .suffix(&format!(
                ".{}",
                self.path.extension().unwrap().to_string_lossy()
            ))
            .tempfile_in(parent)
            .with_context(|| format!("无法写入，请改选输出目录 {}", parent.display()))
    }
    pub fn commit(&mut self, mut file: NamedTempFile, cancel: &Cancel) -> Result<PathBuf> {
        ensure!(file.as_file().metadata()?.len() > 0, "空输出");
        file.as_file().sync_all()?;
        loop {
            cancel.check()?;
            match file.persist_noclobber(&self.path) {
                Ok(_) => return Ok(self.path.clone()),
                Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
                    file = e.file;
                    let mut active = ACTIVE.lock().unwrap();
                    let next = allocate(&self.base, &mut active)?;
                    active.remove(&key(&self.path));
                    self.path = next;
                }
                Err(e) => bail!("提交 {} 失败 {e}", self.path.display()),
            }
        }
    }
}
