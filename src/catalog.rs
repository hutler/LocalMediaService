use crate::{Params, Shared, extensions};
use axum::{
    Json,
    body::Body,
    extract::{ConnectInfo, Query, State},
    http::{HeaderMap, StatusCode as Code, header::*},
    response::Response,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::SeekFrom,
    net::SocketAddr,
    path::{Path, PathBuf},
};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

// The catalog and the original-file response share one allowlist.
pub(crate) fn video_mime(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "avi" | "divx" => "video/x-msvideo",
        "webm" => "video/webm",
        "wmv" => "video/x-ms-wmv",
        "flv" => "video/x-flv",
        "mpg" | "mpeg" | "m2v" | "vob" => "video/mpeg",
        "ts" | "mts" | "m2ts" => "video/mp2t",
        "3gp" => "video/3gpp",
        "ogv" => "video/ogg",
        _ => return None,
    })
}
pub(crate) fn skip(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & (0x400 | 0x2 | 0x4) != 0
    }
    #[cfg(unix)]
    {
        meta.file_type().is_symlink()
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
pub(crate) fn valid(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with('.')
        && !part.ends_with(['.', ' '])
        && !part
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
}

pub fn resolve(
    library: &crate::library::Library,
    rel: &str,
    folder: bool,
) -> Result<PathBuf, Code> {
    let (root, rel) = library.locate(rel).ok_or(Code::NOT_FOUND)?;
    if rel.is_empty() && folder {
        return Ok(root.to_owned());
    }
    let mut path = root.to_path_buf();
    for part in rel.split('/') {
        if !valid(part) {
            return Err(Code::NOT_FOUND);
        }
        path.push(part);
        let meta = fs::symlink_metadata(&path).map_err(|_| Code::NOT_FOUND)?;
        if skip(&meta) {
            return Err(Code::NOT_FOUND);
        }
    }
    if (folder && path.is_dir())
        || (!folder && video_mime(&extension(&path)).is_some() && path.is_file())
    {
        Ok(path)
    } else {
        Err(Code::NOT_FOUND)
    }
}

#[derive(Serialize)]
pub struct Entry {
    name: String,
    size: Option<u64>,
    stamp: String,
}

fn stamp(meta: &fs::Metadata) -> Option<String> {
    Some(
        meta.modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            .to_string(),
    )
}

// Check a single saved video without enumerating its directory or starting FFmpeg.
pub async fn entry(
    State(app): State<Shared>,
    Query(q): Query<Params>,
) -> Result<Json<Entry>, Code> {
    let path = resolve(&app.root, &q.p, false)?;
    let meta = fs::symlink_metadata(&path).map_err(|_| Code::NOT_FOUND)?;
    if skip(&meta) || !meta.is_file() {
        return Err(Code::NOT_FOUND);
    }
    Ok(Json(Entry {
        name: path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(Code::NOT_FOUND)?
            .into(),
        size: Some(meta.len()),
        stamp: stamp(&meta).ok_or(Code::NOT_FOUND)?,
    }))
}

// Compare digit runs by their significant length, then digits. No integer
// conversion, so even long numbers and mixed zero padding are supported.
fn sort_key(name: &str) -> Vec<u8> {
    let lower = name.to_lowercase();
    let mut rest = lower.as_bytes();
    let mut key = Vec::with_capacity(rest.len());
    while let Some(&first) = rest.first() {
        if first.is_ascii_digit() {
            let n = rest.iter().take_while(|c| c.is_ascii_digit()).count();
            let zeros = rest[..n].iter().take_while(|&&c| c == b'0').count();
            key.push(b'0');
            key.extend_from_slice(&((n - zeros) as u32).to_be_bytes());
            key.extend_from_slice(&rest[zeros..n]);
            rest = &rest[n..];
        } else {
            key.push(first);
            rest = &rest[1..];
        }
    }
    key
}

#[test]
fn numeric_episode_order() {
    let mut names = [
        "Сезон 10",
        "Сезон 2",
        "Show.S2E1",
        "Show.S01E10",
        "show.S1E2",
        "Show.S1E01",
    ];
    names.sort_by_cached_key(|s| sort_key(s));
    assert_eq!(
        names,
        [
            "Show.S1E01",
            "show.S1E2",
            "Show.S01E10",
            "Show.S2E1",
            "Сезон 2",
            "Сезон 10"
        ]
    );
}

fn directory_entries(root: &crate::library::Library, path: &str) -> Result<Vec<Entry>, Code> {
    let directory =
        resolve(root, path, true).and_then(|dir| fs::read_dir(dir).map_err(|_| Code::NOT_FOUND));
    if directory.is_err() && (!path.is_empty() || root.mounts().next().is_none()) {
        return Err(Code::NOT_FOUND);
    }
    let mut entries: Vec<Entry> = directory
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            let name = entry.file_name().into_string().ok()?;
            if !valid(&name)
                || skip(&meta)
                || (!meta.is_dir()
                    && (!meta.is_file() || video_mime(&extension(&entry.path())).is_none()))
            {
                return None;
            }
            let stamp = stamp(&meta)?;
            Some(Entry {
                name,
                size: meta.is_file().then_some(meta.len()),
                stamp,
            })
        })
        .collect();
    if path.is_empty() {
        entries.extend(root.mounts().map(|name| Entry {
            name: format!(":lib:{name}"),
            size: None,
            stamp: String::new(),
        }));
    }
    entries.sort_by_cached_key(|e| {
        (
            e.size.is_some(),
            sort_key(e.name.strip_prefix(":lib:").unwrap_or(&e.name)),
        )
    });
    Ok(entries)
}

