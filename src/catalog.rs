use crate::{Params, Shared, extensions};
use axum::{
    Json,
    body::Body,
    extract::{Query, State},
    http::{HeaderMap, StatusCode as Code, header::*},
    response::Response,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::SeekFrom,
    path::{Path, PathBuf},
};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

pub(crate) const EXTS: &[&str] = &[
    "mp4", "m4v", "mkv", "mov", "avi", "webm", "wmv", "flv", "mpg", "mpeg", "ts", "mts", "m2ts",
    "3gp", "ogv", "vob", "divx", "m2v",
];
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

pub fn resolve(root: &Path, rel: &str, folder: bool) -> Result<PathBuf, Code> {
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
        || (!folder && EXTS.contains(&extension(&path).as_str()) && path.is_file())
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

pub async fn list(State(app): State<Shared>, Query(q): Query<Params>) -> Result<Json<Value>, Code> {
    let root = app.root.clone();
    let entries = tokio::task::spawn_blocking(move || {
        let dir = resolve(&root, &q.p, true)?;
        let mut entries: Vec<Entry> = fs::read_dir(dir)
            .map_err(|_| Code::NOT_FOUND)?
            .flatten()
            .filter_map(|entry| {
                let meta = entry.metadata().ok()?;
                let name = entry.file_name().into_string().ok()?;
                if !valid(&name)
                    || skip(&meta)
                    || (!meta.is_dir() && !EXTS.contains(&extension(&entry.path()).as_str()))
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
        entries.sort_by_cached_key(|e| (e.size.is_some(), sort_key(&e.name)));
        Ok::<_, Code>(entries)
    })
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
    Query(q): Query<Params>,
    headers: HeaderMap,
) -> Result<Response, Code> {
    let path = resolve(&app.root, &q.p, false)?;
    let mime = match extension(&path).as_str() {
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        _ => "video/mp4",
    };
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
    Ok(res
        .header(CONTENT_LENGTH, count)
        .body(Body::from_stream(reader))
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
