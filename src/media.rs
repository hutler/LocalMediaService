use crate::{
    monitor::Watch,
    tracks::{self, Info, Summary},
};
use axum::{
    body::Bytes,
    http::{StatusCode as Code, header::CONTENT_TYPE},
    response::Response,
};
use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Mutex,
    time::{Duration, SystemTime},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::Command,
    sync::{Semaphore, mpsc},
    time::timeout,
};
use tokio_stream::wrappers::ReceiverStream;

const LIMIT: usize = 32 * 1024 * 1024;
// Resize before the floating-point work. PQ and HLG use different transfer
// functions, decoded by zscale from the input frame. Clear HDR side data on SDR.
fn tone_map(dims: &str) -> String {
    format!(
        "scale={dims},format=yuv420p10le,\
        zscale=min=2020_ncl:pin=2020:t=linear:npl=100,format=gbrpf32le,\
        zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p,\
        sidedata=delete:MASTERING_DISPLAY_METADATA,sidedata=delete:CONTENT_LIGHT_LEVEL,\
        sidedata=delete:DYNAMIC_HDR_PLUS"
    )
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Preview,
    HdrFrame,
    Info,
    Caption(usize),
}
struct Item {
    path: PathBuf,
    changed: SystemTime,
    kind: Kind,
    bytes: Bytes,
    summary: Summary,
}
impl Item {
    fn cost(&self) -> usize {
        self.bytes.len()
            + self.summary.title.len()
            + self.summary.year.len()
            + self.summary.genre.len()
            + 512
    }
}
#[derive(Default)]
struct Cache {
    items: VecDeque<Item>,
    size: usize,
}
impl Cache {
    fn add(&mut self, item: Item) {
        let cost = item.cost();
        if cost > LIMIT {
            return;
        }
        while self.size + cost > LIMIT {
            if let Some(old) = self.items.pop_front() {
                self.size -= old.cost()
            }
        }
        self.size += cost;
        self.items.push_back(item);
    }
}

pub struct Media {
    ffmpeg: Option<PathBuf>,
    cache: Mutex<Cache>,
    previews: Semaphore,
    probes: Semaphore,
    streams: std::sync::Arc<Semaphore>,
}

impl Media {
    pub fn new(ffmpeg: Option<PathBuf>) -> Self {
        Self {
            ffmpeg,
            cache: Mutex::default(),
            previews: Semaphore::new(2),
            probes: Semaphore::new(2),
            streams: std::sync::Arc::new(Semaphore::new(2)),
        }
    }
    pub fn available(&self) -> bool {
        self.ffmpeg.is_some()
    }
    fn command(&self) -> Result<Command, Code> {
        let mut cmd = Command::new(self.ffmpeg.as_ref().ok_or(Code::SERVICE_UNAVAILABLE)?);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        cmd.args(["-nostdin", "-hide_banner", "-nostats"]);
        Ok(cmd)
    }
    fn input(cmd: &mut Command, path: &Path) {
        cmd.args([
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,matroska,webm,avi,asf,flv,mpeg,mpegts,mpegvideo,ogg,m4v,mp4,m4a,3gp,3g2,mj2,aac,ac3,eac3,dts,mp3,flac,wav",
            "-i",
        ])
        .arg(path);
    }

