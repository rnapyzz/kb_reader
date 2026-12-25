//! 設定ファイル。開くフォルダの場所、文字の大きさ、テーマ、ミニマップと左の一覧の出し方、一覧の並び順を覚えておく。
//! 置き場所は OS の決まった場所（Mac なら ~/Library/Application Support/manager-app/config.toml）

use std::{fs, path::PathBuf};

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
}

/// 設定ファイルの場所
fn path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("manager-app").join("config.toml"))
}

impl Config {
    /// 設定ファイルを読む。ないとき・読めないときは、空の設定にする
    pub fn load() -> Config {
        let Some(path) = path() else {
            return Config::default();
        };
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).unwrap_or_default(),
            Err(_) => Config::default(),
        }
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
