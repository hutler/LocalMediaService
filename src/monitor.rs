use axum::{
    Json,
    body::{Body, Bytes},
    extract::{ConnectInfo, State},
    http::StatusCode as Code,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::HashMap,
    fs,
    net::{IpAddr, SocketAddr},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio_stream::{Stream, StreamExt};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Profile {
    #[serde(alias = "Height")]
    pub height: u32,
    #[serde(alias = "Buffer")]
    pub buffer: u32,
}

pub const HEIGHTS: [u32; 4] = [0, 720, 1080, 2160];
pub const BUFFERS: [u32; 5] = [5, 15, 30, 60, 0];

impl Profile {
    pub fn load(dir: &Path) -> Self {
        fs::read(dir.join("playback.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            .filter(|p| HEIGHTS.contains(&p.height) && BUFFERS.contains(&p.buffer))
            .unwrap_or(Self {
                height: 0,
                buffer: 15,
            })
    }
    pub fn save(self, dir: &Path) -> std::io::Result<()> {
        fs::write(
            dir.join("playback.json"),
            json!({"Height":self.height,"Buffer":self.buffer}).to_string(),
        )
    }
    fn target(self, state: &Pulse) -> u32 {
        let buffer = state.buffer.filter(|_| state.pc).unwrap_or(self.buffer);
        if buffer > 0 {
            buffer
        } else {
            match state.stalls {
                0 => 15,
                1 | 2 => 30,
                _ => 60,
            }
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StreamRange {
    Sdr,
    Pq,
    Hlg,
    HdrToSdr,
}

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Pulse {
    id: String,
    pub name: String,
    pub position: f64,
    pub duration: f64,
    pub buffered: f64,
    // Missing follows the desktop profile. Zero requests adaptive buffering.
    #[serde(skip_serializing_if = "Option::is_none")]
    buffer: Option<u32>,
    pub paused: bool,
    pub pc: bool,
    pub exo: bool,
    pub range: Option<StreamRange>,
    pub input: String,
    pub output: String,
    stalls: u32,
    end: bool,
}

impl Pulse {
    pub fn range_label(&self) -> &'static str {
        match self.range {
            Some(StreamRange::Sdr) => "SDR",
            Some(StreamRange::Pq) => "HDR PQ",
            Some(StreamRange::Hlg) => "HDR HLG",
            Some(StreamRange::HdrToSdr) => "HDR → SDR",
            None => "Режим неизвестен",
        }
    }
}

#[test]
fn playback_range_labels_preserve_missing_reports() {
    for (wire, label) in [
        ("SDR", "SDR"),
        ("PQ", "HDR PQ"),
        ("HLG", "HDR HLG"),
        ("HDR_TO_SDR", "HDR → SDR"),
    ] {
        let p: Pulse = serde_json::from_value(json!({"range":wire, "paused":true})).unwrap();
        assert_eq!(p.range_label(), label);
        assert_eq!(json!(p)["range"], wire);
    }
    for data in [json!({}), json!({"range":null})] {
        let p: Pulse = serde_json::from_value(data).unwrap();
        assert_eq!(p.range_label(), "Режим неизвестен");
    }
}

#[derive(Clone, Default, Serialize)]
pub struct Encoding {
    pub encoder: String,
    pub speed: f64,
    pub mbps: f64,
    #[serde(skip)]
    time: f64,
}

impl Encoding {
    pub fn update(&mut self, line: &str) {
        let Some((key, value)) = line.split_once('=') else {
            return;
        };
        let Ok(n) = value
            .trim_end_matches("kbits/s")
            .trim_end_matches('x')
            .trim()
            .parse::<f64>()
        else {
            return;
        };
        if !n.is_finite() {
            return;
        }
        match key {
            "out_time_us" => self.time = n / 1e6,
            "speed" => self.speed = n,
            "bitrate" => self.mbps = n / 1000.,
            _ => {}
        }
    }
}

type Key = (IpAddr, String);
type Meter = Arc<Mutex<Encoding>>;
const SESSION_TTL: Duration = Duration::from_secs(9);
struct Viewer {
    state: Option<Pulse>,
    seen: Instant,
    meter: Meter,
    delivered_pc: Option<bool>,
    progress: Option<Instant>,
}
impl Viewer {
    fn report(&mut self, p: Pulse) {
        self.seen = Instant::now();
        // A buffered player may not need another range for many minutes.
        // Only advancing playback can renew the sleep request during that time.
        if p.paused || self.delivered_pc != Some(p.pc) {
            self.progress = None;
        } else if p.position > self.state.as_ref().map_or(0., |s| s.position) {
            self.progress = Some(self.seen);
        }
        self.state = Some(p);
    }
}
#[derive(Serialize)]
pub struct Snapshot {
    pub ip: IpAddr,
    pub state: Pulse,
    pub target: u32,
    #[serde(flatten)]
    pub enc: Encoding,
}

pub struct Monitor {
    pub profile: Mutex<Profile>,
    clients: Mutex<HashMap<Key, Viewer>>,
    #[cfg(windows)]
    changed: tokio::sync::Notify,
    #[cfg(windows)]
    power: Mutex<Option<crate::power::SystemRequired>>,
    #[cfg(windows)]
    browsing: Mutex<HashMap<Key, Instant>>,
}

impl Monitor {
    pub fn new(profile: Profile) -> Self {
        Self {
            profile: Mutex::new(profile),
            clients: Mutex::default(),
            #[cfg(windows)]
            changed: tokio::sync::Notify::new(),
            #[cfg(windows)]
            power: Mutex::default(),
            #[cfg(windows)]
            browsing: Mutex::default(),
        }
    }
    pub fn config(&self) -> Profile {
        *self.profile.lock().unwrap()
    }
    fn with_client<T>(&self, ip: IpAddr, id: &str, f: impl FnOnce(&mut Viewer) -> T) -> Option<T> {
        if !valid_id(id) {
            return None;
        }
        let mut clients = self.clients.lock().unwrap();
        clients.retain(|_, v| v.seen.elapsed() < SESSION_TTL);
        let key = (ip, id.to_owned());
        if clients.len() >= 64 && !clients.contains_key(&key) {
            return None;
        }
        let v = clients.entry(key).or_insert_with(|| Viewer {
            state: None,
            seen: Instant::now(),
            meter: Meter::default(),
            delivered_pc: None,
            progress: None,
        });
        Some(f(v))
    }
    pub fn watch(self: &Arc<Self>, ip: IpAddr, id: &str, start: f64) -> Option<Watch> {
        valid_id(id).then(|| Watch {
            monitor: self.clone(),
            key: (ip, id.to_owned()),
            meter: Meter::default(),
            start,
        })
    }
    pub fn snapshot(&self) -> Vec<Snapshot> {
        let profile = self.config();
        self.clients
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, v)| v.seen.elapsed() < SESSION_TTL)
            .filter_map(|((ip, _), v)| {
                let state = v.state.clone()?;
                Some(Snapshot {
                    ip: *ip,
                    target: profile.target(&state),
                    state,
                    enc: v.meter.lock().unwrap().clone(),
                })
            })
            .collect()
    }
}

#[cfg(windows)]
impl Monitor {
    pub fn preventing_sleep(&self) -> bool {
        self.power.lock().unwrap().is_some()
    }

    // Catalog interactions are short leases, separate from playback and viewer counts.
    fn activity(&self, key: Key, end: bool) {
        let mut active = self.browsing.lock().unwrap();
        let now = Instant::now();
        active.retain(|_, expiry| *expiry > now);
        if end {
            active.remove(&key);
        } else if active.len() < 64 || active.contains_key(&key) {
            active.insert(key, now + Duration::from_secs(180));
        }
        self.changed.notify_one();
    }

    fn update_sleep(&self) -> Option<Duration> {
        let playing = self
            .clients
            .lock()
            .unwrap()
            .values()
            .filter_map(|v| SESSION_TTL.checked_sub(v.progress?.elapsed()))
            .max();
        let browsing = self
            .browsing
            .lock()
            .unwrap()
            .values()
            .filter_map(|expiry| expiry.checked_duration_since(Instant::now()))
            .max();
        let remaining = playing.max(browsing);
        let mut request = self.power.lock().unwrap();
        if remaining.is_none() {
            *request = None;
        } else if request.is_none() {
            *request = crate::power::SystemRequired::acquire();
        }
        remaining
    }

    pub async fn manage_sleep(self: Arc<Self>) {
        loop {
            let changed = self.changed.notified();
            match self.update_sleep() {
                Some(ttl) => {
                    let _ = tokio::time::timeout(ttl, changed).await;
                }
                None => changed.await,
            }
        }
    }
}

pub async fn activity(
    State(app): State<crate::Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: axum::http::HeaderMap,
) -> Code {
    // A cross-origin form cannot set this custom header.
    let Some(id) = headers
        .get("x-localmedia-activity")
        .and_then(|v| v.to_str().ok())
        .filter(|id| valid_id(id))
    else {
        return Code::BAD_REQUEST;
    };
    #[cfg(windows)]
    app.monitor.activity(
        (addr.ip(), id.to_owned()),
        headers.contains_key("x-localmedia-end"),
    );
    #[cfg(not(windows))]
    let _ = (app, addr, id);
    Code::NO_CONTENT
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 48 && id.bytes().all(|c| c.is_ascii_alphanumeric())
}

#[derive(Clone)]
pub struct Watch {
    monitor: Arc<Monitor>,
    key: Key,
    pub meter: Meter,
    start: f64,
}
impl Watch {
    fn delivered(&self, pc: bool) {
        self.monitor.with_client(self.key.0, &self.key.1, |v| {
            if v.delivered_pc != Some(pc) {
                v.progress = None;
            }
            v.delivered_pc = Some(pc);
            v.meter = self.meter.clone();
        });
        #[cfg(windows)]
        self.monitor.changed.notify_one();
    }

    // HEAD, failed encoders and empty responses never yield media bytes.
    pub fn body(
        stream: impl Stream<Item = std::io::Result<Bytes>> + Send + 'static,
        mut watch: Option<Self>,
        pc: bool,
    ) -> Body {
        Body::from_stream(stream.map(move |chunk| {
            if chunk.as_ref().is_ok_and(|bytes| !bytes.is_empty())
                && let Some(w) = watch.take()
            {
                w.delivered(pc);
            }
            chunk
        }))
    }

    fn wait(&self) -> bool {
        let profile = self.monitor.config();
        let clients = self.monitor.clients.lock().unwrap();
        let Some(v) = clients.get(&self.key) else {
            return false;
        };
        let Some(p) = &v.state else { return false };
        if !p.pc || v.seen.elapsed() >= SESSION_TTL || !Arc::ptr_eq(&v.meter, &self.meter) {
            return false;
        }
        let encoded = self.meter.lock().unwrap().time;
        let target = profile.target(p) as f64;
        encoded >= 2.
            && (p.buffered >= target
                || (p.buffered >= 1. && self.start + encoded - p.position >= target + 6.))
    }
    pub async fn pace(&self) {
        while self.wait() {
            tokio::time::sleep(Duration::from_millis(150)).await
        }
    }
}

pub async fn pulse(
    State(app): State<crate::Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(p): Json<Pulse>,
) -> Result<Response, Code> {
    let monitor = &app.monitor;
    if p.end {
        monitor.clients.lock().unwrap().remove(&(addr.ip(), p.id));
        #[cfg(windows)]
        monitor.changed.notify_one();
        return Ok(Code::NO_CONTENT.into_response());
    }
    if p.name.chars().count() > 260
        || p.buffer.is_some_and(|b| !BUFFERS.contains(&b))
        || p.input.len() > 240
        || p.output.len() > 120
        || [p.buffered, p.duration, p.position]
            .iter()
            .any(|n| !(0.0..=864000.).contains(n))
    {
        return Err(Code::BAD_REQUEST);
    }
    let profile = monitor.config();
    let target = profile.target(&p);
    monitor
        .with_client(addr.ip(), &p.id.clone(), |v| v.report(p))
        .ok_or(Code::BAD_REQUEST)?;
    #[cfg(windows)]
    monitor.changed.notify_one();
    Ok(
        Json(json!({"height":profile.height,"buffer":profile.buffer,"target":target}))
            .into_response(),
    )
}

pub async fn stats(
    State(app): State<crate::Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<impl IntoResponse, Code> {
    if !addr.ip().is_loopback() {
        return Err(Code::NOT_FOUND);
    }
    let response = Json(app.monitor.snapshot());
    #[cfg(windows)]
    let response = (
        [(
            "x-localmedia-sleep-blocked",
            if app.monitor.preventing_sleep() {
                "1"
            } else {
                "0"
            },
        )],
        response,
    );
    Ok(response)
}

#[cfg(windows)]
#[test]
fn browsing_expires_and_is_independent_per_page() {
    let monitor = Monitor::new(Profile {
        height: 0,
        buffer: 15,
    });
    let key = |id: &str| (IpAddr::from([127, 0, 0, 1]), id.to_owned());
    monitor.activity(key("a"), false);
    monitor.activity(key("b"), false);
    monitor.activity(key("a"), true);
    assert!(monitor.snapshot().is_empty());
    assert!(monitor.update_sleep().unwrap() > Duration::from_secs(170));
    monitor
        .browsing
        .lock()
        .unwrap()
        .insert(key("b"), Instant::now() - Duration::from_secs(1));
    assert!(monitor.update_sleep().is_none());
}

#[cfg(windows)]
#[test]
fn sleep_request_tracks_all_viewers() {
    let monitor = Arc::new(Monitor::new(Profile {
        height: 0,
        buffer: 15,
    }));
    let ip = IpAddr::from([127, 0, 0, 1]);
    let tv = monitor.watch(ip, "tv", 0.).unwrap();
    let browser = monitor.watch(ip, "browser", 0.).unwrap();
    let pulse = |id: &str, paused, pc| {
        monitor
            .with_client(ip, id, |v| {
                v.report(Pulse {
                    paused,
                    pc,
                    position: v.state.as_ref().map_or(1., |p| p.position + 1.),
                    ..Default::default()
                })
            })
            .unwrap();
        monitor.update_sleep();
    };
    assert!(monitor.update_sleep().is_none());
    assert!(!monitor.preventing_sleep());
    pulse("tv", false, true);
    assert!(!monitor.preventing_sleep());
    tv.delivered(true);
    pulse("tv", false, false);
    assert!(!monitor.preventing_sleep());
    pulse("tv", false, true);
    assert!(monitor.preventing_sleep());
    browser.delivered(false);
    pulse("browser", false, false);
    pulse("tv", true, true);
    assert!(monitor.preventing_sleep());
    pulse("browser", true, false);
    assert!(!monitor.preventing_sleep());
    pulse("browser", false, false);
    assert!(monitor.preventing_sleep());
    monitor
        .clients
        .lock()
        .unwrap()
        .values_mut()
        .filter_map(|v| v.progress.as_mut())
        .for_each(|t| *t -= SESSION_TTL);
    assert!(monitor.update_sleep().is_none());
    assert!(!monitor.preventing_sleep());
}

#[test]
fn legacy_profile_and_auto() {
    let config = serde_json::from_str::<Profile>(r#"{"Height":720,"Buffer":0}"#).unwrap();
    assert_eq!(config.height, 720);
    let state = |stalls| Pulse {
        stalls,
        ..Default::default()
    };
    assert_eq!([0, 1, 3].map(|s| config.target(&state(s))), [15, 30, 60]);
}

#[test]
fn buffer_is_scoped_to_the_transcode_session() {
    let monitor = Arc::new(Monitor::new(Profile {
        height: 720,
        buffer: 15,
    }));
    let ip = IpAddr::from([127, 0, 0, 1]);
    let viewer = |id: &str, buffer| {
        let watch = monitor.watch(ip, id, 0.).unwrap();
        watch.delivered(true);
        watch.meter.lock().unwrap().time = 10.;
        monitor
            .with_client(ip, id, |v| {
                v.state = Some(Pulse {
                    id: id.into(),
                    pc: true,
                    buffer,
                    buffered: 8.,
                    stalls: 1,
                    ..Default::default()
                })
            })
            .unwrap();
        watch
    };
    let tv = viewer("tv", Some(5));
    let other = viewer("other", None);
    let auto = viewer("auto", Some(0));
    assert!(tv.wait());
    assert!(!other.wait() && !auto.wait());
    monitor.profile.lock().unwrap().buffer = 60;
    let targets: HashMap<_, _> = monitor
        .snapshot()
        .into_iter()
        .map(|v| (v.state.id, v.target))
        .collect();
    assert_eq!(
        (targets["tv"], targets["other"], targets["auto"]),
        (5, 60, 30)
    );
}