#[derive(serde::Deserialize)]
pub struct PlaylistQuery {
    p: String,
    #[serde(default)]
    recursive: bool,
    shared: Option<String>,
}

#[derive(Serialize)]
pub struct Playlist {
    folders: Vec<(String, Vec<Entry>)>,
    skipped: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    preferred: Vec<String>,
}

// Keep paths relative and recheck each folder, including mounted libraries.
// The permit stays with the worker even if its HTTP client disconnects.
pub async fn playlist(
    State(app): State<Shared>,
    Query(q): Query<PlaylistQuery>,
) -> Result<Json<Playlist>, Code> {
    static SCANS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let permit = SCANS.try_acquire().map_err(|_| Code::TOO_MANY_REQUESTS)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let recipe = if let Some(name) = q.shared {
            Some(crate::shared_lists::find(&app.root, &name, &q.p)?)
        } else {
            None
        };
        let mut result = collect(&app.root, q.p.clone(), q.recursive, recipe.is_some())?;
        if let Some(recipe) = recipe {
            let path = |item: &str| {
                if q.p.is_empty() {
                    item.to_owned()
                } else {
                    format!("{}/{item}", q.p)
                }
            };
            let excluded: std::collections::HashSet<_> =
                recipe.excluded.iter().map(|p| path(p)).collect();
            for (dir, items) in &mut result.folders {
                items.retain(|entry| !excluded.contains(&join(dir, &entry.name)));
            }
            if !recipe.items.is_empty() {
                let available: std::collections::HashSet<_> = result.paths().collect();
                result.preferred = recipe
                    .items
                    .iter()
                    .map(|p| path(p))
                    .filter(|p| available.contains(p))
                    .collect();
            }
        }
        Ok(Json(result))
    })
    .await
    .map_err(|_| Code::INTERNAL_SERVER_ERROR)?
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}
impl Playlist {
    fn paths(&self) -> impl Iterator<Item = String> + '_ {
        self.folders
            .iter()
            .flat_map(|(dir, items)| items.iter().map(move |e| join(dir, &e.name)))
    }
}
#[cfg(windows)]
pub fn preview(dir: PathBuf, recursive: bool) -> Result<Vec<String>, Code> {
    let root = crate::library::Library::single(dir);
    Ok(collect(&root, String::new(), recursive, true)?
        .paths()
        .collect())
}
fn collect(
    root: &crate::library::Library,
    folder: String,
    recursive: bool,
    single_root: bool,
) -> Result<Playlist, Code> {
    let mut result = Playlist {
        preferred: Vec::new(),
        folders: Vec::new(),
        skipped: 0,
    };
    let mut dirs = std::collections::VecDeque::from([folder]);
    let mut count = 0;
    while let Some(dir) = dirs.pop_front() {
        let mut entries = match directory_entries(root, &dir) {
            Ok(items) => items,
            Err(code) if count == 0 => return Err(code),
            Err(_) => {
                result.skipped += 1;
                continue;
            }
        };
        count += entries.len();
        if count > 100_000 {
            return Err(Code::PAYLOAD_TOO_LARGE);
        }
        if recursive {
            for e in entries.iter().filter(|e| e.size.is_none()) {
                if single_root && e.name.starts_with(":lib:") {
                    continue;
                }
                dirs.push_back(join(&dir, &e.name));
            }
        }
        entries.retain(|e| e.size.is_some());
        if !entries.is_empty() {
            result.folders.push((dir, entries))
        }
    }
    Ok(result)
}