    async fn capture(
        &self,
        path: &Path,
        kind: Kind,
        seek: &str,
        artwork: Option<usize>,
    ) -> Result<(Bytes, Bytes), Code> {
        let mut cmd = self.command()?;
        if matches!(kind, Kind::Caption(_)) {
            cmd.args(["-loglevel", "error"]).stderr(Stdio::null());
        }
        if matches!(kind, Kind::Preview | Kind::HdrFrame) {
            if artwork.is_none() {
                cmd.args(["-ss", seek]);
            }
            cmd.args(["-threads", "2"]);
        }
        if matches!(kind, Kind::Caption(_))
            && let Some(format) = crate::sidecar::subtitle_format(path)
        {
            cmd.args([
                "-protocol_whitelist",
                "file",
                "-format_whitelist",
                format,
                "-f",
                format,
                "-i",
            ])
            .arg(path);
        } else {
            Self::input(&mut cmd, path);
        }
        match kind {
            Kind::Preview | Kind::HdrFrame => {
                let filter = if artwork.is_some() {
                    "scale=480:720:force_original_aspect_ratio=decrease:force_divisible_by=2"
                        .to_owned()
                } else if kind == Kind::HdrFrame {
                    tone_map("400:226:force_original_aspect_ratio=decrease:force_divisible_by=2")
                } else {
                    "scale=400:226:force_original_aspect_ratio=decrease:force_divisible_by=2"
                        .to_owned()
                };
                cmd.args([
                    "-map",
                    &artwork.map_or_else(|| "0:V:0".to_owned(), |id| format!("0:{id}")),
                    "-frames:v",
                    "1",
                    "-vf",
                    &filter,
                    "-q:v",
                    "4",
                    "-c:v",
                    "mjpeg",
                    "-f",
                    "image2pipe",
                    "pipe:1",
                ]);
            }
            Kind::Caption(i) => {
                cmd.args([
                    "-map",
                    &format!("0:s:{i}"),
                    "-c:s",
                    "webvtt",
                    "-f",
                    "webvtt",
                    "pipe:1",
                ]);
            }
            Kind::Info => {
                cmd.stdout(Stdio::null());
            }
        }
        let mut child = cmd.spawn().map_err(|_| Code::SERVICE_UNAVAILABLE)?;
        async fn read(pipe: impl tokio::io::AsyncRead + Unpin) -> Result<Bytes, Code> {
            const MAX: u64 = 4 * 1024 * 1024;
            let mut data = Vec::new();
            let size = pipe
                .take(MAX + 1)
                .read_to_end(&mut data)
                .await
                .map_err(|_| Code::BAD_GATEWAY)?;
            if size as u64 > MAX {
                return Err(Code::PAYLOAD_TOO_LARGE);
            }
            Ok(data.into())
        }
        let (data, log) = match kind {
            Kind::Preview | Kind::HdrFrame => {
                // Drain both pipes concurrently. The thumbnail job already reads the
                // container metadata, so the catalog needs no extra FFmpeg process.
                let (jpeg, log) = tokio::try_join!(
                    read(child.stdout.take().unwrap()),
                    read(child.stderr.take().unwrap())
                )?;
                (jpeg, log)
            }
            Kind::Info => (read(child.stderr.take().unwrap()).await?, Bytes::new()),
            Kind::Caption(_) => (read(child.stdout.take().unwrap()).await?, Bytes::new()),
        };
        let status = child.wait().await.map_err(|_| Code::BAD_GATEWAY)?;
        // A probe intentionally has no output file. Even a successful probe
        // exits nonzero, but only a recognized input lists its streams.
        let valid = if kind == Kind::Info {
            tracks::has_input_stream(&String::from_utf8_lossy(&data))
        } else {
            status.success()
        };
        if !valid {
            return Err(Code::UNPROCESSABLE_ENTITY);
        }
        Ok((data, log))
    }

