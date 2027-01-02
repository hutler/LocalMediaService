#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
mod autostart;
mod catalog;
mod discovery;
mod extensions;
mod lan;
mod library;
mod media;
mod monitor;
#[cfg(windows)]
mod power;
mod server;
mod shared_lists;
mod sidecar;
mod tracks;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use crate::{
    lan::Lan,
    library::Library,
    monitor::{BUFFERS, HEIGHTS, Profile},
    server::{Params, Server, Shared},
};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

fn settings() -> PathBuf {
    if let Some(dir) = env::var_os("LOCAL_MEDIA_SETTINGS") {
        return dir.into();
    }
    #[cfg(windows)]
    let home = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default());
    #[cfg(target_os = "linux")]
    let home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"));
    #[cfg(target_os = "macos")]
    let home =
        PathBuf::from(env::var_os("HOME").unwrap_or_default()).join("Library/Application Support");
    home.join("LocalMediaService")
}

fn read_path(name: &str) -> Option<PathBuf> {
    let s = fs::read_to_string(settings().join(name)).ok()?;
    Some(PathBuf::from(
        s.trim_start_matches('\u{feff}')
            .trim_end_matches(['\r', '\n']),
    ))
}
fn ffmpeg() -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let beside = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join(exe)));
    let paths = env::var_os("PATH").unwrap_or_default();
    let candidates = beside
        .into_iter()
        .chain(read_path("ffmpeg.path"))
        .chain(env::split_paths(&paths).map(|p| p.join(exe)));
    #[cfg(target_os = "macos")]
    let candidates = candidates.chain([
        PathBuf::from("/opt/homebrew/bin/ffmpeg"),
        PathBuf::from("/usr/local/bin/ffmpeg"),
    ]);
    let mut search = candidates;
    search.find(|p| p.is_absolute() && p.is_file())
}

