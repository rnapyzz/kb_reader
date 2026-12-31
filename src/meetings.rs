//! 議事録の一覧と、1回分の要点。
//!
//! 先頭に `種類: 議事録` と書いたファイルを、名前や場所に関係なく見つける。
//! 書き起こしや要約から、AIに決まった見出しでまとめてもらう前提で、
//! 「決まったこと」「宿題」「まだ決めていないこと」を抜き出す

use std::{
    cmp::Reverse,
    fs::read_to_string,
    path::{Path, PathBuf},
};

use chrono::NaiveDate;

use crate::{
    markdown::{self, Block, Document, Marker, inline},
    people::{leading_date, open_items, section, written_items},
    search::normalize,
};

const DECIDED: &str = "決まったこと";
const HOMEWORK: &str = "宿題";
const UNDECIDED: &str = "まだ決めていないこと";

/// 会議1回分
#[derive(PartialEq)]
pub struct Minutes {
    pub path: PathBuf,
    /// 会議の名前。`会議:` がなければ、ファイルの名前
    pub title: String,
    pub date: Option<NaiveDate>,
    pub people: Vec<String>,
    /// もとの書き起こしの名前。`[[ ]]` は外してある
    pub source: Option<String>,
    /// `プロジェクト:` に書いてあること。書いていなければ空
    pub project: String,
    doc: Document,
    /// 絞り込みで見る文字。会議の名前、日付、出た人、決まったこと
    key: String,
}

/// ファイルの一覧から、議事録を探して読む。新しい順で、日付のないものは最後
pub fn load(files: &[PathBuf]) -> Vec<Minutes> {
    let mut list: Vec<Minutes> = files
        .iter()
        .filter_map(|path| {
            let text = read_to_string(path).ok()?;
            // 長い書き起こしまで全部読み解かなくて済むように、先に見分ける
            if !text.starts_with("---") || !text.contains("議事録") {
                return None;
            }
            Minutes::new(path, markdown::parse(&text))
        })
        .collect();
    list.sort_by_cached_key(|m| (Reverse(m.date), m.title.clone()));
    list
}

impl Minutes {
    pub fn new(path: &Path, doc: Document) -> Option<Self> {
        let field = |key: &str| {
            let (_, value) = doc.frontmatter.iter().find(|(k, _)| k == key)?;
            let value = value.trim().trim_matches('"').trim();
            (!value.is_empty()).then(|| value.to_string())
        };
        if field("種類")? != "議事録" {
            return None;
        }
        // 見本の文字が残っているものは、ひな形なので出さない
        if field("日付").is_some_and(|text| text.starts_with("YYYY")) {
            return None;
        }
        let name = path.file_stem()?.to_string_lossy().into_owned();
        let date = field("日付")
            .and_then(|text| leading_date(&text))
            .or_else(|| leading_date(&name));
        let people = field("出た人").unwrap_or_default();
        let people: Vec<String> = people
            .trim_matches(['[', ']'])
            .split(['、', ',', '，'])
            .map(|name| name.trim().trim_matches('"').to_string())
            .filter(|name| !name.is_empty())
            .collect();
        let source = field("元").map(|text| {
            let text = text.trim_start_matches("[[").trim_end_matches("]]");
            // `[[ページ|見せる名前]]` の見せる名前は外す
            text.split('|').next().unwrap_or(text).trim().to_string()
        });
        let mut minutes = Minutes {
            path: path.to_path_buf(),
            title: field("会議").unwrap_or(name),
            date,
            people,
            source: source.filter(|text| !text.is_empty()),
            project: field("プロジェクト").unwrap_or_default(),
            doc,
            key: String::new(),
        };
        let date = date.map(|d| d.format("%Y-%m-%d %-m/%-d").to_string());
        minutes.key = normalize(&format!(
            "{} {} {} {}",
            minutes.title,
            date.unwrap_or_default(),
            minutes.people.join(" "),
            minutes.decisions().join(" "),
        ));
        Some(minutes)
    }

    /// 空白で区切ったことばが、全部ふくまれているか
    pub fn matches(&self, query: &str) -> bool {
        normalize(query)
            .split_whitespace()
            .all(|word| self.key.contains(word))
    }

    /// 本文の全部
    pub fn blocks(&self) -> &[Block] {
        &self.doc.blocks
    }

    pub fn decided(&self) -> Vec<&Block> {
        written_items(section(&self.doc, DECIDED))
    }

    /// 宿題。記録なので、終わったものも出す
    pub fn homework(&self) -> Vec<&Block> {
        written_items(section(&self.doc, HOMEWORK))
    }

    /// 終わっていない宿題と、keep の行
    pub fn open_homework(&self, keep: &[usize]) -> Vec<&Block> {
        open_items(section(&self.doc, HOMEWORK), keep)
    }

    pub fn undecided(&self) -> Vec<&Block> {
        written_items(section(&self.doc, UNDECIDED))
    }

    /// 決まったことを、1つずつの文にする。一覧に出す
    pub fn decisions(&self) -> Vec<String> {
        self.decided()
            .into_iter()
            .filter_map(|block| match block {
                Block::ListItem {
                    indent: 0, text, ..
                } => Some(inline(text).0),
                Block::Paragraph(lines) => Some(inline(&lines.join(" ")).0),
                _ => None,
            })
            .collect()
    }

