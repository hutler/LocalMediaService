use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::{fs, io};

// The first folder retains the original relative URLs and history keys.
// Other folders use a reserved first component, never an absolute client path.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Library(Vec<Folder>);

#[derive(Clone, Serialize, Deserialize)]
struct Folder {
    path: PathBuf,
    name: String,
}

impl Library {
    pub fn single(path: PathBuf) -> Self {
        Self(vec![Folder {
            path,
            name: String::new(),
        }])
    }

    // Resolve the original source again after a root is removed or reordered.
    // Never let an old playlist silently switch to a different mounted folder.
    pub fn catalog_dir(&self, path: &Path) -> Option<String> {
        if !path.is_absolute()
            || path
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        {
            return None;
        }
        for (i, root) in self.0.iter().enumerate() {
            let tail = path.strip_prefix(&root.path).ok();
            // The picker and --local can spell the same Windows directory with
            // different case, an 8.3 alias or a verbatim prefix. Resolve only
            // the root so catalog::resolve still checks every child for links.
            #[cfg(windows)]
            let tail = tail.or_else(|| {
                let prefix: PathBuf = path
                    .components()
                    .take(root.path.components().count())
                    .collect();
                if fs::canonicalize(&prefix).ok()? != fs::canonicalize(&root.path).ok()? {
                    return None;
                }
                path.strip_prefix(prefix).ok()
            });
            let Some(tail) = tail else {
                continue;
            };
            let mut parts = Vec::new();
            if i > 0 {
                parts.push(format!(":lib:{}", root.name));
            }
            for c in tail.components() {
                let std::path::Component::Normal(s) = c else {
                    return None;
                };
                parts.push(s.to_str()?.to_owned());
            }
            let rel = parts.join("/");
            crate::catalog::resolve(self, &rel, true).ok()?;
            return Some(rel);
        }
        None
    }

    pub fn first(&self) -> Option<&Path> {
        self.0.first().map(|f| f.path.as_path())
    }

    pub fn available(&self) -> bool {
        self.0.iter().any(|f| accessible(&f.path))
    }

    pub fn mounts(&self) -> impl Iterator<Item = &str> {
        self.0.iter().skip(1).map(|f| f.name.as_str())
    }

    pub fn locate<'a>(&self, rel: &'a str) -> Option<(&Path, &'a str)> {
        let (root, rest) = if let Some(tail) = rel.strip_prefix(":lib:") {
            let (name, rest) = tail.split_once('/').unwrap_or((tail, ""));
            let folder = self.0.iter().skip(1).find(|f| f.name == name)?;
            (folder.path.as_path(), rest)
        } else {
            (self.first()?, rel)
        };
        accessible(root).then_some((root, rest))
    }
}

fn accessible(path: &Path) -> bool {
    path.is_absolute()
        && path
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && !crate::catalog::skip(&m))
}

#[cfg(windows)]
impl Library {
    pub fn folders(&self) -> impl Iterator<Item = &Path> {
        self.0.iter().map(|f| f.path.as_path())
    }

    pub fn load(dir: &Path, legacy: Option<PathBuf>) -> io::Result<Self> {
        let bytes = match fs::read(dir.join("folders.json")) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(legacy.map(Self::single).unwrap_or_default());
            }
            Err(e) => return Err(e),
        };
        let library: Self = serde_json::from_slice(&bytes)?;
        for (i, f) in library.0.iter().enumerate() {
            if !f.path.is_absolute()
                || (i > 0
                    && (!crate::catalog::valid(&f.name)
                        || library.0[1..i].iter().any(|prev| prev.name == f.name)))
            {
                return Err(io::Error::other("Некорректная запись в folders.json"));
            }
        }
        Ok(library)
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let tmp = dir.join("folders.json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, dir.join("folders.json"))
    }

    pub fn remove(&mut self, index: usize) {
        self.0.remove(index);
    }

    pub fn add(&mut self, path: PathBuf, replace: Option<usize>) -> io::Result<()> {
        if !accessible(&path) || path.parent().is_none() {
            return Err(io::Error::other(
                "Выберите доступную папку с видео, не корень диска или ссылку.",
            ));
        }
        let canonical = fs::canonicalize(&path)?;
        for (i, previous) in self.folders().enumerate() {
            if Some(i) == replace {
                continue;
            }
            let other = fs::canonicalize(previous).unwrap_or_else(|_| previous.to_owned());
            if canonical.starts_with(&other) || other.starts_with(&canonical) {
                return Err(io::Error::other(
                    "Эта папка уже подключена или пересекается с другой папкой библиотеки.",
                ));
            }
        }
        let base = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| crate::catalog::valid(n))
            .ok_or_else(|| io::Error::other("Недопустимое имя папки"))?;
        let mut name = base.to_owned();
        let mut suffix = 2;
        while self
            .0
            .iter()
            .enumerate()
            .skip(1)
            .any(|(i, f)| Some(i) != replace && f.name.eq_ignore_ascii_case(&name))
        {
            name = format!("{base} ({suffix})");
            suffix += 1;
        }
        let folder = Folder { path, name };
        if let Some(i) = replace {
            self.0[i] = folder;
        } else {
            self.0.push(folder);
        }
        Ok(())
    }
}

#[cfg(windows)]
#[test]
fn separate_folders_keep_legacy_urls_and_scope() {
    use crate::catalog::resolve;
    let base = std::env::temp_dir().join(format!("lms-folders-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    let roots = ["A", "B", "C"].map(|part| base.join(part).join("Фильмы"));
    for (i, path) in roots.iter().enumerate() {
        fs::create_dir_all(path.join("Season")).unwrap();
        fs::write(path.join("Season/1.mp4"), [i as u8]).unwrap();
    }
    let mut lib = Library::load(&base, Some(roots[0].clone())).unwrap();
    assert!(lib.add(roots[0].clone(), None).is_err());
    assert!(lib.add(roots[0].join("Season"), None).is_err());
    lib.add(roots[1].clone(), None).unwrap();
    lib.add(roots[2].clone(), None).unwrap();
    lib.save(&base).unwrap();
    let mut lib = Library::load(&base, None).unwrap();
    for (i, prefix) in ["", ":lib:Фильмы/", ":lib:Фильмы (2)/"].iter().enumerate() {
        let path = resolve(&lib, &format!("{prefix}Season/1.mp4"), false).unwrap();
        assert_eq!(fs::read(path).unwrap(), [i as u8]);
    }
    for bad in [
        ":lib:Фильмы/../1.mp4",
        ":lib:Фильмы/C:/1.mp4",
        ":lib:missing/1.mp4",
        ":lib:Фильмы/:lib:Фильмы (2)/1.mp4",
        ":lib:Фильмы/Season/1.txt",
    ] {
        assert!(resolve(&lib, bad, false).is_err());
    }
    lib.remove(1);
    lib.save(&base).unwrap();
    let lib = Library::load(&base, None).unwrap();
    assert!(resolve(&lib, ":lib:Фильмы/Season/1.mp4", false).is_err());
    assert!(resolve(&lib, ":lib:Фильмы (2)/Season/1.mp4", false).is_ok());
    assert!(roots[1].join("Season/1.mp4").is_file());
    fs::remove_dir_all(&base).unwrap();
}
