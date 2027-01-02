// The modal dialog and all Win32 handles live on the main thread.
use crate::{BUFFERS, Desktop, HEIGHTS, Profile, autostart};
use std::{
    cell::RefCell,
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, ProcessStatus::*, Threading::*},
        UI::{
            Controls::{BST_CHECKED, CheckDlgButton, IsDlgButtonChecked, SetWindowTheme},
            Input::KeyboardAndMouse::EnableWindow,
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

mod playlists;

const TRAY: u32 = WM_APP + 10;
const BG: u32 = 0x211811;
const MINT: u32 = 0xc5ef69;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn text(hwnd: HWND, id: i32, value: &str) {
    unsafe {
        SetDlgItemTextW(hwnd, id, wide(value).as_ptr());
    }
}

impl Desktop {
    pub(super) fn choose(&mut self) -> bool {
        self.edit_folders(None, false)
    }

    fn edit_folders(&mut self, index: Option<usize>, remove: bool) -> bool {
        if self.server.is_some() {
            return false;
        }
        let mut next = self.library.clone();
        if let Some(i) = index.filter(|_| remove) {
            next.remove(i);
        } else {
            let mut picker = rfd::FileDialog::new()
                .set_title("Видео и вложенные папки будут доступны в локальной сети без пароля");
            if let Some(path) = index
                .and_then(|i| self.library.folders().nth(i))
                .filter(|p| p.is_dir())
            {
                picker = picker.set_directory(path);
            }
            let selection = if index.is_some() {
                picker.pick_folder().map(|p| vec![p])
            } else {
                picker.pick_folders()
            };
            let Some(paths) = selection else { return false };
            for path in paths {
                if let Err(e) = next.add(path, index) {
                    crate::error(&e.to_string());
                    return false;
                }
            }
        }
        if let Err(e) = next.save(&crate::settings()) {
            crate::error(&format!("Не удалось сохранить список папок.\n{e}"));
            return false;
        }
        self.library = next;
        true
    }
}

struct Window {
    app: Desktop,
    expanded: bool,
    icon: HICON,
    font: HFONT,
    recreated: u32,
    in_tray: bool,
    waiting_for_lan: u8,
    last_cpu: (u64, u64),
    nvml: Option<Nvidia>,
}
thread_local! {static WINDOW:RefCell<Option<Window>>=const{RefCell::new(None)};}

impl Window {
    fn tray(&mut self, h: HWND, add: bool) -> bool {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: h,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: self.icon,
            ..Default::default()
        };
        let title = self.app.server.as_ref().map_or_else(
            || {
                if self.waiting_for_lan > 0 {
                    "Local Media · Ожидание сети".to_string()
                } else {
                    "Local Media · Остановлен".to_string()
                }
            },
            |s| format!("Local Media · {}", s.url),
        );
        for (c, v) in data.szTip.iter_mut().zip(title.encode_utf16()) {
            *c = v
        }
        let ok = unsafe { Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &data) } != 0;
        self.in_tray = add && ok;
        ok
    }
    fn restore(&mut self, h: HWND) {
        self.waiting_for_lan = 0;
        self.tray(h, false);
        unsafe {
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
        }
        self.refresh(h);
    }
    fn popup(&mut self, h: HWND) {
        unsafe {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING, 1, w!("Открыть Local Media"));
            AppendMenuW(menu, MF_STRING, 2, w!("Выйти"));
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            SetForegroundWindow(h);
            let id = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                h,
                null(),
            );
            DestroyMenu(menu);
            if id == 1 {
                self.restore(h)
            }
            if id == 2 {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
        }
    }
    fn layout(&self, h: HWND) {
        unsafe {
            let mut bounds = RECT::default();
            let mut client = RECT::default();
            GetWindowRect(h, &mut bounds);
            GetClientRect(h, &mut client);
            let mut target = RECT {
                bottom: if self.expanded { 378 } else { 282 },
                ..Default::default()
            };
            MapDialogRect(h, &mut target);
            SetWindowPos(
                h,
                null_mut(),
                0,
                0,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top - client.bottom + target.bottom,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            for id in [111, 112] {
                ShowWindow(
                    GetDlgItem(h, id),
                    if self.expanded { SW_SHOW } else { SW_HIDE },
                );
            }
        }
    }
    fn folders(&self, h: HWND, selected: usize) {
        unsafe {
            let list = GetDlgItem(h, 103);
            SendMessageW(list, LB_RESETCONTENT, 0, 0);
            let dc = GetDC(list);
            let old = SelectObject(dc, SendMessageW(list, WM_GETFONT, 0, 0) as HGDIOBJ);
            let mut extent = 0;
            for (i, path) in self.app.library.folders().enumerate() {
                let label = if i == 0 {
                    "Основная"
                } else {
                    "Доп."
                };
                let row = wide(&format!("{label}  ·  {}", path.display()));
                let mut size = SIZE::default();
                GetTextExtentPoint32W(dc, row.as_ptr(), row.len() as i32 - 1, &mut size);
                extent = extent.max(size.cx + 10);
                SendMessageW(list, LB_ADDSTRING, 0, row.as_ptr() as isize);
            }
            SelectObject(dc, old);
            ReleaseDC(list, dc);
            let count = self.app.library.folders().count();
            if count > 0 {
                SendMessageW(list, LB_SETCURSEL, selected.min(count - 1), 0);
            }
            SendMessageW(list, LB_SETHORIZONTALEXTENT, extent as usize, 0);
        }
    }
    fn refresh(&mut self, h: HWND) {
        let run = self.app.server.is_some();
        text(
            h,
            102,
            match &self.app.server {
                None => "●  Остановлен",
                Some(s) if s.url.starts_with("http://127.") => "●  Только на этом ПК",
                _ => "●  В локальной сети",
            },
        );
        let empty = self.app.library.first().is_none();
        text(
            h,
            116,
            if run {
                "Для правки остановите сервер"
            } else if empty {
                "Добавьте папку"
            } else {
                ""
            },
        );
        text(
            h,
            105,
            self.app.server.as_ref().map_or("—", |s| s.url.as_str()),
        );
        let tool = crate::ffmpeg().is_some();
        text(
            h,
            106,
            if !tool {
                "Только оригиналы · Выбрать FFmpeg…"
            } else if run {
                "FFmpeg подключён  ·  Ускорение автоматически"
            } else {
                "FFmpeg подключён  ·  Изменить путь…"
            },
        );
        text(
            h,
            107,
            if run {
                "Остановить сервер"
            } else if empty {
                "Выбрать папку и запустить"
            } else {
                "Запустить сервер"
            },
        );
        unsafe {
            EnableWindow(GetDlgItem(h, 104), (!run) as i32);
            for id in [114, 115] {
                EnableWindow(GetDlgItem(h, id), (!run && !empty) as i32);
            }
            for id in [108, 109] {
                EnableWindow(GetDlgItem(h, id), tool as i32);
            }
        }
        self.stats(h);
    }
    fn stats(&mut self, h: HWND) {
        let (count, rows) = self.app.stats();
        text(
            h,
            110,
            &format!(
                "{}  Статистика   ·   Сеансов просмотра  {count}",
                if self.expanded { "▾" } else { "▸" }
            ),
        );
        if !self.expanded {
            return;
        }
        unsafe {
            let list = GetDlgItem(h, 111);
            let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0);
            SendMessageW(list, WM_SETREDRAW, 0, 0);
            SendMessageW(list, LB_RESETCONTENT, 0, 0);
            for row in rows {
                SendMessageW(list, LB_ADDSTRING, 0, wide(&row).as_ptr() as isize);
            }
            SendMessageW(list, LB_SETHORIZONTALEXTENT, 1400, 0);
            SendMessageW(list, LB_SETTOPINDEX, top.max(0) as usize, 0);
            SendMessageW(list, WM_SETREDRAW, 1, 0);
            InvalidateRect(list, null(), 1);
        }
        let mut idle = FILETIME::default();
        let mut kernel = idle;
        let mut user = idle;
        let mut mem = PROCESS_MEMORY_COUNTERS::default();
        unsafe {
            GetSystemTimes(&mut idle, &mut kernel, &mut user);
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut mem,
                size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            );
        }
        let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) + t.dwLowDateTime as u64;
        let total = ticks(kernel) + ticks(user);
        let delta = total.saturating_sub(self.last_cpu.0);
        let cpu = if self.last_cpu.0 == 0 || delta == 0 {
            "—".to_string()
        } else {
            format!(
                "{}%",
                100u64.saturating_sub(100 * ticks(idle).saturating_sub(self.last_cpu.1) / delta)
            )
        };
        self.last_cpu = (total, ticks(idle));
        let gpu = self
            .nvml
            .as_ref()
            .and_then(Nvidia::sample)
            .map_or_else(|| "—".into(), |n| format!("{n}%"));
        text(
            h,
            112,
            &format!(
                "CPU  {cpu}     GPU  {gpu}     Приложение  {} МБ",
                mem.WorkingSetSize / 1048576
            ),
        );
    }
    fn command(&mut self, h: HWND, id: i32, event: u32) {
        match id {
            2 => {
                unsafe {
                    PostMessageW(h, WM_SYSCOMMAND, SC_MINIMIZE as _, 0);
                }
                return;
            }
            104 | 114 | 115 if event == BN_CLICKED => {
                let selection = unsafe { SendDlgItemMessageW(h, 103, LB_GETCURSEL, 0, 0) };
                let index = if id == 104 {
                    None
                } else if selection >= 0 {
                    Some(selection as usize)
                } else {
                    return;
                };
                if self.app.edit_folders(index, id == 115) {
                    self.folders(h, index.unwrap_or(usize::MAX));
                }
            }
            105 => {
                if let Some(s) = &self.app.server {
                    unsafe {
                        ShellExecuteW(
                            h,
                            w!("open"),
                            wide(&s.url).as_ptr(),
                            null(),
                            null(),
                            SW_SHOWNORMAL,
                        );
                    }
                }
            }
            106 => self.app.choose_tool(),
            107 => {
                let empty = self.app.library.first().is_none();
                self.app.toggle();
                if empty {
                    self.folders(h, 0);
                }
            }
            113 if event == BN_CLICKED => {
                let checked = unsafe { IsDlgButtonChecked(h, 113) } == BST_CHECKED;
                if let Err(e) = autostart::set(checked) {
                    unsafe {
                        CheckDlgButton(h, 113, (!checked) as u32);
                    }
                    crate::error(&format!("Не удалось изменить автозапуск.\n{e}"));
                }
            }
            108 | 109 if event == CBN_SELCHANGE => {
                let idx = |id| unsafe { SendDlgItemMessageW(h, id, CB_GETCURSEL, 0, 0) as usize };
                if let (Some(&height), Some(&buffer)) =
                    (HEIGHTS.get(idx(108)), BUFFERS.get(idx(109)))
                {
                    self.app.set_profile(Profile { height, buffer });
                }
            }
            117 if event == BN_CLICKED => playlists::open(h, &self.app.library),
            110 => {
                self.expanded = !self.expanded;
                self.layout(h);
                if self.expanded && self.nvml.is_none() {
                    self.nvml = Nvidia::load();
                }
            }
            _ => return,
        }
        self.refresh(h);
    }
}

