//! ひとことメモ。思いついたことを、メモ置き場の1つのファイルの末尾に足す。
//! どのページの話かは書かない（ページへのひとことは、付箋にする）

use std::{
    io,
    path::{Path, PathBuf},
};

use crate::notes::{INBOX, append};

const FILE_NAME: &str = "メモ.md";
const HEADER: &str = "# メモ\n\n";

/// メモを書くファイル。メモ置き場がなければ、開いているフォルダのすぐ下
pub fn file(root: &Path) -> PathBuf {
    let inbox = root.join(INBOX);
    if inbox.is_dir() {
        inbox.join(FILE_NAME)
    } else {
        root.join(FILE_NAME)
    }
}

/// メモを1つ足す。改行や続いた空白は、1つの空白にまとめる
pub fn add(root: &Path, text: &str, time: &str) -> io::Result<()> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    append(&file(root), HEADER, &format!("- {time} {text}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, read_to_string, remove_dir_all, write};

    #[test]
    fn メモ置き場のファイルの末尾に足す() {
        let root = std::env::temp_dir().join(format!("kb-reader-memo-{}", std::process::id()));
        create_dir_all(&root).unwrap();
        assert_eq!(file(&root), root.join("メモ.md"));

        create_dir_all(root.join(INBOX)).unwrap();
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
}
