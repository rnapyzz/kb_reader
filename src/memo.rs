//! ひとことメモ。思いついたことを、メモ置き場の1つのファイルの末尾に足す。
//! どのページの話かは書かない（ページへのひとことは、付箋にする）

use std::{
    fs::{create_dir, read_dir},
    io,
    path::{Path, PathBuf},
};

use crate::notes::{INBOX, append};

const FILE_NAME: &str = "メモ.md";
const HEADER: &str = "# メモ\n\n";

/// メモを入れるフォルダの候補
#[derive(Debug, PartialEq)]
pub struct Choice {
    pub dir: PathBuf,
    /// メモ置き場（00_inbox）が、もうあるか
    pub has_inbox: bool,
}

/// メモを入れるフォルダ。前に選んだもの（chosen）が先で、なければ、メモ置き場のある root。
/// どちらもなければ None（画面で選んでもらう）
pub fn place(root: &Path, chosen: Option<&str>) -> Option<PathBuf> {
    chosen
        .map(|inside| root.join(inside))
        .filter(|dir| dir.is_dir())
        .or_else(|| root.join(INBOX).is_dir().then(|| root.to_path_buf()))
}

/// 選べるフォルダ。root と、そのすぐ下のフォルダ全部。もう1つ下は、メモ置き場のあるものだけ。
/// メモ置き場のあるものを先に並べる
pub fn choices(root: &Path) -> Vec<Choice> {
    let choice = |dir: PathBuf| Choice {
        has_inbox: dir.join(INBOX).is_dir(),
        dir,
    };
    let mut found = vec![choice(root.to_path_buf())];
    for dir in folders(root) {
        let below = folders(&dir).into_iter().map(choice);
        found.extend(below.filter(|c| c.has_inbox));
        found.push(choice(dir));
    }
    found.sort_by_key(|c| (!c.has_inbox, c.dir.clone()));
    found
}

/// dir のすぐ下のフォルダ。頭に `.` がつくものと、メモ置き場そのものと、リンクは除く
fn folders(dir: &Path) -> Vec<PathBuf> {
    let entries = read_dir(dir).into_iter().flatten().flatten();
    entries
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| {
            let name = e.file_name();
            name != INBOX && !name.to_string_lossy().starts_with('.')
        })
        .map(|e| e.path())
        .collect()
}

/// メモを書くファイル。dir は place で決めたフォルダ
pub fn file(dir: &Path) -> PathBuf {
    dir.join(INBOX).join(FILE_NAME)
}

/// メモを1つ足す。メモ置き場がなければ作る。改行や続いた空白は、1つの空白にまとめる
pub fn add(dir: &Path, text: &str, time: &str) -> io::Result<()> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let inbox = dir.join(INBOX);
    if !inbox.is_dir() {
        create_dir(&inbox)?;
    }
    append(&file(dir), HEADER, &format!("- {time} {text}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, read_to_string, remove_dir_all, write};

    #[test]
    fn メモ置き場のファイルの末尾に足す() {
        let root = std::env::temp_dir().join(format!("kb-reader-memo-{}", std::process::id()));
        create_dir_all(&root).unwrap();
        // メモ置き場は、最初に足すときに作る
        let path = root.join(INBOX).join("メモ.md");
        add(&root, " 1つ目\n 続き ", "2026-12-31 23:00").unwrap();
        assert_eq!(
            read_to_string(&path).unwrap(),
            "# メモ\n\n- 2026-12-31 23:00 1つ目 続き\n"
        );
        // 前からあるものは変えない。最後に改行がなくても、行がつながらない
        write(&path, "前のメモ").unwrap();
        add(&root, "2つ目", "2027-01-01 09:00").unwrap();
        assert_eq!(
            read_to_string(&path).unwrap(),
            "前のメモ\n- 2027-01-01 09:00 2つ目\n"
        );
        remove_dir_all(&root).ok();
    }

    #[test]
    fn 入れるフォルダを選ぶ() {
        let root = std::env::temp_dir().join(format!("kb-reader-places-{}", std::process::id()));
        for dir in ["あ", "い/00_inbox", "う/深い/00_inbox", "う/ほか", ".git"] {
            create_dir_all(root.join(dir)).unwrap();
        }
        let found: Vec<_> = choices(&root)
            .into_iter()
            .map(|c| {
                (
                    c.dir.strip_prefix(&root).unwrap().to_path_buf(),
                    c.has_inbox,
                )
            })
            .collect();
        let expected = [
            ("い", true),
            ("う/深い", true),
            ("", false),
            ("あ", false),
            ("う", false),
        ];
        assert_eq!(found, expected.map(|(dir, has)| (PathBuf::from(dir), has)));

        // 選ぶまでは決まらない。選んだフォルダがなくなったら、選び直し
        assert_eq!(place(&root, None), None);
        assert_eq!(place(&root, Some("あ")), Some(root.join("あ")));
        assert_eq!(place(&root, Some("消した")), None);
        // すぐ下にメモ置き場があれば、聞かずにそこへ。選んだものがあれば、そちらが先
        create_dir_all(root.join(INBOX)).unwrap();
        assert_eq!(place(&root, None), Some(root.clone()));
        assert_eq!(place(&root, Some("い")), Some(root.join("い")));
        remove_dir_all(&root).ok();
    }
}
