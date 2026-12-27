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
    video: String,
    audio: String,
    size: String,
    pub sound: Vec<Track>,
    pub subs: Vec<Track>,
    chapters: Vec<Chapter>,
}
impl Info {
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

// Only the container's own metadata describes the movie. A later title can
// belong to a chapter, a track, or the generated thumbnail's output stream.
pub fn movie_title(log: &str) -> String {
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
            if !key.trim().eq_ignore_ascii_case("title")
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

pub fn inspect(log: &str) -> Info {
    let mut info = Info {
        title: movie_title(log),
        duration: log
            .lines()
            .find_map(|line| clock(line.trim().strip_prefix("Duration: ")?.split(',').next()?))
            .unwrap_or_default(),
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