struct Nvidia {
    lib: libloading::Library,
    device: usize,
}
impl Nvidia {
    fn load() -> Option<Self> {
        let dll =
            std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join("System32/nvml.dll");
        unsafe {
            let lib = libloading::Library::new(dll).ok()?;
            let mut device = 0;
            let init = lib
                .get::<unsafe extern "C" fn() -> i32>(b"nvmlInit_v2")
                .ok()?;
            let handle = lib
                .get::<unsafe extern "C" fn(u32, *mut usize) -> i32>(
                    b"nvmlDeviceGetHandleByIndex_v2",
                )
                .ok()?;
            if init() != 0 {
                return None;
            }
            let ok = handle(0, &mut device) == 0;
            ok.then_some(Self { lib, device })
        }
    }
    fn sample(&self) -> Option<u32> {
        let mut rates = [0u32; 2];
        unsafe {
            let read = self
                .lib
                .get::<unsafe extern "C" fn(usize, *mut u32) -> i32>(
                    b"nvmlDeviceGetUtilizationRates",
                )
                .ok()?;
            (read(self.device, rates.as_mut_ptr()) == 0).then_some(rates[0])
        }
    }
}
impl Drop for Nvidia {
    fn drop(&mut self) {
        unsafe {
            if let Ok(stop) = self
                .lib
                .get::<unsafe extern "C" fn() -> i32>(b"nvmlShutdown")
            {
                stop();
            }
        }
    }
}

