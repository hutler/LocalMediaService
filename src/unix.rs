use crate::{BUFFERS, Desktop, HEIGHTS, Profile};
use std::sync::Arc;
use tao::{
    event::{Event, StartCause},
    event_loop::{ControlFlow, EventLoopBuilder},
};
use tray_icon::{
    Icon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem, Submenu},
};

fn icon() -> Icon {
    // app.ico contains a 32x32 uncompressed bottom-up BGRA bitmap.
    let pixels = include_bytes!("../app.ico")[62..62 + 4096]
        .chunks_exact(128)
        .rev()
        .flat_map(|row| row.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]))
        .collect();
    Icon::from_rgba(pixels, 32, 32).unwrap()
}

const QUALITY: [&str; 4] = ["Авто", "До 720p", "До 1080p", "До 4K"];
const BUFFER: [&str; 5] = ["5 с", "15 с", "30 с", "60 с", "Авто"];
fn choices(label: &str, id: &str, items: &[&str], selected: usize) -> Submenu {
    let sub = Submenu::new(format!("{label} · {}", items[selected]), true);
    for (n, item) in items.iter().enumerate() {
        sub.append(&MenuItem::with_id(format!("{id}{n}"), *item, true, None))
            .unwrap();
    }
    sub
}
fn menu(app: &Desktop) -> Menu {
    let running = app.server.is_some();
    let folder = app.folder.as_ref().map_or_else(
        || "Выбрать папку…".to_string(),
        |p| format!("Папка · {}", p.display()),
    );
    let file = MenuItem::with_id("folder", folder, !running, None);
    let start = MenuItem::with_id(
        "start",
        if running {
            "Остановить сервер"
        } else {
            "Запустить сервер"
        },
        true,
        None,
    );
    let address = MenuItem::with_id(
        "url",
        app.server.as_ref().map_or("Сервер остановлен", |s| &s.url),
        running,
        None,
    );
    let stats = MenuItem::with_id("stats", "Статистика…", running, None);
    let tool = MenuItem::with_id(
        "tool",
        if crate::ffmpeg().is_some() {
            "Изменить путь FFmpeg…"
        } else {
            "Выбрать FFmpeg…"
        },
        !running,
        None,
    );
    let quality = choices(
        "Качество",
        "q",
        &QUALITY,
        HEIGHTS
            .iter()
            .position(|h| *h == app.profile.height)
            .unwrap(),
    );
    let buffer = choices(
        "Буфер",
        "b",
        &BUFFER,
        BUFFERS
            .iter()
            .position(|v| *v == app.profile.buffer)
            .unwrap(),
    );
    let exit = MenuItem::with_id("quit", "Выйти", true, None);
    Menu::with_items(&[
        &address, &file, &start, &quality, &buffer, &stats, &tool, &exit,
    ])
    .unwrap()
}

pub fn run() {
    let event_loop = EventLoopBuilder::<MenuEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    let event_loop = {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        let mut el = event_loop;
        el.set_activation_policy(ActivationPolicy::Accessory);
        el
    };
    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = proxy.send_event(event);
    })));
    let mut app = Desktop::new();
    let mut tray = None;
    event_loop.run(move |event, _, control| {
        *control = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                match TrayIconBuilder::new()
                    .with_tooltip("Local Media")
                    .with_icon(icon())
                    .with_menu(Box::new(menu(&app)))
                    .build()
                {
                    Ok(t) => tray = Some(t),
                    Err(e) => {
                        crate::error(&format!("Не удалось открыть меню: {e}"));
                        *control = ControlFlow::Exit;
                    }
                }
            }
            Event::UserEvent(event) => {
                let id = event.id.0.as_str();
                match id {
                    "folder" => {
                        app.choose();
                    }
                    "start" => app.toggle(),
                    "tool" => app.choose_tool(),
                    "url" => {
                        if let Some(server) = &app.server {
                            let cmd = if cfg!(target_os = "macos") {
                                "open"
                            } else {
                                "xdg-open"
                            };
                            let url = server.url.clone();
                            std::thread::spawn(move || {
                                let _ = std::process::Command::new(cmd).arg(url).status();
                            });
                        }
                    }
                    "stats" => {
                        rfd::MessageDialog::new()
                            .set_title("Local Media · Статистика")
                            .set_description(app.stats().1.join("\n"))
                            .show();
                    }
                    "quit" => {
                        app.server.take();
                        tray.take();
                        *control = ControlFlow::Exit;
                        return;
                    }
                    _ => {
                        if let Some(i) = id
                            .strip_prefix('q')
                            .and_then(|s| s.parse::<usize>().ok())
                            .and_then(|i| HEIGHTS.get(i))
                        {
                            app.set_profile(Profile {
                                height: *i,
                                ..app.profile
                            });
                        }
                        if let Some(i) = id
                            .strip_prefix('b')
                            .and_then(|s| s.parse::<usize>().ok())
                            .and_then(|i| BUFFERS.get(i))
                        {
                            app.set_profile(Profile {
                                buffer: *i,
                                ..app.profile
                            });
                        }
                    }
                }
                if let Some(t) = &tray {
                    t.set_menu(Some(Box::new(menu(&app))))
                }
            }
            _ => {}
        }
    })
}
