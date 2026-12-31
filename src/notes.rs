//! AIへの付箋。本文の気になったところに貼ったひとことを、1つのファイルにためる。
//! 末尾に足すだけで、前の中身は変えない（ひとことメモの memo.rs も同じ）

use std::{
    fs::{OpenOptions, read_to_string},
    io::{self, Write},
    path::{Path, PathBuf},
};

use crate::markdown::{Block, Marker};

const FILE_NAME: &str = "AIへの付箋.md";
/// 2026-12-23まで使っていた名前。この名前のファイルがあれば、名前を変えるまで、そのまま使う
const OLD_NAME: &str = "AIへの付せん.md";
/// とりあえずのメモ置き場。ここがあれば、付箋もここに置く
pub const INBOX: &str = "00_inbox";
/// 外に出さないフォルダ。この中のページへの付箋は、選んだ文ごと外に出てしまわないように、この中に置く
const PRIVATE: &str = "01-private";
/// 書き写す文の長さの上限（文字数）。場所が分かれば十分なので、長いものは途中で切る
const QUOTE_MAX: usize = 300;

const HEADER: &str = "# AIへの付箋\n\n\
    <!-- アプリで貼った付箋がたまる場所。AIが拾って、終わったものにチェックをつける -->\n\n";

/// 付箋を書くファイルと、リンクを書くときの起点になるフォルダ
#[derive(Debug, PartialEq)]
struct Place {
    file: PathBuf,
    base: PathBuf,
}

/// そのフォルダの、付箋のファイル。2つに分かれないように、前の名前のものしかなければ、それを使う
fn file_in(dir: &Path) -> PathBuf {
    let (new, old) = (dir.join(FILE_NAME), dir.join(OLD_NAME));
    if !new.exists() && old.exists() {
        old
    } else {
        new
    }
}

/// そのページの付箋を、どこに書くか
fn place(page: &Path, root: &Path) -> Place {
    // 外に出さないフォルダの中なら、開いているフォルダがどこでも、その中に置く
    let private = page
        .ancestors()
        .skip(1)
        .filter(|dir| dir.file_name().is_some_and(|name| name == PRIVATE))
        .last();
    if let Some(dir) = private {
        return Place {
            file: file_in(dir),
            base: dir.parent().unwrap_or(dir).to_path_buf(),
        };
    }
    // ページから上にたどって、メモ置き場のあるフォルダを探す。開いているフォルダより上は見ない
    let base = page
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .find(|dir| dir.join(INBOX).is_dir());
    match base {
        Some(base) => Place {
            file: file_in(&base.join(INBOX)),
            base: base.to_path_buf(),
        },
        None => Place {
            file: file_in(root),
            base: root.to_path_buf(),
        },
    }
}

/// 付箋1枚分の文字。
/// ```text
/// - [ ] ひとこと（[[フォルダ/ページ]]、2026-12-23 14:05）
///   > 選んだ文
/// ```
fn format_note(link: &str, quote: &str, comment: &str, time: &str) -> String {
    let comment = comment.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut note = format!("- [ ] {comment}（[[{link}]]、{time}）\n");
    let mut short: String = quote.chars().take(QUOTE_MAX).collect();
    if short.len() < quote.len() {
        short.push('…');
    }
    for line in short.lines().filter(|line| !line.trim().is_empty()) {
        note.push_str("  > ");
        note.push_str(line.trim_end());
        note.push('\n');
    }
    note
}

/// 付箋を1枚足す
pub fn add(page: &Path, root: &Path, quote: &str, comment: &str, time: &str) -> io::Result<()> {
    let Place { file, base } = place(page, root);
    let link = page
        .strip_prefix(&base)
        .unwrap_or(page)
        .with_extension("")
        .to_string_lossy()
        .replace('\\', "/");

    append(&file, HEADER, &format_note(&link, quote, comment, time))
}

/// ファイルの末尾に足す。まだないか空なら、先に header を書く
pub fn append(file: &Path, header: &str, added: &str) -> io::Result<()> {
    let mut text = match read_to_string(file) {
        // 最後が改行で終わっていなければ、前の行につながらないようにする
        Ok(old) if !old.is_empty() && !old.ends_with('\n') => "\n".to_string(),
        Ok(old) if !old.is_empty() => String::new(),
        Ok(_) => header.to_string(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => header.to_string(),
        Err(e) => return Err(e),
    };
    text.push_str(added);
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?
        .write_all(text.as_bytes())
}

/// 左の一覧に出す、付箋のファイル
pub struct NoteFile {
    pub path: PathBuf,
    pub is_private: bool,
    /// まだ拾われていない数
    pub open: usize,
}

/// ファイルの一覧から、付箋のファイルを探す
pub fn load(files: &[PathBuf]) -> Vec<NoteFile> {
    files
        .iter()
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name == FILE_NAME || name == OLD_NAME)
        })
        .filter_map(|path| {
            let text = read_to_string(path).ok()?;
            Some(NoteFile {
                path: path.clone(),
                is_private: path.components().any(|c| c.as_os_str() == PRIVATE),
                open: count_open(&text),
            })
        })
        .collect()
}

