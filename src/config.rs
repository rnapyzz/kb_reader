//! 設定ファイル。開くフォルダの場所、文字の大きさ、テーマ、ミニマップと左の一覧の出し方、一覧の並び順、ブックマーク、隠したメニュー、カレンダーの出し方、メモを入れるフォルダを覚えておく。
//! 置き場所は OS の決まった場所（Mac なら ~/Library/Application Support/kb_reader/config.toml）

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub struct Config {
    /// 開くフォルダ。まだ選んでいなければ None
    pub root: Option<PathBuf>,
    /// 文字の大きさの倍率。1.0 がふつう
    pub zoom: Option<f32>,
    /// 画面の色の組み合わせの名前（theme.rs の id）
    pub theme: Option<String>,
    /// ミニマップを開いているか
    pub minimap: Option<bool>,
    /// 左の一覧を開いているか
    pub sidebar: Option<bool>,
    /// 左の一覧の幅（rem）
    pub sidebar_width: Option<f32>,
    /// プロジェクトの一覧の並び順。自分で並び替えていなければ None
    pub project_order: Option<Vec<String>>,
    /// メンバーの一覧の並び順
    pub people_order: Option<Vec<String>>,
    /// 左の一覧に出さないメニュー（名前は menu.rs の id）。なければ全部出す
    pub hidden_menus: Option<Vec<String>>,
    /// カレンダーに出さない種類（名前は calendar.rs の id）
    pub hidden_kinds: Option<Vec<String>>,
    /// カレンダーの1マスの大きさ（名前は calendar.rs の Unit の id）
    pub calendar_unit: Option<String>,
    /// 左の一覧の、ブックマークを開いているか
    pub bookmarks_open: Option<bool>,
    /// ブックマーク。開いたフォルダの場所ごとに分ける（書き方は bookmarks.rs）
    pub bookmarks: Option<BTreeMap<String, Vec<String>>>,
    /// メモを入れるフォルダ。開いたフォルダの場所ごとに、そこから見た場所で覚える（空なら、開いたフォルダそのもの）
    pub memo_places: Option<BTreeMap<String, String>>,
}

/// 設定を置くフォルダの名前
const FOLDER: &str = "kb_reader";
/// 前の名前。新しいほうにまだ設定がなければ、ここから引き継ぐ（読むだけで、書いたり消したりはしない）
const OLD_FOLDER: &str = "manager-app";

fn path_in(base: &Path, folder: &str) -> PathBuf {
    base.join(folder).join("config.toml")
}

/// 設定ファイルの場所。書くのはいつもここ
fn path() -> Option<PathBuf> {
    dirs::config_dir().map(|base| path_in(&base, FOLDER))
}

/// base の中の設定を読む。ないとき・読めないときは、空の設定にする
fn load_from(base: &Path) -> Config {
    let new = path_in(base, FOLDER);
    let path = if new.exists() {
        new
    } else {
        path_in(base, OLD_FOLDER)
    };
    match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).unwrap_or_default(),
        Err(_) => Config::default(),
    }
}

impl Config {
    /// 設定ファイルを読む。ないとき・読めないときは、空の設定にする
    pub fn load() -> Config {
        dirs::config_dir().map_or_else(Config::default, |base| load_from(&base))
    }

    /// 設定ファイルを読んで、一部だけ書き換えて、保存する
    pub fn update(change: impl FnOnce(&mut Config)) {
        let mut config = Config::load();
        change(&mut config);
        if let Err(e) = config.save() {
            eprintln!("設定を保存できませんでした：{e}");
        }
    }

    /// 設定ファイルに書く。フォルダがなければ作る
    pub fn save(&self) -> Result<(), String> {
        let path = path().ok_or("設定ファイルの場所が分かりません")?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        fs::write(&path, text).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ブックマークはフォルダごとに分けて残る() {
        let lines = |name: &str| vec![format!("page:{name}.md")];
        let all = BTreeMap::from([
            ("/会社/kb".to_string(), lines("仕事")),
            (r"C:\kb".to_string(), lines("家")),
        ]);
        let config = Config {
            theme: Some("paper".to_string()),
            bookmarks: Some(all.clone()),
            ..Config::default()
        };
        let read: Config = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(read.bookmarks, Some(all));
        assert_eq!(read.theme.as_deref(), Some("paper"));
    }

    #[test]
    fn 前の名前の設定を引き継ぐ() {
        let name = format!("kb-reader-config-{}", std::process::id());
        let base = std::env::temp_dir().join(name);
        let save = |folder: &str, theme: &str| {
            let path = path_in(&base, folder);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("theme = \"{theme}\"")).unwrap();
        };
        assert_eq!(load_from(&base).theme, None);
        save(OLD_FOLDER, "paper");
        assert_eq!(load_from(&base).theme.as_deref(), Some("paper"));
        // 新しいほうがあれば、もう前のものは見ない
        save(FOLDER, "fog");
        assert_eq!(load_from(&base).theme.as_deref(), Some("fog"));
        fs::remove_dir_all(&base).ok();
    }
}
