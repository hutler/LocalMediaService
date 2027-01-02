use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command},
    thread,
    time::Duration,
};
struct Fixture(Child, PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = fs::remove_dir_all(&self.1);
    }
}
#[test]
fn local_server() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let dir = std::env::temp_dir().join(format!("local-media-test-{}-{port}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("clip.mp4"), b"abcdefghij").unwrap();
    fs::write(dir.join("episode.TS"), b"abcdefghij").unwrap();
    fs::write(dir.join("episode.avi"), b"abcdefghij").unwrap();
    fs::write(dir.join("empty.mp4"), b"").unwrap();
    fs::write(dir.join("private.txt"), b"no").unwrap();
    fs::write(dir.join("clip.ru.srt"), b"subtitle").unwrap();
    fs::create_dir(dir.join("Видео")).unwrap();
    fs::create_dir(dir.join("Видео/Season")).unwrap();
    for file in ["10.mkv", "2.mkv", "1.srt", ".hidden.mp4", "Season/3.webm"] {
        fs::write(dir.join("Видео").join(file), b"demo").unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.parent().unwrap(), dir.join("outside")).unwrap();
    let proc = Command::new(env!("CARGO_BIN_EXE_LocalMediaService"))
        .arg("--local")
        .arg(&dir)
        .arg(port.to_string())
        .env("LOCAL_MEDIA_SETTINGS", &dir)
        .spawn()
        .unwrap();
    let _fixture = Fixture(proc, dir);
    let request = |method: &str, url: &str, headers: &str| {
        let mut sock = (0..100)
            .find_map(|_| {
                thread::sleep(Duration::from_millis(20));
                TcpStream::connect(("127.0.0.1", port)).ok()
            })
            .expect("server start");
        sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(
            sock,
            "{method} {url} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{headers}\r\n"
        )
        .unwrap();
        let mut s = Vec::new();
        sock.read_to_end(&mut s).unwrap();
        s
    };
    let raw = |url: &str, headers: &str| request("GET", url, headers);
    let get = |url: &str, headers: &str| String::from_utf8(raw(url, headers)).unwrap();
    let pulse = |body: &str| {
        let payload = format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len() + 2
        );
        String::from_utf8(request("POST", "/pulse", &payload)).unwrap()
    };
    for (fields, target) in [
        ("", 15),
        (r#","buffer":5"#, 5),
        (r#","buffer":60"#, 60),
        (r#","buffer":0,"stalls":2"#, 30),
        (r#","buffer":0,"stalls":3"#, 60),
    ] {
        let reply = pulse(&format!(r#"{{"id":"tv","pc":true,"paused":true{fields}}}"#));
        assert!(reply.starts_with("HTTP/1.1 200"));
        let json: serde_json::Value =
            serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(json["target"], target);
        assert_eq!(json["buffer"], 15);
    }
    let ranges = || {
        let response = get("/monitor", "");
        let viewers: Vec<serde_json::Value> =
            serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap();
        viewers
            .into_iter()
            .map(|v| {
                (
                    v["state"]["id"].as_str().unwrap().to_owned(),
                    v["state"]["range"].clone(),
                )
            })
            .collect::<std::collections::HashMap<_, _>>()
    };
    assert!(ranges()["tv"].is_null());
    assert!(pulse(r#"{"id":"tv","range":"PQ"}"#).starts_with("HTTP/1.1 200"));
    assert!(pulse(r#"{"id":"other","range":"HLG"}"#).starts_with("HTTP/1.1 200"));
    assert_eq!(ranges()["tv"], "PQ");
    assert!(
        pulse(r#"{"id":"tv","pc":true,"paused":true,"range":"HDR_TO_SDR"}"#)
            .starts_with("HTTP/1.1 200")
    );
    let states = ranges();
    assert_eq!(states["tv"], "HDR_TO_SDR");
    assert_eq!(states["other"], "HLG");
    assert!(pulse(r#"{"id":"other","end":true}"#).starts_with("HTTP/1.1 204"));
    assert!(pulse(r#"{"id":"tv","pc":true,"buffer":999}"#).starts_with("HTTP/1.1 400"));
    assert!(pulse(r#"{"id":"tv","end":true}"#).starts_with("HTTP/1.1 204"));
    let html = get("/", "");
    assert!(
        html.contains("Медиатека")
            && html.contains("trackMenu")
            && html.contains("mediaRemote")
            && html.contains("resumeAction")
            && html.contains("local-media.watch.")
            && html.contains("id=\"tvUpdate\"")
            && html.contains("id=\"catalog\"")
            && html.contains("folderIcon")
            && html.contains("id=\"sidebar\"")
            && html.contains("id=\"details\"")
            && html.contains("id=\"quality\"")
            && html.contains("id=\"initialAudio\"")
            && html.contains("id=\"initialSubs\"")
            && html.contains("local-media.subtitles.")
            && html.contains("function toggleBranch")
            && html.contains(".art.poster")
            && !html.contains("/* catalog scripts */")
            && html.contains("X-LocalMediaTV-Code")
            && html.contains(".watch.watched")
            && html.contains("href=\"/LocalMediaTV.apk\"")
            && !html.contains("/* extension scripts */")
    );
    assert!(raw("/mascot.webp", "").ends_with(include_bytes!(
        "../android/res/drawable-xxxhdpi/mascot.webp"
    )));
    let queue = |url: &str| {
        let response = get(url, "");
        assert!(response.starts_with("HTTP/1.1 200"));
        serde_json::from_str::<serde_json::Value>(response.split_once("\r\n\r\n").unwrap().1)
            .unwrap()
    };
    let folder = "/playlist?p=%D0%92%D0%B8%D0%B4%D0%B5%D0%BE";
    assert_eq!(queue("/playlists"), serde_json::json!([]));
    let recipe = serde_json::json!([{
        "name":"Test","folder":_fixture.1.join("Видео"),"order":"custom","repeat":"all",
        "recursive":true,"watched":true,"items":["Season/3.webm","missing.mp4","2.mkv"],"excluded":["10.mkv"]
    }]);
    let stored = _fixture.1.join("playlists.json");
    fs::write(&stored, serde_json::to_vec(&recipe).unwrap()).unwrap();
    let shared = queue("/playlists");
    assert_eq!(shared[0]["dir"], "Видео");
    assert!(shared[0].get("folder").is_none());
    assert!(shared[0].get("items").is_none());
    let ordered = queue(&format!("{folder}&recursive=true&shared=Test"));
    assert_eq!(ordered["folders"][0][1].as_array().unwrap().len(), 1);
    assert_eq!(
        ordered["preferred"],
        serde_json::json!(["Видео/Season/3.webm", "Видео/2.mkv"])
    );
    assert!(get("/playlist?p=&shared=Test", "").starts_with("HTTP/1.1 404"));
    assert!(
        String::from_utf8_lossy(&request("POST", "/playlists", "Content-Length: 0\r\n"))
            .starts_with("HTTP/1.1 405")
    );
    fs::remove_file(stored).unwrap();
    assert_eq!(queue("/playlists"), serde_json::json!([]));
    let flat = queue(folder);
    assert_eq!(flat["folders"].as_array().unwrap().len(), 1);
    assert_eq!(flat["folders"][0][1].as_array().unwrap().len(), 2);
    assert_eq!(flat["folders"][0][1][0]["name"], "2.mkv");
    let tree = queue(&format!("{folder}&recursive=true"));
    assert_eq!(tree["folders"][1][0], "Видео/Season");
    assert_eq!(tree["folders"][1][1][0]["name"], "3.webm");
    assert!(get("/playlist?p=..&recursive=true", "").starts_with("HTTP/1.1 404"));
    assert!(get("/playlist?p=outside&recursive=true", "").starts_with("HTTP/1.1 404"));
    let head = String::from_utf8(request("HEAD", "/LocalMediaTV.apk", "")).unwrap();
    assert!(head.starts_with("HTTP/1.1 200"));
    assert!(head.contains(concat!("x-localmediatv-code: ", env!("TV_CODE"), "\r\n")));
    assert!(head.contains(concat!(
        "x-localmediatv-version: ",
        env!("TV_VERSION"),
        "\r\n"
    )));
    assert!(head.contains("cache-control: no-store"));
    assert!(head.ends_with("\r\n\r\n"));
    let apk = raw("/LocalMediaTV.apk", "");
    let split = apk.windows(4).position(|s| s == b"\r\n\r\n").unwrap();
    let header = std::str::from_utf8(&apk[..split]).unwrap().to_lowercase();
    assert!(header.starts_with("http/1.1 200"));
    assert!(header.contains("content-type: application/vnd.android.package-archive"));
    assert!(header.contains("content-disposition: attachment"));
    assert_eq!(
        &apk[split + 4..],
        include_bytes!("../android/LocalMediaTV.apk")
    );
    let list = get("/list", "");
    let entry = get("/entry?p=clip.mp4", "");
    let item = entry.split_once("\r\n\r\n").unwrap().1;
    assert!(entry.starts_with("HTTP/1.1 200") && list.contains(item) && item.contains("\"stamp\""));
    assert!(
        list.contains("clip.mp4")
            && list.contains("Видео")
            && !list.contains("private.txt")
            && !list.contains("clip.ru.srt")
            && !list.contains("outside")
    );
    for path in [
        "/file?p=..%2Fclip.mp4",
        "/file?p=private.txt",
        "/file?p=clip.ru.srt",
        "/entry?p=clip.ru.srt",
        "/captions?p=clip.ru.srt&s=0",
        "/entry?p=private.txt",
        "/entry?p=..%2Fclip.mp4",
        "/entry?p=missing.mp4",
        "/entry?p=outside",
        "/title?p=private.txt",
        "/title?p=..%2Fclip.mp4",
        "/title?p=outside",
        "/summary?p=..%2Fclip.mp4",
        "/summary?p=private.txt",
        "/thumb?p=..%2Fclip.mp4",
        "/list?p=outside",
        "/list?p=..",
    ] {
        assert!(get(path, "").starts_with("HTTP/1.1 404"));
    }
    let partial = get("/file?p=clip.mp4", "Range: bytes=3-5\r\n");
    for height in ["1", "719", "4320", "-1", "720p"] {
        assert!(
            get(&format!("/stream?p=clip.mp4&height={height}"), "").starts_with("HTTP/1.1 400")
        );
    }
    assert!(partial.starts_with("HTTP/1.1 206") && partial.ends_with("def"));
    assert!(get("/file?p=clip.mp4", "Range: bytes=11-\r\n").starts_with("HTTP/1.1 416"));
    for (name, mime) in [
        ("episode.TS", "video/mp2t"),
        ("episode.avi", "video/x-msvideo"),
        ("clip.mp4", "video/mp4"),
    ] {
        let url = format!("/file?p={name}");
        for (method, headers, status) in [
            ("GET", "", 200),
            ("HEAD", "", 200),
            ("GET", "Range: bytes=3-5\r\n", 206),
        ] {
            let response = String::from_utf8(request(method, &url, headers)).unwrap();
            assert!(response.starts_with(&format!("HTTP/1.1 {status} ")));
            assert!(response.contains(&format!("content-type: {mime}\r\n")));
        }
    }

    #[cfg(windows)]
    {
        let blocked = || get("/monitor", "").contains("x-localmedia-sleep-blocked: 1\r\n");
        let wait_for = |expected| {
            assert!((0..30).any(|_| blocked() == expected));
        };
        assert!(
            !String::from_utf8(request("HEAD", "/", "X-LocalMedia-Wake: 1\r\n"))
                .unwrap()
                .contains("x-localmedia-mac:")
        );
        let activity = |header| String::from_utf8(request("POST", "/awake", header)).unwrap();
        assert!(activity("Content-Length: 0\r\n").starts_with("HTTP/1.1 400"));
        assert!(
            activity("X-LocalMedia-Activity: demo\r\nContent-Length: 0\r\n")
                .starts_with("HTTP/1.1 204")
        );
        wait_for(true);
        activity("X-LocalMedia-Activity: demo\r\nX-LocalMedia-End: 1\r\nContent-Length: 0\r\n");
        wait_for(false);
        pulse(r#"{"id":"player","position":1}"#);
        request("HEAD", "/file?p=clip.mp4&sid=player", "");
        get("/file?p=empty.mp4&sid=player", "");
        get("/file?p=clip.mp4&sid=other", "");
        pulse(r#"{"id":"player","position":2}"#);
        assert!(!blocked());
        get("/file?p=clip.mp4&sid=player", "Range: bytes=0-5\r\n");
        pulse(r#"{"id":"player","position":3}"#);
        wait_for(true);
        pulse(r#"{"id":"player","position":3,"paused":true}"#);
        wait_for(false);
        pulse(r#"{"id":"player","position":4}"#);
        wait_for(true);
        pulse(r#"{"id":"player","end":true}"#);
        wait_for(false);
        pulse(r#"{"id":"player","position":5}"#);
        assert!(!blocked());
    }
}