fn colors(msg: u32, wp: usize, lp: isize) -> Option<isize> {
    // Painting can re-enter while a control is being changed.
    if matches!(
        msg,
        WM_CTLCOLORSTATIC | WM_CTLCOLORDLG | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN | WM_CTLCOLOREDIT
    ) {
        unsafe {
            let dc = wp as HDC;
            let id = GetDlgCtrlID(lp as HWND);
            let bg = if matches!(msg, WM_CTLCOLORLISTBOX | WM_CTLCOLOREDIT) {
                0x32261b
            } else {
                BG
            };
            SetBkColor(dc, bg);
            SetDCBrushColor(dc, bg);
            SetTextColor(
                dc,
                match id {
                    102 | 105 | 212 | 218 => MINT,
                    106 | 112 | -1 => 0xc6b9a9,
                    _ => 0xffffff,
                },
            );
            return Some(GetStockObject(DC_BRUSH) as isize);
        }
    }
    None
}

unsafe extern "system" fn dialog(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    if let Some(brush) = colors(msg, wp, lp) {
        return brush;
    }
    WINDOW.with(|cell| {
        let Ok(mut state) = cell.try_borrow_mut() else {
            return 0;
        };
        let Some(win) = state.as_mut() else { return 0 };
        match msg {
            WM_INITDIALOG => unsafe {
                let module = GetModuleHandleW(null());
                let big = LoadIconW(module, 2usize as _);
                SendMessageW(h, WM_SETICON, ICON_BIG as usize, big as isize);
                win.icon = LoadImageW(
                    module,
                    2usize as _,
                    IMAGE_ICON,
                    GetSystemMetrics(SM_CXSMICON),
                    GetSystemMetrics(SM_CYSMICON),
                    0,
                );
                SendMessageW(h, WM_SETICON, ICON_SMALL as usize, win.icon as isize);
                let mut size = RECT {
                    bottom: 16,
                    ..Default::default()
                };
                MapDialogRect(h, &mut size);
                win.font = CreateFontW(
                    -size.bottom,
                    0,
                    0,
                    0,
                    650,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    w!("Segoe UI"),
                );
                for id in [101, 105] {
                    SendDlgItemMessageW(h, id, WM_SETFONT, win.font as usize, 1);
                }
                for (id, values, current) in [
                    (
                        108,
                        &[
                            "Авто · оригинал / до 1080p",
                            "Через ПК · до 720p",
                            "Через ПК · до 1080p",
                            "Через ПК · до 4K",
                        ][..],
                        HEIGHTS.iter().position(|&n| n == win.app.profile.height),
                    ),
                    (
                        109,
                        &["5 секунд", "15 секунд", "30 секунд", "60 секунд", "Авто"][..],
                        BUFFERS.iter().position(|&n| n == win.app.profile.buffer),
                    ),
                ] {
                    for label in values {
                        SendDlgItemMessageW(h, id, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
                    }
                    SendDlgItemMessageW(h, id, CB_SETCURSEL, current.unwrap_or_default(), 0);
                }
                SetWindowTheme(GetDlgItem(h, 113), w!(""), w!(""));
                CheckDlgButton(h, 113, autostart::enabled().unwrap_or(false) as u32);
                win.folders(h, 0);
                SetTimer(h, 1, 1000, None);
                win.layout(h);
                win.refresh(h);
            },
            WM_COMMAND => win.command(h, (wp & 0xffff) as i32, (wp >> 16) as u32),
            WM_TIMER if win.waiting_for_lan > 0 => {
                win.waiting_for_lan -= 1;
                if win.waiting_for_lan == 0 || !crate::Lan::detect().ip.is_loopback() {
                    win.waiting_for_lan = 0;
                    win.app.toggle();
                    win.tray(h, false);
                    if win.app.server.is_none() || !win.tray(h, true) {
                        win.restore(h);
                    }
                }
            }
            WM_TIMER if !win.in_tray => win.stats(h),
            WM_SYSCOMMAND if wp as u32 & 0xfff0 == SC_MINIMIZE => {
                if !win.tray(h, true) {
                    return 0;
                }
                unsafe {
                    ShowWindow(h, SW_HIDE);
                }
            }
            TRAY => match lp as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => win.restore(h),
                WM_RBUTTONUP => win.popup(h),
                _ => {}
            },
            WM_CLOSE => unsafe {
                if win.in_tray {
                    win.tray(h, false);
                }
                KillTimer(h, 1);
                DestroyWindow(h);
                PostQuitMessage(0);
            },
            _ if msg == win.recreated && win.in_tray => {
                if !win.tray(h, true) {
                    win.restore(h)
                }
            }
            _ => return 0,
        }
        1
    })
}
// A manual launch after sign-in opens the existing tray window. Isolated
// profiles and command-line servers can still run alongside the desktop app.
fn existing_window(tray: bool) -> bool {
    if std::env::var_os("LOCAL_MEDIA_SETTINGS").is_some() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    unsafe {
        let mut h = null_mut();
        loop {
            h = FindWindowExW(null_mut(), h, w!("#32770"), w!("Local Media"));
            if h.is_null() {
                return false;
            }
            if GetDlgItem(h, 113).is_null() {
                continue;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                continue;
            }
            let mut path = [0u16; 1024];
            let mut len = path.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
            CloseHandle(process);
            if ok != 0
                && std::path::Path::new(&String::from_utf16_lossy(&path[..len as usize])) == exe
            {
                if !tray {
                    PostMessageW(h, TRAY, 0, WM_LBUTTONUP as isize);
                }
                return true;
            }
        }
    }
}