pub async fn list(State(app): State<Shared>, Query(q): Query<Params>) -> Result<Json<Value>, Code> {
    let root = app.root.clone();
    let entries = tokio::task::spawn_blocking(move || directory_entries(&root, &q.p))
        .await
        .map_err(|_| Code::INTERNAL_SERVER_ERROR)??;
    Ok(Json(
        json!({"entries":entries,"ffmpeg":app.media.available(),"modules":extensions::options(&app)}),
    ))
}

fn range(raw: &str, len: u64) -> Option<(u64, u64)> {
    if len == 0 {
        return None;
    }
    let (a, b) = raw.strip_prefix("bytes=")?.split_once('-')?;
    if a.is_empty() {
        let n = b.parse::<u64>().ok()?;
        return (n > 0).then_some((len.saturating_sub(n), len - 1));
    }
    let start = a.parse::<u64>().ok()?;
    let end = if b.is_empty() {
        len - 1
    } else {
        b.parse::<u64>().ok()?.min(len - 1)
    };
    (start <= end).then_some((start, end))
}

pub async fn file(
    State(app): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Query(q): Query<Params>,
    headers: HeaderMap,
) -> Result<Response, Code> {
    let path = resolve(&app.root, &q.p, false)?;
    let mime = video_mime(&extension(&path)).ok_or(Code::NOT_FOUND)?;
    let mut f = tokio::fs::File::open(path)
        .await
        .map_err(|_| Code::NOT_FOUND)?;
    let len = f.metadata().await.map_err(|_| Code::NOT_FOUND)?.len();
    let mut res = Response::builder()
        .header(CONTENT_TYPE, mime)
        .header(ACCEPT_RANGES, "bytes");
    let mut count = len;
    if let Some(raw) = headers.get(RANGE).and_then(|v| v.to_str().ok()) {
        let Some((a, b)) = range(raw, len) else {
            return Ok(res
                .status(416)
                .header(CONTENT_RANGE, format!("bytes */{len}"))
                .body(Body::empty())
                .unwrap());
        };
        count = b - a + 1;
        f.seek(SeekFrom::Start(a))
            .await
            .map_err(|_| Code::NOT_FOUND)?;
        res = res
            .status(206)
            .header(CONTENT_RANGE, format!("bytes {a}-{b}/{len}"));
    }
    let reader = ReaderStream::with_capacity(f.take(count), 128 * 1024);
    let watch = app.monitor.watch(addr.ip(), &q.sid, 0.);
    Ok(res
        .header(CONTENT_LENGTH, count)
        .body(crate::monitor::Watch::body(reader, watch, false))
        .unwrap())
}

#[test]
fn ranges() {
    assert_eq!(range("bytes=30-90", 50), Some((30, 49)));
    assert_eq!(range("bytes=10-", 50), Some((10, 49)));
    assert_eq!(range("bytes=-12", 50), Some((38, 49)));
    assert_eq!(range("bytes=50-", 50), None);
    assert_eq!(range("bytes=10-4", 50), None);
    assert_eq!(range("bytes=-0", 50), None);
    assert_eq!(range("bytes=0-", 0), None);
}

#[test]
fn path_segments() {
    for bad in ["..", ".", "file:stream", "../a", "C:", "a\\b", "x. ", ""] {
        assert!(!valid(bad))
    }
    assert!(valid("Мой фильм #2.mkv"));
}
