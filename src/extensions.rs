// Static registry. A module can register routes, expose catalog options, prepare
// each transcode and include client hooks without a runtime plugin loader.
use crate::{Params, Shared, media::Plan, monitor};
use axum::{
    Router,
    body::Bytes,
    extract::{Query, State},
    http::StatusCode as Code,
    routing::{get, post},
};
use serde_json::{Value, json};
use std::net::IpAddr;

struct Module {
    name: &'static str,
    js: &'static str,
    css: &'static str,
    routes: fn(Router<Shared>) -> Router<Shared>,
    options: fn(&Shared) -> Value,
    prepare: fn(&Shared, &Params, IpAddr, &mut Plan),
}
const EMPTY: Module = Module {
    name: "",
    js: "",
    css: "",
    routes: |r| r,
    options: |_| Value::Null,
    prepare: |_, _, _, _| {},
};
const MODULES: &[Module] = &[
    Module {
        name: "Themes",
        js: include_str!("../Modules/Themes.js"),
        css: include_str!("../Modules/Themes.css"),
        ..EMPTY
    },
    Module {
        name: "Blades",
        js: include_str!("../Modules/Blades.js"),
        css: include_str!("../Modules/Blades.css"),
        ..EMPTY
    },
    Module {
        name: "AndroidTV",
        js: concat!(
            include_str!("../Modules/Resume.js"),
            "\n",
            include_str!("../Modules/TVUpdate.js")
        ),
        css: include_str!("../Modules/Resume.css"),
        routes: |r| {
            r.route("/LocalMediaTV.apk", get(tv_apk))
                .route("/entry", get(crate::catalog::entry))
        },
        ..EMPTY
    },
    Module {
        name: "Pointer",
        js: include_str!("../Modules/Pointer.js"),
        ..EMPTY
    },
    Module {
        name: "Playlist",
        js: concat!(
            include_str!("../Modules/Queue.js"),
            "\n",
            include_str!("../Modules/Crossfade.js"),
            "\n",
            include_str!("../Modules/Playlist.js")
        ),
        css: include_str!("../Modules/Playlist.css"),
        routes: |r| {
            r.route("/playlist", get(crate::catalog::playlist))
                .route("/playlists", get(crate::shared_lists::index))
        },
        ..EMPTY
    },
    Module {
        name: "Series",
        js: include_str!("../Modules/Series.js"),
        css: include_str!("../Modules/Series.css"),
        ..EMPTY
    },
    Module {
        name: "Tracks",
        js: include_str!("../Modules/Tracks.js"),
        css: include_str!("../Modules/Tracks.css"),
        routes: |r| r.route("/captions", get(captions)),
        prepare: |_, q, _, p| {
            p.audio = q.audio;
            p.overlay = q.overlay
        },
        ..EMPTY
    },
    Module {
        name: "Chapters",
        js: include_str!("../Modules/Chapters.js"),
        css: include_str!("../Modules/Chapters.css"),
        ..EMPTY
    },
    Module {
        name: "Activity",
        js: include_str!("../Modules/Activity.js"),
        routes: |r| r.route("/awake", post(monitor::activity)),
        ..EMPTY
    },
    Module {
        name: "MonitorModule",
        js: include_str!("../Modules/MonitorModule.js"),
        routes: |r| {
            r.route("/monitor", get(monitor::stats))
                .route("/pulse", post(monitor::pulse))
        },
        options: |app| json!(app.monitor.config()),
        prepare: |app, q, ip, p| {
            // An explicit zero requests Auto even if the desktop forces a preset.
            let h = q.height.unwrap_or_else(|| app.monitor.config().height);
            if h != 0 {
                p.height = h
            }
            p.watch = app.monitor.watch(ip, &q.sid, p.start)
        },
        ..EMPTY
    },
    // Runs after track selection and quality limits are known.
    Module {
        name: "Hdr",
        js: include_str!("../Modules/Hdr.js"),
        ..EMPTY
    },
];

async fn tv_apk() -> ([(&'static str, &'static str); 5], Bytes) {
    (
        [
            ("content-type", "application/vnd.android.package-archive"),
            ("cache-control", "no-store"),
            ("x-localmediatv-code", env!("TV_CODE")),
            ("x-localmediatv-version", env!("TV_VERSION")),
            (
                "content-disposition",
                "attachment; filename=LocalMediaTV.apk",
            ),
        ],
        Bytes::from_static(include_bytes!("../android/LocalMediaTV.apk")),
    )
}

pub fn routes(mut r: Router<Shared>) -> Router<Shared> {
    for m in MODULES {
        r = (m.routes)(r)
    }
    r
}
pub fn options(app: &Shared) -> Value {
    Value::Object(
        MODULES
            .iter()
            .map(|m| (m.name.into(), (m.options)(app)))
            .collect(),
    )
}
pub fn html() -> Bytes {
    let css = MODULES.iter().map(|m| m.css).collect::<Vec<_>>().join("\n");
    let js = MODULES.iter().map(|m| m.js).collect::<Vec<_>>().join("\n");
    include_str!("../index.html")
        .replace(
            "/* native player */",
            include_str!("../Modules/NativePlayer.js"),
        )
        .replace(
            "/* catalog scripts */",
            include_str!("../Modules/Catalog.js"),
        )
        .replace(
            "/* catalog styles */",
            include_str!("../Modules/Catalog.css"),
        )
        .replace("/* extension styles */", &css)
        .replace("/* extension scripts */", &js)
        .into()
}
pub fn prepare(app: &Shared, q: &Params, ip: IpAddr) -> Plan {
    let mut plan = Plan {
        start: q.t,
        height: 1080,
        audio: None,
        external: None,
        overlay: None,
        copy_hdr: q.copy_hdr,
        watch: None,
    };
    for m in MODULES {
        (m.prepare)(app, q, ip, &mut plan)
    }
    plan
}

async fn captions(
    State(app): State<Shared>,
    Query(q): Query<Params>,
) -> Result<([(&'static str, &'static str); 1], Bytes), Code> {
    let file = crate::catalog::resolve(&app.root, &q.p, false)?;
    Ok((
        [("content-type", "text/vtt; charset=utf-8")],
        app.media
            .captions(&file, q.s.ok_or(Code::BAD_REQUEST)?)
            .await?,
    ))
}
