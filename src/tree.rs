//! 左の一覧に出す、ファイルとフォルダのツリー

use std::{
    collections::HashSet,
    fs::read_dir,
    path::{Path, PathBuf},
};

/// ツリーの1つ。children が Some ならフォルダ、None ならファイル
pub struct Node {
    pub path: PathBuf,
    pub name: String,
    pub children: Option<Vec<Node>>,
}

/// フォルダの中を、下の階層まで全部読む（再帰）。
/// - 頭に `.` がつくもの（`.git`、`.obsidian` など）は除く
/// - ファイルは `.md` だけ。`.md` が1つもないフォルダも除く
/// - フォルダが先、ファイルがあと。それぞれ名前順
pub fn load(dir: &Path) -> Vec<Node> {
    let Ok(entries) = read_dir(dir) else {
        return Vec::new();
    };

    let mut folders = Vec::new();
    let mut files = Vec::new();
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            let children = load(&path);
            if !children.is_empty() {
                folders.push(Node {
                    path,
                    name,
                    children: Some(children),
                });
            }
        } else if path.extension().is_some_and(|ext| ext == "md") {
            let name = name.trim_end_matches(".md").to_string();
            files.push(Node {
                path,
                name,
                children: None,
            });
        }
    }

    folders.sort_by(|a, b| a.name.cmp(&b.name));
    files.sort_by(|a, b| a.name.cmp(&b.name));
    folders.extend(files);
    folders
}

/// 画面に出す1行。depth は字下げの段数
pub struct Row<'a> {
    pub node: &'a Node,
    pub depth: usize,
}

/// 開いているフォルダの中だけをたどって、上から順に並べる
pub fn visible_rows<'a>(nodes: &'a [Node], expanded: &HashSet<PathBuf>) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    push_rows(nodes, expanded, 0, &mut rows);
    rows
}

fn push_rows<'a>(
    nodes: &'a [Node],
    expanded: &HashSet<PathBuf>,
    depth: usize,
    rows: &mut Vec<Row<'a>>,
) {
    for node in nodes {
        rows.push(Row { node, depth });
        if let Some(children) = &node.children {
            if expanded.contains(&node.path) {
                push_rows(children, expanded, depth + 1, rows);
            }
        }
    }
}

/// ツリーの中のファイルを、全部1つのリストにする（リンクの飛び先を探すときに使う）
pub fn all_files(nodes: &[Node]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for node in nodes {
        match &node.children {
            Some(children) => files.extend(all_files(children)),
            None => files.push(node.path.clone()),
        }
    }
    files
}
