use crate::catalog::{skip, valid};
use std::fs;
use std::path::{Path, PathBuf};

const AUDIO: &[&str] = &[
    "mka", "aac", "ac3", "eac3", "dts", "m4a", "mp3", "flac", "opus", "ogg", "wav",
];
const AUDIO_FOLDERS: &[&str] = &["audio", "sound", "звук", "озвучка", "аудио"];
const SUBTITLE_FOLDERS: &[&str] = &["subs", "subtitles"];
const LANGS: &[&str] = &[
    "ru",
    "rus",
    "russian",
    "русский",
    "en",
    "eng",
    "english",
    "uk",
    "ukr",
    "ja",
    "jpn",
];

fn suffix<'a>(stem: &'a str, video: &str) -> Option<&'a str> {
    let count = video.chars().count();
    let end = stem
        .char_indices()
        .nth(count)
        .map_or(stem.len(), |(i, _)| i);
    if stem[..end].to_lowercase() != video {
        return None;
    }
    let rest = &stem[end..];
    if !rest.is_empty() && !rest.starts_with(['.', ' ', '-', '_', '[', '(']) {
        return None;
    }
    let tag = rest.trim_matches(['.', ' ', '-', '_', '[', ']', '(', ')']);
    // "Show.1" must not pick up "Show.1.2" or "Show.10".
    if tag.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Some(tag)
}

pub fn subtitle_format(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "srt" => Some("srt"),
        "ass" | "ssa" => Some("ass"),
        "vtt" => Some("webvtt"),
        _ => None,
    }
}

#[derive(Default)]
pub struct Files {
    pub audio: Vec<(PathBuf, String)>,
    pub subtitles: Vec<(PathBuf, String)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Folder {
    Video,
    Audio,
    Subtitles,
}

// Resolve sidecars solely from the already validated video's parent directory.
// Only exact stems plus optional labels are accepted. Never follow links.
pub fn find(video: &Path) -> Files {
    let mut found = Files::default();
    let (Some(parent), Some(stem)) = (video.parent(), video.file_stem().and_then(|s| s.to_str()))
    else {
        return found;
    };
    let stem = stem.to_lowercase();
    let mut dirs = vec![(parent.to_owned(), Folder::Video, String::new())];
    while let Some((dir, folder, label)) = dirs.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !valid(&name) {
                continue;
            }
            let path = Path::new(&name);
            // Inside a dedicated folder allow one level of language/studio labels.
            let child = match folder {
                Folder::Video => match name.to_lowercase().as_str() {
                    s if AUDIO_FOLDERS.contains(&s) => Some((Folder::Audio, "")),
                    s if SUBTITLE_FOLDERS.contains(&s) => Some((Folder::Subtitles, "")),
                    s if LANGS.contains(&s) => Some((Folder::Audio, name.as_str())),
                    _ => None,
                },
                _ if label.is_empty() => Some((folder, name.as_str())),
                _ => None,
            };
            if let Some((kind, tag)) = child
                && let Ok(meta) = entry.metadata()
                && !skip(&meta)
                && meta.is_dir()
            {
                if dirs.len() < 32 {
                    dirs.push((entry.path(), kind, tag.to_owned()));
                }
                continue;
            }
            let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
                continue;
            };
            let tracks = if folder != Folder::Subtitles
                && AUDIO.contains(&ext.to_ascii_lowercase().as_str())
            {
                &mut found.audio
            } else if folder != Folder::Audio && subtitle_format(path).is_some() {
                &mut found.subtitles
            } else {
                continue;
            };
            let Some(tag) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| suffix(s, &stem))
            else {
                continue;
            };
            if let Ok(meta) = entry.metadata()
                && !skip(&meta)
                && meta.is_file()
                && tracks.len() < 16
            {
                tracks.push((entry.path(), format!("{label} {tag}").trim().to_owned()));
            }
        }
    }
    found.audio.sort_unstable();
    found.subtitles.sort_unstable();
    found
}

#[test]
fn subtitle_folders_are_scoped_to_the_video_and_one_label() {
    let root = std::env::temp_dir().join(format!("local-media-subs-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    for dir in ["sUbS/RUS/Extra", "SUBTITLES/Студия", "eng", "Audio"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    let expected = [
        ("Show.1.srt", ""),
        ("sUbS/Show.1.eng.vtt", "eng"),
        ("sUbS/RUS/Show.1.forced.ASS", "RUS forced"),
        ("SUBTITLES/Show.1.ssa", ""),
        ("SUBTITLES/Студия/Show.1.ru.srt", "Студия ru"),
    ];
    for (name, _) in expected {
        fs::write(root.join(name), b"").unwrap();
    }
    for other in [
        "sUbS/Show.10.ru.srt",
        "SUBTITLES/Show.1.2.srt",
        "sUbS/RUS/Extra/Show.1.srt",
        "sUbS/Show.1.mka",
        "SUBTITLES/Студия/Show.1.ac3",
        "eng/Show.1.srt",
        "Audio/Show.1.srt",
        "eng/Show.1.ac3",
    ] {
        fs::write(root.join(other), b"").unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("eng"), root.join("sUbS/Link")).unwrap();
    let files = find(&root.join("Show.1.mkv"));
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(
        files.audio,
        vec![(root.join("eng/Show.1.ac3"), "eng".into())]
    );
    assert_eq!(files.subtitles.len(), expected.len());
    for (name, label) in expected {
        assert!(files.subtitles.contains(&(root.join(name), label.into())));
    }
}

#[test]
fn separate_episode_audio() {
    assert_eq!(
        suffix("Show.S01E02.rus.Studio", "show.s01e02"),
        Some("rus.Studio")
    );
    assert_eq!(suffix("Серия 02", "серия 02"), Some(""));
    assert_eq!(suffix("Show.10.rus", "show.1"), None);
    assert_eq!(suffix("Show.1.2.rus", "show.1"), None);
    assert_eq!(suffix("Other.rus", "show"), None);
}

#[test]
fn matches_only_own_files_and_audio_subfolders() {
    let root = std::env::temp_dir().join(format!("local-media-sound-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("Audio/RUS")).unwrap();
    fs::create_dir(root.join("Extras")).unwrap();
    for file in [
        "Show.1.ru.ac3",
        "Audio/RUS/Show.1.mka",
        "Show.10.ru.ac3",
        "Show.1.exe",
        "Extras/Show.1.eng.wav",
        "Show.1.srt",
        "Show.1.ru.forced.ASS",
        "Show.1 [eng].vtt",
        "Show.1_jpn.ssa",
        "Show.10.ru.srt",
        "Show.1.2.srt",
        "Show.1.srt.bak",
        "Audio/Show.1.srt",
        "Extras/Show.1.srt",
    ] {
        fs::write(root.join(file), b"").unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("Extras"), root.join("Sound")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("Show.10.ru.srt"), root.join("Show.1.ru.srt")).unwrap();
    let files = find(&root.join("Show.1.mkv"));
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(
        files.audio,
        vec![
            (root.join("Audio/RUS/Show.1.mka"), "RUS".into()),
            (root.join("Show.1.ru.ac3"), "ru".into()),
        ]
    );
    assert_eq!(files.subtitles.len(), 4);
    for (name, label) in [
        ("Show.1.srt", ""),
        ("Show.1.ru.forced.ASS", "ru.forced"),
        ("Show.1 [eng].vtt", "eng"),
        ("Show.1_jpn.ssa", "jpn"),
    ] {
        assert!(files.subtitles.contains(&(root.join(name), label.into())));
    }
}
