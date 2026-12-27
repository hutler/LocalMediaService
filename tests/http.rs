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
    fs::write(dir.join("private.txt"), b"no").unwrap();
    fs::write(dir.join("clip.ru.srt"), b"subtitle").unwrap();
    fs::create_dir(dir.join("Видео")).unwrap();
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
}
