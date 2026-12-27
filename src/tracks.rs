use serde::Serialize;

#[derive(Default, Serialize, Clone, Debug)]
pub struct Track {
    id: usize,
    codec: String,
    language: String,
    title: String,
    forced: bool,
    pub bitmap: bool,
}
#[derive(Default, Serialize, Clone, Debug)]
pub struct Info {
    duration: f64,
    video: String,
    audio: String,
    size: String,
    pub sound: Vec<Track>,
    pub subs: Vec<Track>,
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
        duration: log
            .lines()
            .find_map(|line| clock(line.trim().strip_prefix("Duration: ")?.split(',').next()?))
            .unwrap_or_default(),
        ..Info::default()
    };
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
        let title = block
            .lines()
            .skip(1)
            .find_map(|line| {
                let (k, v) = line.trim().split_once(':')?;
                k.trim()
                    .eq_ignore_ascii_case("title")
                    .then(|| v.trim().chars().take(120).collect())
            })
            .unwrap_or_default();
        list.push(Track {
            id: list.len(),
            codec: codec.into(),
            language: language.into(),
            title,
            forced: rest.contains("(forced)"),
            bitmap: matches!(
                codec,
                "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub"
            ),
        });
    }
    if let Some(t) = info.sound.first() {
        info.audio = t.codec.clone()
    }
    info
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
}