    /// 最初の `##` より前に書いてあること
    pub fn lead(&self) -> Vec<&Block> {
        self.doc
            .blocks
            .iter()
            .filter(|block| !matches!(block, Block::Heading { level: 1, .. }))
            .take_while(|block| !matches!(block, Block::Heading { level: 2, .. }))
            .collect()
    }

    /// 要点の3つのほかのところ。書いてある順で、知らない見出しもそのまま入る
    pub fn talk(&self) -> Vec<&Block> {
        let mut inside = false;
        self.doc
            .blocks
            .iter()
            .filter(|block| {
                if let Block::Heading { level: 2, text } = block {
                    inside = ![DECIDED, HOMEWORK, UNDECIDED]
                        .iter()
                        .any(|title| text.starts_with(title));
                }
                inside && !matches!(block, Block::Heading { level: 1, .. })
            })
            .collect()
    }

    /// 自分の宿題か。だれのか書いていないものは、落とさないように自分の分にする
    pub fn is_mine(&self, text: &str) -> bool {
        let Some((who, _)) = text.split_once(['：', ':']) else {
            return true;
        };
        let who = who.trim();
        let bare = |name: &str| name.trim_end_matches("さん").to_string();
        let is_other = who == "相手"
            || who.ends_with("さん")
            || self.people.iter().any(|name| bare(name) == bare(who));
        who == "自分" || !is_other
    }
}

/// 終わっていない宿題の数
pub fn count_open(minutes: &Minutes) -> usize {
    minutes
        .open_homework(&[])
        .iter()
        .filter(|block| {
            matches!(
                block,
                Block::ListItem {
                    indent: 0,
                    marker: Marker::Task(false),
                    ..
                }
            )
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "---\n種類: 議事録\n日付: 2026-12-22（火）\n会議: 月次定例\n出た人: 青木さん、石川\n元: \"[[書き起こし|元]]\"\n---\n\
        # 月次定例\nひとこと\n## 決まったこと\n- **1月**から試す\n  - 理由\n- 二つ目\n\
        ## 宿題\n- [ ] 自分：頼む（12/25まで）\n- [x] 石川：出す\n- [ ]\n- [ ] 青木さん：調べる\n\
        ## まだ決めていないこと\n- 担当\n## 話したこと\n### 前半\n長い話\n## 補足\nあれこれ\n";

    fn minutes(name: &str, text: &str) -> Option<Minutes> {
        Minutes::new(Path::new(name), markdown::parse(text))
    }

    #[test]
    fn 先頭の項目を読む() {
        let m = minutes("a/x.md", TEXT).unwrap();
        assert_eq!(m.title, "月次定例");
        assert_eq!(m.date, "2026-12-22".parse().ok());
        assert_eq!(m.people, ["青木さん", "石川"]);
        assert_eq!(m.source.as_deref(), Some("書き起こし"));
        let template = "---\n種類: 議事録\n日付: YYYY-MM-DD\n---\n";
        assert!(minutes("a/ひな形.md", template).is_none());
        assert!(minutes("a/x.md", "---\n種類: メモ\n---\n議事録").is_none());
    }

    #[test]
    fn 足りない項目はファイルの名前で補う() {
        let m = minutes(
            "a/2026-12-01_打ち合わせ.md",
            "---\n種類: 議事録\n元:\n---\n",
        )
        .unwrap();
        assert_eq!(m.title, "2026-12-01_打ち合わせ");
        assert_eq!(m.date, "2026-12-01".parse().ok());
        assert!(m.people.is_empty() && m.source.is_none());
    }

    #[test]
    fn 要点とほかの話を分ける() {
        let m = minutes("a/x.md", TEXT).unwrap();
        assert_eq!(m.decisions(), ["1月から試す", "二つ目"]);
        assert_eq!(m.lead().len(), 1);
        // 空の宿題は出さない。終わったものは出す
        assert_eq!(m.homework().len(), 3);
        assert_eq!(count_open(&m), 2);
        assert_eq!(m.undecided().len(), 1);
        // 話したことの見出し、前半、長い話、補足、あれこれ
        assert_eq!(m.talk().len(), 5);
    }

    #[test]
    fn 名前と人と決まったことで絞り込む() {
        let m = minutes("a/x.md", TEXT).unwrap();
        assert!(m.matches(""));
        assert!(m.matches("定例 青木"));
        assert!(m.matches("１２/22"));
        assert!(m.matches("試す"));
        assert!(!m.matches("定例 上田"));
    }

    #[test]
    fn 自分の宿題を見分ける() {
        let m = minutes("a/x.md", TEXT).unwrap();
        assert!(m.is_mine("自分：頼む"));
        assert!(m.is_mine("だれのか不明"));
        assert!(m.is_mine("資料：まとめる"));
        assert!(!m.is_mine("石川さん：出す"));
        assert!(!m.is_mine("青木: 出す"));
        assert!(!m.is_mine("上田さん：出す"));
    }
}
