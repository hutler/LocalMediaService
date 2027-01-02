use super::*;
use crate::{
    library::Library,
    shared_lists::{self, Recipe},
};
use std::{collections::HashSet, path::PathBuf};

const ORDER: [(&str, &str); 7] = [
    ("normal", "По порядку"),
    ("reverse", "В обратном порядке"),
    ("shuffle", "Перемешать"),
    ("random", "Случайный"),
    ("new", "Сначала новые"),
    ("old", "Сначала старые"),
    ("custom", "Свой порядок"),
];
const FADE: [(&str, &str); 5] = [
    ("0", "Выкл."),
    ("1", "1 секунда"),
    ("2", "2 секунды"),
    ("3", "3 секунды"),
    ("5", "5 секунд"),
];
const REPEAT: [(&str, &str); 3] = [
    ("off", "Выключен"),
    ("all", "Весь список"),
    ("one", "Один ролик"),
];

struct Manager {
    library: Library,
    lists: Vec<Recipe>,
    index: Option<usize>,
    initial: PathBuf,
    original: Option<Recipe>,
    items: Vec<String>,
    excluded: Vec<String>,
    loaded: bool,
    dirty: bool,
}

fn send(h: HWND, id: i32, msg: u32, index: usize, value: isize) -> isize {
    unsafe { SendDlgItemMessageW(h, id, msg, index, value) }
}
fn value(h: HWND, id: i32) -> String {
    let mut buf = vec![0u16; 32768];
    let len = unsafe { GetDlgItemTextW(h, id, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..len as usize])
        .trim()
        .to_owned()
}
fn enabled(h: HWND, id: i32, yes: bool) {
    unsafe {
        EnableWindow(GetDlgItem(h, id), yes as i32);
    }
}
fn checked(h: HWND, id: i32) -> bool {
    unsafe { IsDlgButtonChecked(h, id) == BST_CHECKED as u32 }
}
fn confirm(h: HWND, msg: &str) -> bool {
    unsafe {
        MessageBoxW(
            h,
            wide(msg).as_ptr(),
            w!("Плейлисты"),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
    }
}
fn warn(h: HWND, msg: &str) {
    unsafe {
        MessageBoxW(
            h,
            wide(msg).as_ptr(),
            w!("Плейлисты"),
            MB_OK | MB_ICONWARNING,
        );
    }
}
fn select(h: HWND, id: i32) -> Option<usize> {
    usize::try_from(send(h, id, LB_GETCURSEL, 0, 0)).ok()
}
fn fill<'a>(h: HWND, id: i32, items: impl Iterator<Item = &'a str>, at: Option<usize>) {
    send(h, id, WM_SETREDRAW, 0, 0);
    send(h, id, LB_RESETCONTENT, 0, 0);
    let mut width = 0;
    for item in items {
        width = width.max(item.chars().count());
        send(h, id, LB_ADDSTRING, 0, wide(item).as_ptr() as isize);
    }
    send(h, id, LB_SETHORIZONTALEXTENT, width * 12, 0);
    send(h, id, LB_SETCURSEL, at.unwrap_or(usize::MAX), 0);
    send(h, id, WM_SETREDRAW, 1, 0);
    unsafe {
        InvalidateRect(GetDlgItem(h, id), null(), 1);
    }
}
fn pick(h: HWND, id: i32, choices: &[(&str, &str)], code: &str) {
    let i = choices
        .iter()
        .position(|&(v, _)| v == code)
        .unwrap_or_default();
    send(h, id, CB_SETCURSEL, i, 0);
}
fn choice(h: HWND, id: i32, choices: &[(&str, &str)]) -> String {
    let i = send(h, id, CB_GETCURSEL, 0, 0) as usize;
    choices.get(i).unwrap_or(&choices[0]).0.to_string()
}
impl Manager {
    fn init(&mut self, h: HWND) {
        for id in [209, 210] {
            unsafe {
                SetWindowTheme(GetDlgItem(h, id), w!(""), w!(""));
            }
        }
        for (id, values) in [(207, &ORDER[..]), (208, &REPEAT[..]), (219, &FADE[..])] {
            for &(_, label) in values {
                send(h, id, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
            }
        }
        send(
            h,
            204,
            windows_sys::Win32::UI::Controls::EM_SETLIMITTEXT,
            80,
            0,
        );
        self.show(h, (!self.lists.is_empty()).then_some(0));
    }
    fn show(&mut self, h: HWND, index: Option<usize>) {
        self.index = index;
        fill(h, 201, self.lists.iter().map(|r| r.name.as_str()), index);
        enabled(h, 203, index.is_some());
        self.original = index.map(|i| self.lists[i].clone());
        let r = self.original.as_ref();
        text(h, 204, r.map_or("", |r| r.name.as_str()));
        text(
            h,
            205,
            &r.map_or_else(|| self.initial.clone(), |r| r.folder.clone())
                .to_string_lossy(),
        );
        pick(h, 207, &ORDER, r.map_or("normal", |r| r.order.as_str()));
        pick(h, 219, &FADE, r.map_or("2", |r| r.fade.as_str()));
        pick(h, 208, &REPEAT, r.map_or("off", |r| r.repeat.as_str()));
        unsafe {
            CheckDlgButton(h, 209, r.is_none_or(|r| r.recursive) as u32);
            CheckDlgButton(h, 210, r.is_some_and(|r| !r.watched) as u32);
        }
        let missing = r.is_some_and(|r| self.library.catalog_dir(&r.folder).is_none());
        self.reset(h);
        self.dirty = false;
        text(
            h,
            218,
            if missing {
                "Папка недоступна. Выберите другую папку из медиатеки."
            } else {
                "Списки видны всем клиентам медиатеки. Состав обновляется при открытии на ТВ."
            },
        );
    }
    fn reset(&mut self, h: HWND) {
        self.loaded = false;
        self.items.clear();
        self.excluded.clear();
        if let Some(r) = &self.original
            && r.folder == PathBuf::from(value(h, 205))
        {
            self.items.clone_from(&r.items);
            self.excluded.clone_from(&r.excluded);
        }
        send(h, 213, LB_RESETCONTENT, 0, 0);
        for id in 214..=217 {
            enabled(h, id, false)
        }
        text(h, 212, "Новые видео добавляются автоматически");
    }
    fn folder(&self, h: HWND) -> Option<PathBuf> {
        let path = PathBuf::from(value(h, 205));
        if self.library.catalog_dir(&path).is_none() {
            warn(
                h,
                "Выберите подключённую папку медиатеки или одну из её подпапок.",
            );
            return None;
        }
        Some(path)
    }
    fn preview(&mut self, h: HWND, reset: bool) -> bool {
        let Some(folder) = self.folder(h) else {
            return false;
        };
        let Ok(mut files) = crate::catalog::preview(folder, checked(h, 209)) else {
            warn(
                h,
                "Не удалось прочитать папку. Проверьте доступность или выберите меньшую папку.",
            );
            return false;
        };
        if reset {
            self.excluded.clear();
            pick(h, 207, &ORDER, "normal");
        } else {
            let excluded: HashSet<_> = self.excluded.iter().collect();
            files.retain(|p| !excluded.contains(p));
            if choice(h, 207, &ORDER) == "custom" {
                let order: std::collections::HashMap<_, _> =
                    self.items.iter().enumerate().map(|(i, p)| (p, i)).collect();
                files.sort_by_key(|p| order.get(p).copied().unwrap_or(usize::MAX));
            }
        }
        self.items = files;
        self.loaded = true;
        self.render(h, 0);
        true
    }
    fn render(&self, h: HWND, at: usize) {
        fill(
            h,
            213,
            self.items.iter().map(String::as_str),
            Some(at.min(self.items.len().saturating_sub(1))),
        );
        text(
            h,
            212,
            &format!(
                "Видео: {}  ·  Исключено: {}",
                self.items.len(),
                self.excluded.len()
            ),
        );
        for id in 214..=216 {
            enabled(h, id, !self.items.is_empty());
        }
        enabled(h, 217, true);
    }
    fn persist(&mut self, h: HWND, updated: Vec<Recipe>, index: Option<usize>) {
        if let Err(e) = shared_lists::save(&crate::settings(), &updated) {
            warn(h, &format!("Не удалось записать плейлисты.\n{e}"));
            return;
        }
        self.lists = updated;
        self.show(h, index);
        text(
            h,
            218,
            "Сохранено. Открытая вкладка «Плейлисты» обновится в течение нескольких секунд.",
        );
    }
    fn save(&mut self, h: HWND) {
        let name = value(h, 204);
        if name.is_empty()
            || name.chars().any(char::is_control)
            || self
                .lists
                .iter()
                .enumerate()
                .any(|(i, r)| Some(i) != self.index && r.name.to_lowercase() == name.to_lowercase())
        {
            warn(h, "Введите уникальное название плейлиста.");
            return;
        }
        let Some(folder) = self.folder(h) else { return };
        let order = choice(h, 207, &ORDER);
        if order == "custom" && !self.loaded && !self.preview(h, false) {
            return;
        }
        let recipe = Recipe {
            name,
            folder,
            recursive: checked(h, 209),
            watched: !checked(h, 210),
            items: if order == "custom" {
                self.items.clone()
            } else {
                Vec::new()
            },
            order,
            repeat: choice(h, 208, &REPEAT),
            fade: choice(h, 219, &FADE),
            excluded: self.excluded.clone(),
        };
        let mut updated = self.lists.clone();
        let i = self.index.unwrap_or(updated.len());
        if i == updated.len() {
            updated.push(recipe)
        } else {
            updated[i] = recipe
        }
        self.persist(h, updated, Some(i));
    }
    fn command(&mut self, h: HWND, id: i32, event: u32) {
        match id {
            1 => self.save(h),
            2 | 202 => {
                if self.dirty && !confirm(h, "Не сохранять внесённые изменения?")
                {
                    return;
                }
                if id == 2 {
                    unsafe {
                        EndDialog(h, 0);
                    }
                } else {
                    self.show(h, None)
                }
            }
            201 if event == LBN_SELCHANGE => {
                let selection = select(h, 201);
                if selection == self.index {
                    return;
                }
                if self.dirty && !confirm(h, "Перейти к другому списку без сохранения изменений?")
                {
                    send(h, 201, LB_SETCURSEL, self.index.unwrap_or(usize::MAX), 0);
                    return;
                }
                self.show(h, selection);
            }
            203 => {
                let Some(i) = self.index else { return };
                if confirm(
                    h,
                    &format!(
                        "Удалить плейлист «{}»? Видео останутся на диске.",
                        self.lists[i].name
                    ),
                ) {
                    let mut updated = self.lists.clone();
                    updated.remove(i);
                    let selected = updated.len().checked_sub(1).map(|last| last.min(i));
                    self.persist(h, updated, selected);
                }
            }
            204 | 205 if event == EN_CHANGE => {
                self.dirty = true;
                if id == 205 {
                    self.reset(h)
                }
            }
            206 => {
                let picker = rfd::FileDialog::new()
                    .set_title("Выберите папку из медиатеки")
                    .set_directory(value(h, 205));
                if let Some(folder) = picker.pick_folder() {
                    if self.library.catalog_dir(&folder).is_none() {
                        warn(
                            h,
                            "Эта папка не входит в медиатеку. Сначала добавьте её в главном окне.",
                        );
                        return;
                    }
                    text(h, 205, &folder.to_string_lossy());
                    self.reset(h);
                    if value(h, 204).is_empty()
                        && let Some(n) = folder.file_name()
                    {
                        text(h, 204, &n.to_string_lossy());
                    }
                    self.dirty = true;
                }
            }
            207 | 208 | 219 if event == CBN_SELCHANGE => self.dirty = true,
            209 | 210 if event == BN_CLICKED => {
                self.dirty = true;
                if id == 209 {
                    self.loaded = false;
                    send(h, 213, LB_RESETCONTENT, 0, 0);
                    text(h, 212, "Загрузите состав для просмотра");
                    for id in 214..=217 {
                        enabled(h, id, false)
                    }
                }
            }
            211 => {
                self.preview(h, false);
            }
            214..=216 if self.loaded => {
                let Some(i) = select(h, 213) else { return };
                if i >= self.items.len() {
                    return;
                }
                let mut at = i;
                if id == 216 {
                    self.excluded.push(self.items.remove(i))
                } else {
                    if (id == 214 && i == 0) || (id == 215 && i + 1 == self.items.len()) {
                        return;
                    }
                    at = if id == 214 { i - 1 } else { i + 1 };
                    self.items.swap(i, at);
                    pick(h, 207, &ORDER, "custom");
                }
                self.dirty = true;
                self.render(h, at);
            }
            217 if confirm(h, "Вернуть все исключённые видео и исходный порядок?") => {
                if self.preview(h, true) {
                    self.dirty = true
                }
            }
            _ => {}
        }
    }
}

// The RefCell lives for the duration of the synchronous DialogBox call.
// Win32 can re-enter while filling the edit controls or showing a file picker.
unsafe extern "system" fn dialog(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    if let Some(brush) = colors(msg, wp, lp) {
        return brush;
    }
    if msg == WM_INITDIALOG {
        unsafe {
            SetWindowLongPtrW(h, GWLP_USERDATA, lp);
        }
    }
    let ptr = unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } as *const RefCell<Manager>;
    let Some(manager) = (unsafe { ptr.as_ref() }) else {
        return 0;
    };
    let Ok(mut manager) = manager.try_borrow_mut() else {
        return 0;
    };
    match msg {
        WM_INITDIALOG => manager.init(h),
        WM_COMMAND => manager.command(h, (wp & 0xffff) as i32, (wp >> 16) as u32),
        WM_CLOSE => manager.command(h, 2, 0),
        _ => return 0,
    }
    1
}

pub(super) fn open(h: HWND, library: &Library) {
    let lists = match shared_lists::load(&crate::settings()) {
        Ok(lists) => lists,
        Err(e) => {
            warn(h, &format!("Не удалось прочитать playlists.json.\n{e}"));
            return;
        }
    };
    let index = select(h, 103).unwrap_or_default();
    let initial = library
        .folders()
        .nth(index)
        .or_else(|| library.first())
        .map(PathBuf::from)
        .unwrap_or_default();
    let manager = RefCell::new(Manager {
        library: library.clone(),
        lists,
        index: None,
        initial,
        original: None,
        items: Vec::new(),
        excluded: Vec::new(),
        loaded: false,
        dirty: false,
    });
    let rc = unsafe {
        DialogBoxParamW(
            GetModuleHandleW(null()),
            200usize as _,
            h,
            Some(dialog),
            &manager as *const _ as isize,
        )
    };
    if rc == -1 {
        warn(h, &std::io::Error::last_os_error().to_string())
    }
}
