//! チェックボックスをつけたり外したりする。
//! ファイル全体は書き直さず、`[ ]` の中の1文字だけを書き換える。
//! AIやほかのアプリが同じファイルに書いていても、ほかの行を消さないため

use std::{
    fs::{OpenOptions, read_to_string},
    io::{self, Seek, SeekFrom, Write},
    path::Path,
};

use crate::markdown::{Block, Marker, list_item};

/// at バイト目から始まる行のチェックを、done から反対に変える。
/// 画面に出したあとにファイルが変わっていて、その行が見つからなければ、何も書かずに Err を返す
pub fn toggle(path: &Path, at: usize, text: &str, done: bool) -> io::Result<()> {
    let source = read_to_string(path)?;
    let mark = mark_position(&source, at, text, done)
        .ok_or_else(|| io::Error::other("ファイルが変わっていたので、読み直しました"))?;
    let mut file = OpenOptions::new().write(true).open(path)?;
    file.seek(SeekFrom::Start(mark as u64))?;
    file.write_all(if done { b" " } else { b"x" })
}

/// `[ ]` の中の1文字の場所。行の中身が、画面に出したものと同じときだけ返す
fn mark_position(source: &str, at: usize, text: &str, done: bool) -> Option<usize> {
    // 前の行が短くなって、行の途中を指しているとき
    if at > 0 && source.as_bytes().get(at - 1) != Some(&b'\n') {
        return None;
    }
    let line = source.get(at..)?.lines().next()?;
    match list_item(line, at)? {
        Block::ListItem {
            marker: Marker::Task(now),
            text: found,
            ..
        } if now == done && found == text => Some(at + line.find('[')? + 1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse;
    use std::fs::{remove_file, write};

    #[test]
    fn 押した行の1文字だけを変える() {
        let path = std::env::temp_dir().join(format!("checkbox-test-{}.md", std::process::id()));
        // Windows の改行でも、同じ文の行が2つあっても、ほかは変えない
        let before =
            "---\na: b\n---\r\n# 見出し\r\n- [ ] 同じ\r\n  - [ ] 同じ [[リンク]]\r\n- [x] 済み";
        write(&path, before).unwrap();

        let tasks: Vec<(usize, String, bool)> = parse(before)
            .blocks
            .into_iter()
            .filter_map(|block| match block {
                Block::ListItem {
                    at,
                    marker: Marker::Task(done),
                    text,
                    ..
                } => Some((at, text, done)),
                _ => None,
            })
            .collect();
        assert_eq!(tasks.len(), 3);
        for (at, text, done) in &tasks[1..] {
            toggle(&path, *at, text, *done).unwrap();
        }
        let after = read_to_string(&path).unwrap();
        assert_eq!(
            after,
            "---\na: b\n---\r\n# 見出し\r\n- [ ] 同じ\r\n  - [x] 同じ [[リンク]]\r\n- [ ] 済み"
        );
        // もう変わっているので、同じことをもう一度頼まれても書かない
        let (at, text, done) = &tasks[1];
        assert!(toggle(&path, *at, text, *done).is_err());
        assert_eq!(read_to_string(&path).unwrap(), after);
        remove_file(&path).unwrap();
    }

    #[test]
    fn 行がずれていたら書かない() {
        assert_eq!(mark_position("- [ ] a\n", 0, "a", false), Some(3));
        assert_eq!(mark_position("足した行\n- [ ] a\n", 0, "a", false), None);
        assert_eq!(mark_position("- [ ] b\n", 0, "a", false), None);
        assert_eq!(mark_position("x- [ ] a\n", 1, "a", false), None);
        assert_eq!(mark_position("", 9, "a", false), None);
    }
}