    async fn cached(&self, path: &Path, kind: Kind) -> Result<Bytes, Code> {
        let changed = path
            .metadata()
            .and_then(|m| m.modified())
            .map_err(|_| Code::NOT_FOUND)?;
        let lookup = || {
            self.cache
                .lock()
                .unwrap()
                .items
                .iter()
                .rev()
                .find(|i| i.kind == kind && i.changed == changed && i.path == path)
                .map(|i| i.bytes.clone())
        };
        if let Some(b) = lookup() {
            return Ok(b);
        }
        let sem = if kind == Kind::Preview {
            &self.previews
        } else {
            &self.probes
        };
        let _slot = sem.acquire().await.map_err(|_| Code::SERVICE_UNAVAILABLE)?;
        if let Some(b) = lookup() {
            return Ok(b);
        }
        let seconds = if matches!(kind, Kind::Caption(_)) {
            90
        } else {
            12
        };
        let (mut data, log) = timeout(Duration::from_secs(seconds), async {
            let result = self.capture(path, kind, "3", None).await;
            match result {
                Ok((jpeg, _)) if kind == Kind::Preview && jpeg.is_empty() => {
                    self.capture(path, kind, "0", None).await
                }
                Err(Code::UNPROCESSABLE_ENTITY) if kind == Kind::Preview => {
                    self.capture(path, kind, "0", None).await
                }
                other => other,
            }
        })
        .await
        .map_err(|_| Code::GATEWAY_TIMEOUT)??;
        let mut summary = Summary::default();
        if kind == Kind::Preview {
            let log = String::from_utf8_lossy(&log);
            summary = tracks::summary(&log);
            // Keep the frame on failure, even if the embedded artwork times out.
            if let Some(id) = tracks::cover(&log)
                && let Ok(Ok((cover, _))) = timeout(
                    Duration::from_secs(4),
                    self.capture(path, kind, "0", Some(id)),
                )
                .await
                && !cover.is_empty()
            {
                data = cover;
                summary.poster = true;
            } else if summary.hdr.is_some()
                && let Ok(Ok((frame, _))) = timeout(
                    Duration::from_secs(8),
                    self.capture(
                        path,
                        Kind::HdrFrame,
                        if summary.duration > 3. { "3" } else { "0" },
                        None,
                    ),
                )
                .await
                && !frame.is_empty()
            {
                data = frame;
            }
        }
        if data.is_empty() {
            return Err(Code::NOT_FOUND);
        }
        self.cache.lock().unwrap().add(Item {
            path: path.to_owned(),
            kind,
            changed,
            bytes: data.clone(),
            summary,
        });
        Ok(data)
    }
    pub async fn info(&self, path: &Path) -> Result<Info, Code> {
        let log = self.cached(path, Kind::Info).await?;
        let mut info = tracks::inspect(&String::from_utf8_lossy(&log));
        let video = path.to_owned();
        let files = tokio::task::spawn_blocking(move || crate::sidecar::find(&video))
            .await
            .unwrap_or_default();
        for (extra, label) in files.subtitles {
            info.add_subtitle(extra, &label);
        }
        for (extra, label) in files.audio {
            if let Ok(bytes) = self.cached(&extra, Kind::Info).await {
                info.add_audio(
                    &extra,
                    &label,
                    tracks::inspect(&String::from_utf8_lossy(&bytes)),
                );
            }
        }
        Ok(info)
    }
    pub async fn thumb(&self, path: &Path) -> Result<Bytes, Code> {
        self.cached(path, Kind::Preview).await
    }
    pub async fn summary(&self, path: &Path) -> Result<Summary, Code> {
        let changed = path
            .metadata()
            .and_then(|m| m.modified())
            .map_err(|_| Code::NOT_FOUND)?;
        if let Some(item) = self
            .cache
            .lock()
            .unwrap()
            .items
            .iter()
            .rev()
            .find(|i| i.kind == Kind::Preview && i.changed == changed && i.path == path)
        {
            return Ok(item.summary.clone());
        }
        // A saved or upcoming movie may be outside the visible directory.
        let log = self.cached(path, Kind::Info).await?;
        Ok(tracks::summary(&String::from_utf8_lossy(&log)))
    }
    pub async fn captions(&self, path: &Path, id: usize) -> Result<Bytes, Code> {
        let info = self.info(path).await?;
        let track = info
            .subs
            .get(id)
            .filter(|s| !s.bitmap)
            .ok_or(Code::BAD_REQUEST)?;
        if let Some((source, index)) = &track.source {
            return self.cached(source, Kind::Caption(*index)).await;
        }
        self.cached(path, Kind::Caption(id)).await
    }

