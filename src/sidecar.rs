mod episode;
use crate::catalog::{skip, valid, video_mime};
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
    // Episode identifiers belong to the video stem, not a language/studio label.
    if tag.starts_with(|c: char| c.is_ascii_digit()) || episode::has_marker(tag) {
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
// Prefer exact names. Only use episode matches that identify a single video.
pub fn find(video: &Path) -> Files {
    let mut found = Files::default();
    let (Some(parent), Some(stem)) = (video.parent(), video.file_stem().and_then(|s| s.to_str()))
    else {
        return found;
    };
    let target = episode::parse(stem).map(|p| p.0);
    let stem = stem.to_lowercase();
    let mut numbered = Files::default();
    let mut unseasoned = Files::default();
    let mut same_season = false;
    let mut other_season = false;
    let mut inferred_season = None;
    let mut conflicting_seasons = false;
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
            let ext = ext.to_ascii_lowercase();
            let Some(base) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if folder == Folder::Video && video_mime(&ext).is_some() {
                if let Some(ep) = target
                    && path.file_name() != video.file_name()
                    && let Some((other, _)) = episode::parse(base)
                    && other.number == ep.number
                    && let Ok(meta) = entry.metadata()
                    && !skip(&meta)
                    && meta.is_file()
                {
                    if ep.season.is_some() && other.season.is_some() && ep.season != other.season {
                        other_season = true;
                    } else {
                        same_season = true;
                    }
                }
                continue;
            }
            let audio = folder != Folder::Subtitles && AUDIO.contains(&ext.as_str());
            if !audio && (folder == Folder::Audio || subtitle_format(path).is_none()) {
                continue;
            }
            let (track, tag) = if let Some(tag) = suffix(base, &stem) {
                (None, tag.to_owned())
            } else if let Some(ep) = target
                && let Some((track, tag)) = episode::parse(base)
                && track.number == ep.number
                && (track.season.is_none() || ep.season.is_none() || track.season == ep.season)
            {
                (Some(track), tag)
            } else {
                continue;
            };
            if !entry
                .metadata()
                .is_ok_and(|meta| !skip(&meta) && meta.is_file())
            {
                continue;
            }
            let files = match track {
                None => &mut found,
                Some(ep) => {
                    if let Some(s) = ep.season {
                        conflicting_seasons |= inferred_season.is_some_and(|prev| prev != s);
                        inferred_season = Some(s);
                        &mut numbered
                    } else {
                        &mut unseasoned
                    }
                }
            };
            let tracks = if audio {
                &mut files.audio
            } else {
                &mut files.subtitles
            };
            if tracks.len() < 16 {
                tracks.push((entry.path(), format!("{label} {tag}").trim().to_owned()));
            }
        }
    }
    for (exact, mut seasonal, mut plain) in [
        (&mut found.audio, numbered.audio, unseasoned.audio),
        (
            &mut found.subtitles,
            numbered.subtitles,
            unseasoned.subtitles,
        ),
    ] {
        exact.sort_unstable();
        if !same_season && !conflicting_seasons {
            seasonal.sort_unstable();
            exact.extend(seasonal);
        }
        if !same_season && !other_season {
            plain.sort_unstable();
            exact.extend(plain);
        }
        exact.truncate(16);
    }
    found
}

#[test]
fn movie_does_not_inherit_episode_tracks() {
    let root = std::env::temp_dir().join(format!("local-media-prefix-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    for stem in ["Show", "Show.S01E01"] {
        for ext in ["mp4", "ru.srt", "ru.mka"] {
            fs::write(root.join(format!("{stem}.{ext}")), b"").unwrap();
        }
    }
    let movie = find(&root.join("Show.mp4"));
    let episode = find(&root.join("Show.S01E01.mp4"));
    fs::remove_dir_all(&root).unwrap();
    for (stem, files) in [("Show", movie), ("Show.S01E01", episode)] {
        assert_eq!(
            files.audio,
            vec![(root.join(format!("{stem}.ru.mka")), "ru".into())]
        );
        assert_eq!(
            files.subtitles,
            vec![(root.join(format!("{stem}.ru.srt")), "ru".into())]
        );
    }
    assert_eq!(suffix("Show.E02.ru", "show"), None);
    assert_eq!(suffix("Show.Серия 2.ru", "show"), None);
    assert_eq!(suffix("Show.ru.Studio 5.1", "show"), Some("ru.Studio 5.1"));
}

#[test]
fn match_both_track_types_by_episode_without_crossing_seasons() {
    let root = std::env::temp_dir().join(format!("local-media-episodes-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    for sub in ["Audio/RUS", "Subs", "Subtitles/eng"] {
        fs::create_dir_all(root.join(sub)).unwrap();
    }
    let video = root.join("Шоу.S01E02.mkv");
    for name in [
        "Шоу.S01E02.mkv",
        "Шоу.S01E02.ru.srt",
        "Шоу.S01E02.en.ac3",
        "Шоу.S01E20.mkv",
        "Audio/RUS/Release.1x02.Studio.mka",
        "Subs/Другой релиз.S01E02.ru.forced.ass",
        "Subtitles/eng/02.srt",
        "Озвучка.Серия 2.ru.aac",
        "Other.S02E02.ru.ac3",
        "Other.S02E02.ru.srt",
        "Subs/020.srt",
        "Sample.02.ac3",
    ] {
        fs::write(root.join(name), b"").unwrap();
    }
    let unique = find(&video);
    fs::write(root.join("Шоу.S02E02.mkv"), b"").unwrap();
    let seasons = find(&video);
    fs::write(root.join("Другое.S01E02.mp4"), b"").unwrap();
    let mixed = find(&video);
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(unique.audio.len(), 3);
    assert_eq!(unique.subtitles.len(), 3);
    assert_eq!(unique.subtitles[2].1, "eng");
    assert_eq!(unique.audio[2].1, "ru");
    assert_eq!(seasons.audio, unique.audio[..2]);
    assert_eq!(seasons.subtitles, unique.subtitles[..2]);
    assert_eq!(seasons.audio[1].1, "RUS Studio");
    assert_eq!(seasons.subtitles[1].1, "ru forced");
    assert_eq!(
        mixed.audio,
        vec![(root.join("Шоу.S01E02.en.ac3"), "en".into())]
    );
    assert_eq!(
        mixed.subtitles,
        vec![(root.join("Шоу.S01E02.ru.srt"), "ru".into())]
    );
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
