use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
struct Chapter {
    start: f64,
    title: String,
}

#[derive(Default, Serialize, Clone, Debug)]
pub struct Track {
    id: usize,
    codec: String,
    language: String,
    title: String,
    forced: bool,
    pub bitmap: bool,
    pub external: bool,
    #[serde(skip)]
    pub source: Option<(std::path::PathBuf, usize)>,
}
#[derive(Default, Serialize, Clone, Debug)]
pub struct Info {
    title: String,
    duration: f64,
    pub video: String,
    pub hdr: Option<Hdr>,
    audio: String,
    size: String,
    pub sound: Vec<Track>,
    pub subs: Vec<Track>,
    chapters: Vec<Chapter>,
}
impl Info {
    pub fn add_subtitle(&mut self, path: std::path::PathBuf, label: &str) {
        let mut track = Track {
            id: self.subs.len(),
            codec: path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase(),
            external: true,
            source: Some((path, 0)),
            ..Track::default()
        };
        // The player normalizes language aliases in titles for both audio and subtitles.
        for word in label
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
        {
            match word.to_lowercase().as_str() {
                "forced" | "форсированные" | "форс" => track.forced = true,
                _ => {
                    if !track.title.is_empty() {
                        track.title.push(' ');
                    }
                    track.title.push_str(word);
                }
            }
        }
        self.subs.push(track);
    }

    pub fn add_audio(&mut self, path: &std::path::Path, label: &str, extra: Info) {
        for mut track in extra.sound {
            track.source = Some((path.to_owned(), track.id));
            track.external = true;
            track.id = self.sound.len();
            if track.title.is_empty() {
                track.title = label.to_owned();
            } else if !label.is_empty() && !track.title.eq_ignore_ascii_case(label) {
                track.title = format!("{label} · {}", track.title);
            }
            self.sound.push(track);
        }
    }
}

#[test]
fn external_subtitles_follow_embedded_tracks_and_hide_paths() {
    let mut info = Info::default();
    info.subs.push(Track::default());
    info.add_subtitle("private/Show.ru.forced.ASS".into(), "ru.FORCED");
    info.add_subtitle("private/Show.srt".into(), "");
    let sub = &info.subs[1];
    assert!(sub.external && sub.forced && !sub.bitmap);
    assert_eq!(
        (sub.id, sub.codec.as_str(), sub.title.as_str()),
        (1, "ass", "ru")
    );
    assert_eq!(sub.source.as_ref().unwrap().1, 0);
    assert!(!info.subs[2].forced && info.subs[2].title.is_empty());
    assert!(!serde_json::to_string(&info).unwrap().contains("private"));
}

// Only the container's own metadata describes the movie. A later title can
// belong to a chapter, a track, or the generated thumbnail's output stream.
pub fn movie_title(log: &str) -> String {
    tag(log, "title")
}
fn tag(log: &str, name: &str) -> String {
    let mut input = log
        .lines()
        .skip_while(|line| !line.starts_with("Input #0,"));
    input.next();
    if input.next().map(str::trim) != Some("Metadata:") {
        return String::new();
    }
    input
        .take_while(|line| line.starts_with("    "))
        .find_map(|line| {
            let (key, value) = line.trim().split_once(':')?;
            let value = value.trim();
            if !key.trim().eq_ignore_ascii_case(name)
                || value.is_empty()
                || value.contains(char::REPLACEMENT_CHARACTER)
                || value.contains(char::is_control)
            {
                return None;
            }
            Some(value.chars().take(256).collect())
        })
        .unwrap_or_default()
}