    pub async fn stream(&self, path: &Path, plan: Plan) -> Result<Response, Code> {
        let log = self.cached(path, Kind::Info).await?;
        let log = String::from_utf8_lossy(&log);
        let hdr = tracks::hdr(&log).is_some();
        if plan.copy_hdr
            && (!hdr || plan.overlay.is_some() || tracks::inspect(&log).video != "hevc")
        {
            return Err(Code::BAD_REQUEST);
        }
        let permit = timeout(
            Duration::from_millis(1500),
            self.streams.clone().acquire_owned(),
        )
        .await
        .map_err(|_| Code::TOO_MANY_REQUESTS)?
        .map_err(|_| Code::SERVICE_UNAVAILABLE)?;
        let modes = if plan.copy_hdr {
            vec!["copy"]
        } else {
            encoders(hdr || plan.overlay.is_some())
        };
        for mode in modes {
            let mut cmd = self.command()?;
            plan.configure(&mut cmd, path, mode, hdr);
            let mut child = cmd.spawn().map_err(|_| Code::SERVICE_UNAVAILABLE)?;
            let mut out = child.stdout.take().unwrap();
            let mut log = BufReader::new(child.stderr.take().unwrap()).lines();
            let meter = plan.watch.as_ref().map(|w| w.meter.clone());
            let drain = tokio::spawn(async move {
                while let Ok(Some(line)) = log.next_line().await {
                    if let Some(m) = &meter {
                        m.lock().unwrap().update(&line)
                    }
                }
            });
            let mut buf = vec![0; 65536];
            let read = timeout(Duration::from_secs(25), out.read(&mut buf)).await;
            let Ok(Ok(n)) = read else { continue };
            if n == 0 {
                let _ = child.wait().await;
                let _ = drain.await;
                continue;
            }
            // First MP4 bytes commit us to this encoder. Disconnects drop the child
            // and its slot, even while the viewer is paused and the pipe is idle.
            if let Some(w) = &plan.watch {
                w.meter.lock().unwrap().encoder = mode.to_string()
            }
            let (tx, rx) = mpsc::channel::<io::Result<Bytes>>(3);
            let body = Watch::body(ReceiverStream::new(rx), plan.watch.clone(), true);
            tokio::spawn(async move {
                let _permit = permit;
                let send = async {
                    let mut count = n;
                    loop {
                        if tx
                            .send(Ok(Bytes::copy_from_slice(&buf[..count])))
                            .await
                            .is_err()
                        {
                            break;
                        }
                        if let Some(w) = &plan.watch {
                            w.pace().await
                        }
                        match out.read(&mut buf).await {
                            Ok(0) => {
                                if !child.wait().await.is_ok_and(|s| s.success()) {
                                    let _ = tx.send(Err(io::Error::other("FFmpeg stopped"))).await;
                                }
                                break;
                            }
                            Ok(n) => count = n,
                            Err(e) => {
                                let _ = tx.send(Err(e)).await;
                                break;
                            }
                        }
                    }
                };
                tokio::select! { _=tx.closed()=>{}, _=send=>{} }
                drain.abort();
            });
            return Ok(Response::builder()
                .header(CONTENT_TYPE, "video/mp4")
                .header("X-Encoder", mode)
                .header("X-Max-Height", if plan.copy_hdr { 0 } else { plan.height })
                .header(
                    "X-Video-Mode",
                    if plan.copy_hdr {
                        "hdr-copy"
                    } else if hdr {
                        "hdr-to-sdr"
                    } else {
                        "sdr"
                    },
                )
                .body(body)
                .unwrap());
        }
        Err(Code::UNPROCESSABLE_ENTITY)
    }
}