/// 付箋のファイルから、外した（チェックのついた）ものを引用ごと除く。残ったものと、除いた枚数を返す。
/// kept は、この画面で外したばかりの行。押し間違えても戻せるように残す
pub fn without_done<'a>(blocks: &'a [Block], kept: &[usize]) -> (Vec<&'a Block>, usize) {
    let mut hidden = 0;
    let mut hiding = false;
    let shown = blocks
        .iter()
        .filter(|block| {
            match block {
                Block::ListItem {
                    at,
                    indent: 0,
                    marker,
                    ..
                } => {
                    hiding = *marker == Marker::Task(true) && !kept.contains(at);
                    hidden += usize::from(hiding);
                }
                Block::Heading { .. } => hiding = false,
                // 引用など、付箋の下に書いてあるものは、付箋と一緒にする
                _ => {}
            }
            !hiding
        })
        .collect();
    (shown, hidden)
}

fn count_open(text: &str) -> usize {
    text.lines().filter(|l| l.starts_with("- [ ] ")).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, remove_dir_all, write};

    /// 試すためのフォルダを作り、終わったら消す
    struct Sample(PathBuf);
    impl Sample {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("notes-{name}-{}", std::process::id()));
            let _ = remove_dir_all(&dir);
            create_dir_all(dir.join("kb/00_inbox")).unwrap();
            create_dir_all(dir.join("kb/01-private/日誌")).unwrap();
            create_dir_all(dir.join("other")).unwrap();
            Sample(dir)
        }
    }
    impl Drop for Sample {
        fn drop(&mut self) {
            let _ = remove_dir_all(&self.0);
        }
    }

    #[test]
    fn 置き場所を決める() {
        let sample = Sample::new("place");
        let root = &sample.0;
        let kb = root.join("kb");
        let file = |page: &str, root: &Path| place(&sample.0.join(page), root).file;

        let inbox = kb.join("00_inbox").join(FILE_NAME);
        assert_eq!(file("kb/a/b.md", root), inbox);
        assert_eq!(file("kb/a/b.md", &kb), inbox);
        // メモ置き場がなければ、開いているフォルダの直下
        assert_eq!(file("other/a.md", root), root.join(FILE_NAME));

        // 外に出さないフォルダの中は、どこを開いていても、その中
        let private = kb.join("01-private");
        for opened in [root, &kb, &private, &private.join("日誌")] {
            assert_eq!(
                file("kb/01-private/日誌/x.md", opened),
                private.join(FILE_NAME)
            );
        }
    }

    #[test]
    fn 前の名前のファイルがあれば続けて使う() {
        let sample = Sample::new("old");
        let page = sample.0.join("kb/a.md");
        let old = sample.0.join("kb/00_inbox").join(OLD_NAME);
        write(&old, "- [ ] 前の\n").unwrap();
        assert_eq!(place(&page, &sample.0).file, old);
        assert_eq!(load(&[old.clone()]).len(), 1);
        // 新しい名前に変えたら、そちらを使う
        let new = old.with_file_name(FILE_NAME);
        std::fs::rename(&old, &new).unwrap();
        assert_eq!(place(&page, &sample.0).file, new);
    }

    #[test]
    fn 付箋の形() {
        assert_eq!(
            format_note(
                "a/概要",
                "1行目\n\n2行目",
                " ここ\n古い ",
                "2026-12-23 14:05"
            ),
            "- [ ] ここ 古い（[[a/概要]]、2026-12-23 14:05）\n  > 1行目\n  > 2行目\n"
        );
        // ページ全体への付箋は、引用なし
        assert_eq!(
            format_note("a", "", "足して", "t"),
            "- [ ] 足して（[[a]]、t）\n"
        );
        let long = format_note("a", &"あ".repeat(500), "x", "t");
        assert_eq!(long.matches('あ').count(), QUOTE_MAX);
        assert!(long.ends_with("…\n"));
    }

    #[test]
    fn 末尾に足していく() {
        let sample = Sample::new("add");
        let root = &sample.0;
        let page = root.join("kb/a/b.md");
        let file = root.join("kb/00_inbox").join(FILE_NAME);
        add(&page, root, "文", "1枚目", "t").unwrap();
        // だれかが手で直して、最後の改行がなくなっていても
        let edited = read_to_string(&file).unwrap().trim_end().to_string();
        write(&file, &edited).unwrap();
        add(&page, root, "", "2枚目", "t").unwrap();

        let text = read_to_string(&file).unwrap();
        assert_eq!(
            text,
            format!("{HEADER}- [ ] 1枚目（[[a/b]]、t）\n  > 文\n- [ ] 2枚目（[[a/b]]、t）\n")
        );
        assert_eq!(count_open(&text), 2);
        assert_eq!(count_open(&text.replacen("[ ]", "[x]", 1)), 1);
    }

    #[test]
    fn 外した付箋は引用ごと隠す() {
        let text = "- [x] 済み（[[a]]、時刻）\n  > 引用1\n- [ ] まだ（[[b]]、時刻）\n  > 引用2\n- [x] 今外した\n  > 引用3\n";
        let doc = crate::markdown::parse(text);
        let just_now = text.find("- [x] 今").unwrap();
        let (shown, hidden) = without_done(&doc.blocks, &[just_now]);
        assert_eq!((shown.len(), hidden), (4, 1));
        let (shown, hidden) = without_done(&doc.blocks, &[]);
        assert_eq!((shown.len(), hidden), (2, 2));
    }
}