pub fn run(launch: bool, tray: bool) {
    if existing_window(tray) {
        return;
    }
    let mut app = Desktop::new();
    let wait = tray
        && app.library.available()
        && std::env::var_os("LOCAL_MEDIA_LOOPBACK_PORT").is_none()
        && crate::Lan::detect().ip.is_loopback();
    if launch && !wait && app.library.available() {
        app.toggle();
    }
    unsafe {
        WINDOW.with(|cell| {
            cell.replace(Some(Window {
                app,
                expanded: false,
                icon: null_mut(),
                font: null_mut(),
                recreated: RegisterWindowMessageW(w!("TaskbarCreated")),
                in_tray: false,
                waiting_for_lan: if wait { 60 } else { 0 },
                last_cpu: (0, 0),
                nvml: None,
            }))
        });
        // A modeless dialog stays hidden until explicitly shown, avoiding a flash on login.
        let h = CreateDialogParamW(
            GetModuleHandleW(null()),
            100usize as _,
            null_mut(),
            Some(dialog),
            0,
        );
        if h.is_null() {
            crate::error(&std::io::Error::last_os_error().to_string());
        } else {
            let hidden = WINDOW.with(|cell| {
                let mut state = cell.borrow_mut();
                let win = state.as_mut().unwrap();
                tray && (wait || win.app.server.is_some()) && win.tray(h, true)
            });
            if !hidden {
                WINDOW.with(|cell| cell.borrow_mut().as_mut().unwrap().waiting_for_lan = 0);
                ShowWindow(h, SW_SHOW);
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if IsDialogMessageW(h, &msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        if let Some(window) = WINDOW.with(|cell| cell.take()) {
            if !window.icon.is_null() {
                DestroyIcon(window.icon);
            }
            DeleteObject(window.font);
        }
    }
}
