use crate::{
    catalog, extensions,
    lan::Lan,
    media::Media,
    monitor::{Monitor, Profile},
    tracks::Info,
};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{ConnectInfo, DefaultBodyLimit, Query, Request, State},
    http::{
        StatusCode as Code,
        header::{self, HeaderValue},
    },
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use std::{
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
};
use tokio::{net::TcpListener, runtime::Runtime};

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Params {
    pub p: String,
    pub t: f64,
    pub audio: Option<usize>,
    pub overlay: Option<usize>,
    pub s: Option<usize>,
    pub sid: String,
    pub height: Option<u32>,
    pub copy_hdr: bool,
}

pub struct App {
    pub root: crate::library::Library,
    pub media: Media,
    pub monitor: Arc<Monitor>,
    lan: Lan,
    html: Bytes,
}
pub type Shared = Arc<App>;

async fn check(
    State(app): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    let IpAddr::V4(ip) = addr.ip() else {
        return Code::FORBIDDEN.into_response();
    };
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default();
    if !app.lan.allows(ip)
        || !(host == "localhost" || host == "127.0.0.1" || host == app.lan.ip.to_string())
    {
        return Code::FORBIDDEN.into_response();
    }
    #[cfg(windows)]
    let wake = req.method() == axum::http::Method::HEAD
        && req.uri().path() == "/"
        && req
            .headers()
            .get("x-localmedia-wake")
            .is_some_and(|v| v == "1");
    let mut res = next.run(req).await;
    #[cfg(windows)]
    if wake && let Some(mac) = app.lan.mac {
        let hex: String = mac.iter().map(|b| format!("{b:02x}")).collect();
        res.headers_mut()
            .insert("x-localmedia-mac", HeaderValue::from_str(&hex).unwrap());
    }
    for (name, value) in [
        ("cache-control", "no-store"),
        ("cross-origin-resource-policy", "same-origin"),
        ("x-frame-options", "DENY"),
        ("x-content-type-options", "nosniff"),
    ] {
        res.headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    res
}
async fn home(State(app): State<Shared>) -> Html<Bytes> {
    Html(app.html.clone())
}
async fn info(State(app): State<Shared>, Query(q): Query<Params>) -> Result<Json<Info>, Code> {
    let file = catalog::resolve(&app.root, &q.p, false)?;
    Ok(Json(app.media.info(&file).await?))
}
async fn title(State(app): State<Shared>, Query(q): Query<Params>) -> Result<Json<String>, Code> {
    let file = catalog::resolve(&app.root, &q.p, false)?;
    Ok(Json(app.media.summary(&file).await?.title))
}
async fn summary(
    State(app): State<Shared>,
    Query(q): Query<Params>,
) -> Result<Json<crate::tracks::Summary>, Code> {
    let file = catalog::resolve(&app.root, &q.p, false)?;
    Ok(Json(app.media.summary(&file).await?))
}
async fn mascot() -> ([(&'static str, &'static str); 1], &'static [u8]) {
    (
        [("content-type", "image/webp")],
        include_bytes!("../android/res/drawable-xxxhdpi/mascot.webp"),
    )
}
async fn thumb(State(app): State<Shared>, Query(q): Query<Params>) -> Result<Response, Code> {
    let path = catalog::resolve(&app.root, &q.p, false)?;
    Ok((
        [("content-type", "image/jpeg")],
        app.media.thumb(&path).await?,
    )
        .into_response())
}
async fn stream(
    State(app): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Query(q): Query<Params>,
) -> Result<Response, Code> {
    if !(0.0..=864000.).contains(&q.t)
        || q.height
            .is_some_and(|h| !crate::monitor::HEIGHTS.contains(&h))
    {
        return Err(Code::BAD_REQUEST);
    }
    let path = catalog::resolve(&app.root, &q.p, false)?;
    let mut plan = extensions::prepare(&app, &q, addr.ip());
    if plan.audio.is_some() || plan.overlay.is_some() {
        let meta = app.media.info(&path).await?;
        if let Some(id) = plan.audio {
            plan.external = meta.sound.get(id).ok_or(Code::BAD_REQUEST)?.source.clone();
        }
        if plan
            .overlay
            .is_some_and(|id| !meta.subs.get(id).is_some_and(|s| s.bitmap))
        {
            return Err(Code::BAD_REQUEST);
        }
    }
    app.media.stream(&path, plan).await
}

pub struct Server {
    pub url: String,
    pub monitor: Arc<Monitor>,
    _runtime: Runtime,
}
impl Server {
    pub fn start(
        root: crate::library::Library,
        ffmpeg: Option<PathBuf>,
        lan: Lan,
        port: u16,
        profile: Profile,
    ) -> io::Result<Self> {
        if !root.available() {
            return Err(io::Error::other("Папка недоступна"));
        }
        let monitor = Arc::new(Monitor::new(profile));
        let state = Arc::new(App {
            root,
            media: Media::new(ffmpeg),
            monitor: monitor.clone(),
            lan,
            html: extensions::html(),
        });
        let router = extensions::routes(Router::new())
            .route("/", get(home))
            .route("/mascot.webp", get(mascot))
            .route("/summary", get(summary))
            .route("/list", get(catalog::list))
            .route("/file", get(catalog::file))
            .route("/thumb", get(thumb))
            .route("/title", get(title))
            .route("/info", get(info))
            .route("/stream", get(stream))
            .layer(DefaultBodyLimit::max(4096))
            .layer(middleware::from_fn_with_state(state.clone(), check))
            .with_state(state);
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let mut ips = vec![Ipv4Addr::LOCALHOST];
        if lan.ip != Ipv4Addr::LOCALHOST {
            ips.push(lan.ip)
        }
        for ip in ips {
            let listener = rt.block_on(TcpListener::bind((ip, port)))?;
            let service = router
                .clone()
                .into_make_service_with_connect_info::<SocketAddr>();
            rt.spawn(async move {
                let _ = axum::serve(listener, service).await;
            });
        }
        crate::discovery::listen(&rt, lan, port);
        #[cfg(windows)]
        rt.spawn(monitor.clone().manage_sleep());
        Ok(Self {
            url: format!("http://{}:{port}", lan.ip),
            monitor,
            _runtime: rt,
        })
    }
}
