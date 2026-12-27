use axum::{
    Json,
    extract::{ConnectInfo, State},
    http::StatusCode as Code,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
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
    fn target(self, stalls: u32) -> u32 {
        if self.buffer > 0 {
            self.buffer
        } else {
            match stalls {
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
}

impl Monitor {
    pub fn new(profile: Profile) -> Self {
        Self {
            profile: Mutex::new(profile),
            clients: Mutex::default(),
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
        clients.retain(|_, v| v.seen.elapsed().as_secs() < 9);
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
            .filter(|(_, v)| v.seen.elapsed().as_secs() < 9)
            .filter_map(|((ip, _), v)| {
                let state = v.state.clone()?;
                Some(Snapshot {
                    ip: *ip,
                    target: profile.target(state.stalls),
                    state,
                    enc: v.meter.lock().unwrap().clone(),
                })
            })
            .collect()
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
        if !p.pc || v.seen.elapsed().as_secs() >= 9 || !Arc::ptr_eq(&v.meter, &self.meter) {
            return false;
        }
        let encoded = self.meter.lock().unwrap().time;
        let target = profile.target(p.stalls) as f64;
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
        return Ok(Code::NO_CONTENT.into_response());
    }
    if p.name.chars().count() > 260
        || p.input.len() > 240
        || p.output.len() > 120
        || [p.buffered, p.duration, p.position]
            .iter()
            .any(|n| !(0.0..=864000.).contains(n))
    {
        return Err(Code::BAD_REQUEST);
    }
    let profile = monitor.config();
    let target = profile.target(p.stalls);
    monitor
        .with_client(addr.ip(), &p.id.clone(), |v| v.state = Some(p))
        .ok_or(Code::BAD_REQUEST)?;
    Ok(
        Json(json!({"height":profile.height,"buffer":profile.buffer,"target":target}))
            .into_response(),
    )
}

pub async fn stats(
    State(app): State<crate::Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<Json<Value>, Code> {
    if !addr.ip().is_loopback() {
        return Err(Code::NOT_FOUND);
    }
    Ok(Json(json!(app.monitor.snapshot())))
}

#[test]
fn legacy_profile_and_auto() {
    let config = serde_json::from_str::<Profile>(r#"{"Height":720,"Buffer":0}"#).unwrap();
    assert_eq!(config.height, 720);
    assert_eq!([0, 1, 3].map(|s| config.target(s)), [15, 30, 60]);
}