#[derive(Default, Clone, Serialize)]
pub struct Summary {
    pub title: String,
    pub duration: f64,
    pub year: String,
    pub genre: String,
    pub poster: bool,
    pub hdr: Option<Hdr>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum Hdr {
    Pq,
    Hlg,
}

// Inspect the transfer characteristic of the first real video stream (0:V:0).
// Neither Main 10, BT.2020 primaries nor a filename is evidence of HDR.
pub fn hdr(log: &str) -> Option<Hdr> {
    let desc = log
        .lines()
        .take_while(|line| !line.starts_with("Output #") && !line.starts_with("Stream mapping:"))
        .filter_map(|line| line.strip_prefix("  Stream #0:")?.split_once(": Video: "))
        .map(|(_, desc)| desc)
        .find(|desc| !desc.contains("(attached pic)"))?;
    desc.split(['/', '(', ')', ',', ' '])
        .find_map(|tag| match tag {
            "smpte2084" => Some(Hdr::Pq),
            "arib-std-b67" => Some(Hdr::Hlg),
            _ => None,
        })
}
pub fn summary(log: &str) -> Summary {
    let year = ["date", "year"]
        .iter()
        .find_map(|name| {
            let value = tag(log, name);
            value
                .get(..4)
                .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
                .map(str::to_owned)
        })
        .unwrap_or_default();
    Summary {
        title: movie_title(log),
        duration: duration(log),
        year,
        genre: tag(log, "genre"),
        poster: false,
        hdr: hdr(log),
    }
}

// FFmpeg exposes MP4 artwork and Matroska image attachments as attached pictures.
// Prefer the full front cover over thumbnails or a back cover.
pub fn cover(log: &str) -> Option<usize> {
    let input = log.split("\nStream mapping:").next()?;
    input
        .split("\n  Stream #0:")
        .skip(1)
        .filter_map(|block| {
            let (index, desc) = block.lines().next()?.split_once(": Video: ")?;
            if !desc.contains("(attached pic)") {
                return None;
            }
            let id = index.split(['[', '(']).next()?.parse().ok()?;
            let filename = block
                .lines()
                .find_map(|line| {
                    let (k, v) = line.trim().split_once(':')?;
                    k.trim()
                        .eq_ignore_ascii_case("filename")
                        .then(|| v.trim().to_ascii_lowercase())
                })
                .unwrap_or_default();
            let rank = match filename.split('.').next()? {
                "cover" | "poster" | "front" => 0,
                "small_cover" | "cover_land" => 1,
                _ if filename.contains("back") => 3,
                _ => 2,
            };
            Some((rank, id))
        })
        .min()
        .map(|(_, id)| id)
}

fn title(block: &str) -> String {
    block
        .lines()
        .skip(1)
        .find_map(|line| {
            let (k, v) = line.trim().split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case("title")
                .then(|| v.trim().chars().take(120).collect())
        })
        .unwrap_or_default()
}

fn chapters(log: &str, duration: f64) -> Vec<Chapter> {
    let mut list = Vec::new();
    let header = log.split("\n  Stream #").next().unwrap_or_default();
    for block in header.split("\n    Chapter #0:").skip(1) {
        let Some(start) = block
            .lines()
            .next()
            .and_then(|line| line.split_once(": start "))
            .and_then(|(_, times)| times.split_once(','))
            .and_then(|(start, _)| start.trim().parse::<f64>().ok())
            .filter(|t| t.is_finite() && *t >= 0. && (duration <= 0. || *t < duration))
        else {
            continue;
        };
        list.push(Chapter {
            start,
            title: title(block),
        });
    }
    list.sort_by(|a, b| a.start.total_cmp(&b.start));
    list.dedup_by(|a, b| a.start == b.start);
    list
}

fn clock(raw: &str) -> Option<f64> {
    let mut time = raw.trim().split(':');
    Some(
        time.next()?.parse::<f64>().ok()? * 3600.
            + time.next()?.parse::<f64>().ok()? * 60.
            + time.next()?.parse::<f64>().ok()?,
    )
}

fn duration(log: &str) -> f64 {
    log.lines()
        .find_map(|line| clock(line.trim().strip_prefix("Duration: ")?.split(',').next()?))
        .filter(|t| t.is_finite() && *t > 0.)
        .unwrap_or_default()
}
pub fn has_input_stream(log: &str) -> bool {
    log.lines()
        .skip_while(|line| !line.starts_with("Input #0,"))
        .any(|line| line.trim_start().starts_with("Stream #0:"))
}

#[test]
fn probe_requires_a_stream_but_no_tags_or_duration() {
    for bad in [
        "",
        "Invalid data found when processing input",
        "Input #0, mov:\n  Duration: N/A",
    ] {
        assert!(!has_input_stream(bad));
    }
    for stream in ["Audio: aac", "Video: h264"] {
        let log = format!("Input #0, mov:\r\n  Duration: N/A\r\n  Stream #0:0: {stream}");
        assert!(has_input_stream(&log));
    }
}

pub fn inspect(log: &str) -> Info {
    let mut info = Info {
        title: movie_title(log),
        duration: duration(log),
        hdr: hdr(log),
        ..Info::default()
    };
    info.chapters = chapters(log, info.duration);
    for block in log.split("\n  Stream #0:").skip(1) {
        let Some((index, desc)) = block.lines().next().and_then(|line| line.split_once(": "))
        else {
            continue;
        };
        let Some((kind, rest)) = desc.split_once(": ") else {
            continue;
        };
        let codec = rest
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches(',');
        let list = match kind {
            "Audio" => &mut info.sound,
            "Subtitle" => &mut info.subs,
            "Video" if info.video.is_empty() && !rest.contains("(attached pic)") => {
                info.video = codec.to_owned();
                for word in rest.split([',', ' ']) {
                    if let Some((x, y)) = word.split_once('x')
                        && x.len() >= 2
                        && y.len() >= 2
                        && x.parse::<u32>().is_ok()
                        && y.parse::<u32>().is_ok()
                    {
                        info.size = word.into();
                        break;
                    }
                }
                continue;
            }
            _ => continue,
        };
        let language = index
            .split_once('(')
            .and_then(|(_, s)| s.split_once(')'))
            .map_or("", |(s, _)| s);
        list.push(Track {
            id: list.len(),
            codec: codec.into(),
            language: language.into(),
            title: title(block),
            forced: rest.contains("(forced)"),
            bitmap: matches!(
                codec,
                "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub"
            ),
            ..Track::default()
        });
    }
    if let Some(t) = info.sound.first() {
        info.audio = t.codec.clone()
    }
    info
}

#[test]
fn hdr_uses_primary_video_transfer_only() {
    let base = "Input #0, mov:\n  Metadata:\n    title : smpte2084\n  Stream #0:0: Video: mjpeg (attached pic)\n  Stream #0:1[0x1](eng): Video: hevc (Main 10), yuv420p10le(tv, bt2020nc/bt2020/";
    for (tag, expected) in [
        ("smpte2084", Some(Hdr::Pq)),
        ("arib-std-b67", Some(Hdr::Hlg)),
        ("bt709", None),
        ("unknown", None),
    ] {
        let log = format!(
            "{base}{tag}, progressive), 3840x2160\n  Stream #0:2: Video: hevc, yuv420p10le(tv, smpte2084)"
        );
        assert_eq!(inspect(&log).hdr, expected);
        assert_eq!(summary(&log).hdr, expected);
    }
    assert_eq!(
        hdr("Output #0, mp4:\n  Stream #0:0: Video: hevc, smpte2084"),
        None
    );
}

#[test]
fn artwork_uses_input_video_attachments_only() {
    let input = "Input #0, mov:\n  Metadata:\n    date : 2023-08-03\n    GENRE : Драма\n  Duration: 00:01:04.25, bitrate: 300 kb/s\n  Stream #0:0: Video: mjpeg\n  Stream #0:2: Audio: aac";
    assert_eq!(cover(input), None);
    let meta = summary(input);
    assert_eq!(
        (meta.year.as_str(), meta.genre.as_str(), meta.duration),
        ("2023", "Драма", 64.25)
    );
    let mp4 = format!("{input}\n  Stream #0:3[0x0](und): Video: png (attached pic)");
    assert_eq!(cover(&mp4), Some(3));
    assert_eq!(
        cover(&format!(
            "{mp4}\n  Stream #0:5: Video: mjpeg (attached pic)\n    Metadata:\n      filename : Cover.JPG"
        )),
        Some(5)
    );
    assert_eq!(
        cover(&format!(
            "{input}\nStream mapping:\n  Stream #0:0: Video: png (attached pic)"
        )),
        None
    );
}

#[test]
fn movie_title_uses_only_input_container_metadata() {
    let tracks = "  Duration: 00:01:00, bitrate: 300 kb/s\n  Chapters:\n    Chapter #0:0: start 0, end 2\n      Metadata:\n        title : Intro\n  Stream #0:1: Audio: aac\n    Metadata:\n      title : Studio\nOutput #0, image2pipe, to 'pipe:1':\n  Metadata:\n    title : Output";
    let header = "Input #0, matroska,webm, from 'file.mkv':\n";
    for metadata in [
        "",
        "  Metadata:\n    title :   \n",
        "  Metadata:\n    encoder : abc\n",
    ] {
        assert_eq!(movie_title(&format!("{header}{metadata}{tracks}")), "");
    }
    let log =
        format!("warning\n{header}  Metadata:\n    TITLE   :  Фильм: Ветер & море  \n{tracks}");
    let info = inspect(&log);
    assert_eq!(info.title, "Фильм: Ветер & море");
    assert_eq!(info.chapters[0].title, "Intro");
    assert_eq!(info.sound[0].title, "Studio");
}

#[test]
fn parses_track_headers() {
    let info = inspect(
        "  Duration: 01:00:18.25, bitrate: 3000 kb/s\n  Stream #0:0[0x1](und): Video: hevc (Main), 3840x2160 [SAR 1:1]\n  Stream #0:1(rus): Audio: ac3, stereo\n      title : Студия\n  Stream #0:2(eng): Audio: aac (LC)\n  Stream #0:3: Subtitle: hdmv_pgs_subtitle (forced)",
    );
    assert_eq!(info.size, "3840x2160");
    assert_eq!(info.duration, 3618.25);
    assert_eq!(info.sound[0].title, "Студия");
    assert_eq!(info.sound[1].language, "eng");
    assert!(info.subs[0].bitmap && info.subs[0].forced);
    assert!(info.chapters.is_empty());
}

#[test]
fn chapter_times_and_titles_are_separate_from_tracks() {
    let info = inspect(
        "  Duration: 00:00:20.00, bitrate: 300 kb/s
  Chapters:
    Chapter #0:0: start 5.250000, end 12.000000
      Metadata:
        title           : Сцена: встреча
    Chapter #0:1: start 0.000000, end 5.250000
    Chapter #0:2: start 5.250000, end 12.000000
    Chapter #0:3: start NaN, end 15.000000
    Chapter #0:4: start 20.000000, end 22.000000
    Chapter #0:5: start 12.000000, end 20.000000
  Stream #0:1: Audio: aac
      title : Студия",
    );
    assert_eq!(info.chapters.len(), 3);
    assert_eq!(info.chapters[0].start, 0.);
    assert_eq!(info.chapters[1].start, 5.25);
    assert_eq!(info.chapters[1].title, "Сцена: встреча");
    assert!(info.chapters[2].title.is_empty());
    assert_eq!(info.sound[0].title, "Студия");
}
