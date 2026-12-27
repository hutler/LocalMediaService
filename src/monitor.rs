use axum::{
    Json,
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
    pub input: String,
    pub output: String,
    stalls: u32,
    end: bool,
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
        }
    }
    pub fn config(&self) -> Profile {
        *self.profile.lock().unwrap()
    }
    fn with_client<T>(&self, ip: IpAddr, id: &str, f: impl FnOnce(&mut Viewer) -> T) -> Option<T> {
        if id.is_empty() || id.len() > 48 || !id.bytes().all(|c| c.is_ascii_alphanumeric()) {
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
        });
        v.seen = Instant::now();
        Some(f(v))
    }
    pub fn watch(self: &Arc<Self>, ip: IpAddr, id: &str, start: f64) -> Option<Watch> {
        let meter = Meter::default();
        self.with_client(ip, id, |v| v.meter = meter.clone())?;
        Some(Watch {
            monitor: self.clone(),
            key: (ip, id.to_owned()),
            meter,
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

    // One request for all viewers. A transcode starting without a playback
    // heartbeat, an open catalog and a paused player do not count as watching.
    fn update_sleep(&self) -> Option<Duration> {
        let remaining = self
            .clients
            .lock()
            .unwrap()
            .values()
            .filter(|v| v.state.as_ref().is_some_and(|s| !s.paused))
            .filter_map(|v| SESSION_TTL.checked_sub(v.seen.elapsed()))
            .max();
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

pub struct Watch {
    monitor: Arc<Monitor>,
    key: Key,
    pub meter: Meter,
    start: f64,
}
impl Watch {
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
        .with_client(addr.ip(), &p.id.clone(), |v| v.state = Some(p))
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
fn sleep_request_tracks_all_viewers() {
    let monitor = Arc::new(Monitor::new(Profile {
        height: 0,
        buffer: 15,
    }));
    let ip = IpAddr::from([127, 0, 0, 1]);
    let _watch = monitor.watch(ip, "tv", 0.).unwrap();
    let pulse = |id: &str, paused, pc| {
        monitor
            .with_client(ip, id, |v| {
                v.state = Some(Pulse {
                    paused,
                    pc,
                    ..Default::default()
                })
            })
            .unwrap();
        monitor.update_sleep();
    };
    assert!(monitor.update_sleep().is_none());
    assert!(!monitor.preventing_sleep());
    pulse("tv", false, true);
    assert!(monitor.preventing_sleep());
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
        .for_each(|v| v.seen -= SESSION_TTL);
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
