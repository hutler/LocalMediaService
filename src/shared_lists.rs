//! Only the Windows dialog writes these recipes. HTTP clients get relative paths.
use crate::{Shared, library::Library};
use axum::{Json, extract::State, http::StatusCode as Code};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Recipe {
    pub name: String,
    pub folder: PathBuf,
    pub recursive: bool,
    pub watched: bool,
    pub order: String,
    pub repeat: String,
    #[serde(default = "default_fade")]
    pub fade: String,
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub excluded: Vec<String>,
}

fn default_fade() -> String {
    "2".to_owned()
}

#[derive(Serialize)]
pub struct Summary {
    name: String,
    dir: String,
    recursive: bool,
    watched: bool,
    order: String,
    repeat: String,
    fade: String,
}

pub fn load(dir: &Path) -> io::Result<Vec<Recipe>> {
    match fs::read(dir.join("playlists.json")) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}
#[cfg(any(windows, test))]
pub fn save(dir: &Path, recipes: &[Recipe]) -> io::Result<()> {
    let temp = dir.join("playlists.json.tmp");
    fs::write(&temp, serde_json::to_vec_pretty(recipes)?)?;
    fs::rename(temp, dir.join("playlists.json"))
}

fn summaries(library: &Library, recipes: Vec<Recipe>) -> Vec<Summary> {
    recipes
        .into_iter()
        .filter_map(|r| {
            let dir = library.catalog_dir(&r.folder)?;
            Some(Summary {
                name: r.name,
                dir,
                recursive: r.recursive,
                watched: r.watched,
                order: r.order,
                repeat: r.repeat,
                fade: r.fade,
            })
        })
        .collect()
}
pub async fn index(State(app): State<Shared>) -> Result<Json<Vec<Summary>>, Code> {
    tokio::task::spawn_blocking(move || {
        let recipes = load(&crate::settings()).map_err(|_| Code::INTERNAL_SERVER_ERROR)?;
        Ok(Json(summaries(&app.root, recipes)))
    })
    .await
    .map_err(|_| Code::INTERNAL_SERVER_ERROR)?
}
pub fn find(library: &Library, name: &str, dir: &str) -> Result<Recipe, Code> {
    load(&crate::settings())
        .map_err(|_| Code::INTERNAL_SERVER_ERROR)?
        .into_iter()
        .find(|r| r.name == name && library.catalog_dir(&r.folder).as_deref() == Some(dir))
        .ok_or(Code::NOT_FOUND)
}

#[test]
fn shared_recipes_stay_in_the_original_library() {
    let base = std::env::temp_dir().join(format!("lms-recipes-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    let folder = base.join("Shows");
    fs::create_dir(&folder).unwrap();
    let lib = Library::single(base.clone());
    let recipe = Recipe {
        name: "Мой список".into(),
        folder: folder.clone(),
        recursive: true,
        watched: true,
        order: "custom".into(),
        repeat: "all".into(),
        fade: default_fade(),
        items: vec!["episode.mp4".into()],
        excluded: vec![],
    };
    save(&base, &[recipe]).unwrap();
    let loaded = load(&base).unwrap();
    assert_eq!(loaded[0].items, ["episode.mp4"]);
    let json = serde_json::to_value(summaries(&lib, loaded.clone())).unwrap();
    assert_eq!(json[0]["dir"], "Shows");
    #[cfg(windows)]
    {
        let canonical = Library::single(fs::canonicalize(&base).unwrap());
        let alias = base
            .parent()
            .unwrap()
            .join(base.file_name().unwrap().to_ascii_uppercase());
        assert_eq!(
            canonical.catalog_dir(&alias.join("Shows")).as_deref(),
            Some("Shows")
        );
    }
    assert!(json[0].get("folder").is_none());
    assert!(lib.catalog_dir(&folder.join("..")).is_none());
    assert!(summaries(&Library::single(base.join("different")), loaded.clone()).is_empty());
    fs::remove_dir(&folder).unwrap();
    assert!(summaries(&lib, loaded).is_empty());
    save(&base, &[]).unwrap();
    assert!(load(&base).unwrap().is_empty());
    fs::remove_file(base.join("playlists.json")).unwrap();
    fs::remove_dir(base).unwrap();
}
