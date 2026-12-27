// Match the common episode notations used by Modules/Series.js. Keep the
// part after the episode for the translation label, not the release name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Episode {
    pub season: Option<u16>,
    pub number: u16,
}

fn number(s: &str, digits: usize) -> Option<u16> {
    if s.len() > digits || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn marked(words: &[&str], markers: &[&str], digits: usize) -> Option<(u16, usize)> {
    let tail = markers
        .iter()
        .find_map(|p| words.first()?.strip_prefix(p))?;
    if tail.is_empty() {
        Some((number(words.get(1)?, digits)?, 2))
    } else {
        Some((number(tail, digits)?, 1))
    }
}

const EP: &[&str] = &["episode", "ep", "e", "серия", "эпизод"];
const SEASON: &[&str] = &["season", "сезон", "s"];

fn explicit(words: &[&str]) -> Option<(Episode, usize)> {
    let word = words[0];
    if let Some(rest) = word.strip_prefix('s')
        && let Some((s, e)) = rest.split_once('e')
        && let Some(season) = number(s, 3)
        && let Some(number) = number(e.strip_prefix('p').unwrap_or(e), 4)
    {
        return Some((
            Episode {
                season: Some(season),
                number,
            },
            1,
        ));
    }
    if let Some((s, e)) = word.split_once(['x', 'х'])
        && let Some(season) = number(s, 2)
        && let Some(number) = number(e, 3)
    {
        return Some((
            Episode {
                season: Some(season),
                number,
            },
            1,
        ));
    }
    if let Some((season, used)) = marked(words, SEASON, 3)
        && let Some((number, len)) = marked(&words[used..], EP, 4)
    {
        return Some((
            Episode {
                season: Some(season),
                number,
            },
            used + len,
        ));
    }
    if let Some((number, used)) = marked(words, EP, 4) {
        return Some((
            Episode {
                season: None,
                number,
            },
            used,
        ));
    }
    if let Some(n) = number(word, 4) {
        if matches!(words.get(1), Some(&"серия" | &"эпизод")) {
            return Some((
                Episode {
                    season: None,
                    number: n,
                },
                2,
            ));
        }
        if n < 100 && matches!(words.get(1), Some(&"x" | &"х")) {
            return Some((
                Episode {
                    season: Some(n),
                    number: number(words.get(2)?, 3)?,
                },
                3,
            ));
        }
    }
    None
}

pub(super) fn has_marker(label: &str) -> bool {
    let lower = label.to_lowercase();
    let words: Vec<_> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    (0..words.len()).any(|i| explicit(&words[i..]).is_some())
}

pub(super) fn parse(stem: &str) -> Option<(Episode, String)> {
    let lower = stem.to_lowercase();
    let split = |c: char| !c.is_alphanumeric();
    let words: Vec<_> = lower.split(split).filter(|s| !s.is_empty()).collect();
    if words.iter().any(|w| {
        matches!(
            *w,
            "sample" | "trailer" | "тизер" | "трейлер" | "бонус" | "extra" | "extras"
        )
    }) {
        return None;
    }
    let mut matched = None;
    let mut plain = None;
    let mut ambiguous = false;
    let mut i = 0;
    while i < words.len() {
        if let Some((ep, used)) = explicit(&words[i..]) {
            if matched.is_some() {
                return None;
            }
            matched = Some((ep, i, i + used));
            i += used;
        } else {
            // Bare numbers must be unambiguous. Ignore years, resolutions,
            // codec names and standalone season numbers.
            if let Some(n) = number(words[i], 3)
                && (words.len() == 1 || !matches!(n, 240 | 360 | 480 | 576 | 720))
                && (i == 0 || !SEASON.contains(&words[i - 1]))
            {
                ambiguous |= plain.is_some();
                plain = Some((
                    Episode {
                        season: None,
                        number: n,
                    },
                    i,
                    i + 1,
                ));
            }
            i += 1;
        }
    }
    let (ep, start, end) = matched.or(if ambiguous { None } else { plain })?;
    // Keep language/forced markers even in names such as "RUS.E02.srt".
    let tag = stem
        .split(split)
        .filter(|s| !s.is_empty())
        .enumerate()
        .filter_map(|(i, word)| {
            let token = *words.get(i)?;
            (i >= end
                || i < start
                    && (super::LANGS.contains(&token)
                        || matches!(token, "forced" | "форсированные" | "форс")))
            .then_some(word)
        })
        .collect::<Vec<_>>()
        .join(" ");
    Some((ep, tag))
}

#[test]
fn episode_names_and_labels() {
    for s in [
        "Title.S01E02",
        "Other 1x02",
        "1 х 02",
        "Сезон 1 Серия 2",
        "S1.Ep02",
    ] {
        assert_eq!(
            parse(s).unwrap().0,
            Episode {
                season: Some(1),
                number: 2
            },
            "{s}"
        );
    }
    for s in [
        "02",
        "Серия 02",
        "Show EP2",
        "02 - Название",
        "Раздача [02] [1080p]",
        "Другое 2.ru",
        "2 серия",
    ] {
        assert_eq!(
            parse(s).unwrap().0,
            Episode {
                season: None,
                number: 2
            },
            "{s}"
        );
    }
    assert_eq!(parse("Другое.S01E2.ru.Студия").unwrap().1, "ru Студия");
    assert_eq!(parse("RUS.Forced.E02").unwrap().1, "RUS Forced");
    for s in [
        "Film 2024",
        "Show 720p",
        "Video 1920x1080",
        "Сезон 2",
        "trailer 02",
        "Film 5.1",
        "Show 01 02",
        "E01-E02",
    ] {
        assert_eq!(parse(s), None, "{s}");
    }
}