fn error(message: &str) {
    rfd::MessageDialog::new()
        .set_title("Local Media")
        .set_level(rfd::MessageLevel::Error)
        .set_description(message)
        .show();
}
struct Desktop {
    library: Library,
    profile: Profile,
    server: Option<Server>,
}
impl Desktop {
    fn new() -> Self {
        Self {
            #[cfg(windows)]
            library: Library::load(&settings(), read_path("folder.txt")).unwrap_or_else(|e| {
                error(&format!("Не удалось прочитать список папок.\n{e}"));
                Library::default()
            }),
            #[cfg(unix)]
            library: read_path("folder.txt")
                .filter(|p| p.is_dir())
                .map(Library::single)
                .unwrap_or_default(),
            profile: Profile::load(&settings()),
            server: None,
        }
    }
    fn save_path(&self, name: &str, path: &Path) {
        if let Err(e) = fs::write(settings().join(name), path.to_string_lossy().as_bytes()) {
            error(&e.to_string())
        }
    }
    #[cfg(unix)]
    fn choose(&mut self) -> bool {
        if self.server.is_some() {
            return false;
        }
        let mut picker = rfd::FileDialog::new()
            .set_title("Видео и вложенные папки будут доступны в локальной сети без пароля");
        if let Some(folder) = self.library.first() {
            picker = picker.set_directory(folder)
        }
        if let Some(path) = picker.pick_folder() {
            self.save_path("folder.txt", &path);
            self.library = Library::single(path);
            return true;
        }
        false
    }
    fn choose_tool(&mut self) {
        if self.server.is_none()
            && let Some(path) = rfd::FileDialog::new()
                .set_title("Выберите FFmpeg")
                .pick_file()
        {
            self.save_path("ffmpeg.path", &path);
        }
    }
    fn toggle(&mut self) {
        if self.server.take().is_some() {
            return;
        }
        if self.library.first().is_none() && !self.choose() {
            return;
        }
        let root = self.library.clone();
        let local = env::var("LOCAL_MEDIA_LOOPBACK_PORT")
            .ok()
            .and_then(|n| n.parse::<u16>().ok());
        let lan = if local.is_some() {
            Lan::LOCAL
        } else {
            Lan::detect()
        };
        match Server::start(root, ffmpeg(), lan, local.unwrap_or(8080), self.profile) {
            Ok(server) => self.server = Some(server),
            Err(e) => error(&format!("Не удалось запустить сервер.\n{e}")),
        }
    }
    fn set_profile(&mut self, profile: Profile) {
        self.profile = profile;
        if let Some(s) = &self.server {
            *s.monitor.profile.lock().unwrap() = profile
        }
        if let Err(e) = profile.save(&settings()) {
            error(&e.to_string())
        }
    }
    fn stats(&self) -> (usize, Vec<String>) {
        let viewers = self
            .server
            .as_ref()
            .map(|s| s.monitor.snapshot())
            .unwrap_or_default();
        let mut rows = Vec::new();
        #[cfg(windows)]
        if self
            .server
            .as_ref()
            .is_some_and(|server| server.monitor.preventing_sleep())
        {
            rows.push("Автосон приостановлен · медиатека активна".into());
        }
        let clock = |s: f64| {
            let s = s as u64;
            format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
        };
        for client in &viewers {
            let s = &client.state;
            let mode = if !s.pc {
                "Оригинал"
            } else {
                match client.enc.encoder.as_str() {
                    "cuda" => "CUDA + NVENC",
                    "copy" => "Без перекодирования видео",
                    "nvenc" => "NVENC",
                    "cpu" => "CPU",
                    "videotoolbox" => "VideoToolbox",
                    _ => "Через ПК",
                }
            };
            let player = if s.exo { "    ·    ExoPlayer" } else { "" };
            rows.push(format!("{}{player}    ·    {}", client.ip, s.name));
            rows.push(format!(
                "{}   ·   {}   ·   {} / {}",
                if s.paused {
                    "Пауза"
                } else {
                    "Просмотр"
                },
                s.range_label(),
                clock(s.position),
                clock(s.duration)
            ));
            rows.push(format!("{}  →  {}   ·   {mode}", s.input, s.output));
            rows.push(format!(
                "Буфер  {:.1} с   ·   {}",
                s.buffered,
                if s.pc {
                    format!("Цель  {} с", client.target)
                } else if s.exo {
                    "Управляет ExoPlayer".into()
                } else {
                    "Управляет браузер".into()
                }
            ));
            if s.pc {
                rows.push(format!(
                    "Кодирование  {:.1}×    ·    {:.1} Мбит/с",
                    client.enc.speed, client.enc.mbps
                ))
            }
            rows.push(String::new());
        }
        if rows.is_empty() {
            rows.push("Нет активных просмотров".into())
        }
        (viewers.len(), rows)
    }
}

fn cli(args: &[String]) -> io::Result<()> {
    let invalid = || io::Error::other("LocalMediaService --serve | --local <folder> [port]");
    if !(2..=3).contains(&args.len()) {
        return Err(invalid());
    }
    let lan = match args[0].as_str() {
        "--local" => Lan::LOCAL,
        "--serve" => Lan::detect(),
        _ => return Err(invalid()),
    };
    let port = args
        .get(2)
        .map_or(Ok(8080), |p| p.parse::<u16>().map_err(|_| invalid()))?;
    if port == 0 {
        return Err(invalid());
    }
    let server = Server::start(
        Library::single(fs::canonicalize(&args[1])?),
        ffmpeg(),
        lan,
        port,
        Profile::load(&settings()),
    )?;
    println!("{}", server.url);
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(tokio::signal::ctrl_c())
}

fn main() {
    let args: Vec<_> = env::args()
        .skip(1)
        .filter(|s| !s.starts_with("-psn_"))
        .collect();
    let tray = cfg!(windows) && args == ["--start-tray"];
    let launch = tray || (cfg!(windows) && args == ["--start"]);
    if !args.is_empty() && !launch {
        if let Err(e) = cli(&args) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    if let Err(e) = fs::create_dir_all(settings()) {
        error(&e.to_string());
        return;
    }
    #[cfg(windows)]
    windows::run(launch, tray);
    #[cfg(unix)]
    unix::run();
}