fn encoders(software_filter: bool) -> Vec<&'static str> {
    if cfg!(target_os = "macos") {
        vec!["videotoolbox", "cpu"]
    } else if software_filter {
        vec!["nvenc", "cpu"]
    } else {
        vec!["cuda", "nvenc", "cpu"]
    }
}
pub struct Plan {
    pub copy_hdr: bool,
    pub start: f64,
    pub height: u32,
    pub audio: Option<usize>,
    pub external: Option<(PathBuf, usize)>,
    pub overlay: Option<usize>,
    pub watch: Option<Watch>,
}
impl Plan {
    fn configure(&self, cmd: &mut Command, path: &Path, mode: &str, hdr: bool) {
        let (width, rate, peak) = match self.height {
            720 => (1280, 3, 5),
            2160 => (3840, 18, 30),
            _ => (1920, 6, 10),
        };
        let dims = format!(
            "w='min(iw,{width})':h='min(ih,{})':force_original_aspect_ratio=decrease:force_divisible_by=2",
            self.height
        );
        cmd.args([
            "-loglevel",
            "error",
            "-progress",
            "pipe:2",
            "-stats_period",
            "0.25",
            "-ss",
            &format!("{:.3}", self.start),
        ]);
        let filter = if hdr {
            tone_map(&dims)
        } else if mode == "cuda" {
            cmd.args(["-hwaccel", "cuda", "-hwaccel_output_format", "cuda"]);
            format!("scale_cuda={dims}:format=yuv420p")
        } else {
            format!("scale={dims},format=yuv420p")
        };
        Media::input(cmd, path);
        let audio_map = if let Some((source, index)) = &self.external {
            cmd.args(["-ss", &format!("{:.3}", self.start)]);
            Media::input(cmd, source);
            cmd.args(["-af", "apad", "-shortest"]);
            format!("1:a:{index}")
        } else {
            self.audio
                .map_or("0:a:0?".to_string(), |i| format!("0:a:{i}"))
        };
        if self.copy_hdr {
            cmd.args(["-map", "0:V:0", "-c:v", "copy", "-tag:v", "hvc1"]);
        } else if let Some(s) = self.overlay {
            let chain = if hdr {
                format!(
                    "[0:V:0]{filter}[base];[0:s:{s}][base]scale2ref[sub][video];[video][sub]overlay=eof_action=pass[out]"
                )
            } else {
                format!("[0:V:0][0:s:{s}]overlay=eof_action=pass,{filter}[out]")
            };
            cmd.args(["-filter_complex", &chain, "-map", "[out]"]);
        } else {
            cmd.args(["-map", "0:V:0", "-vf", &filter]);
        }
        cmd.args([
            "-map",
            &audio_map,
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
        ]);
        if !self.copy_hdr {
            if hdr {
                cmd.args([
                    "-color_primaries",
                    "bt709",
                    "-color_trc",
                    "bt709",
                    "-colorspace",
                    "bt709",
                    "-color_range",
                    "tv",
                ]);
            }
            match mode {
                "cpu" => cmd.args([
                    "-c:v", "libx264", "-preset", "veryfast", "-crf", "21", "-threads", "4",
                ]),
                "videotoolbox" => {
                    cmd.args(["-c:v", "h264_videotoolbox", "-b:v", &format!("{rate}M")])
                }
                _ => cmd.args([
                    "-c:v",
                    "h264_nvenc",
                    "-preset",
                    "p4",
                    "-cq",
                    "21",
                    "-b:v",
                    &format!("{rate}M"),
                ]),
            };
            cmd.args([
                "-maxrate",
                &format!("{peak}M"),
                "-bufsize",
                &format!("{}M", peak * 2),
                "-g",
                "48",
            ]);
        }
        cmd.args([
            "-c:a",
            "aac",
            "-ac",
            "2",
            "-b:a",
            "160k",
            "-movflags",
            "+frag_keyframe+empty_moov+default_base_moof",
            "-frag_duration",
            "1000000",
            "-f",
            "mp4",
            "pipe:1",
        ]);
    }
}
