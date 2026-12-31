//! プロジェクトの一覧。`概要.md` を読んで、見るべきところだけを抜き出す。
//! 書き方は、ナレッジベースのひな形（プロジェクト概要）に合わせている

use std::{
    cmp::Reverse,
    fs::{metadata, read_to_string},
    path::{Path, PathBuf},
};

use chrono::{DateTime, Local, NaiveDate};

use crate::{
    markdown::{self, Block, Document, Marker, inline},
    people::leading_date,
};

/// プロジェクト1つ分
#[derive(Debug, PartialEq)]
pub struct Project {
    /// `概要.md` の場所
    pub path: PathBuf,
    /// フォルダの名前
    pub name: String,
    /// 状態。「止めている（2026-12-08）」なら「止めている」
    pub status: String,
    /// 状態のかっこの中。「2026-12-08」
    pub status_note: String,
    pub deadline: Deadline,
    /// マイルストーンの (できた数, 全部の数)。字下げしたものは数えない
    pub milestones: (usize, usize),
    /// まだできていないマイルストーン。書いてある順
    pub next: Vec<String>,
    /// 「まだ決めていないこと」
    pub undecided: Vec<String>,
    /// 「決定事項」のうち、日付で始まるもの。日付は文から外してある
    pub decisions: Vec<(NaiveDate, String)>,
    /// フォルダの中のファイルを、最後に変えた日
    pub updated: Option<NaiveDate>,
}

#[derive(Debug, PartialEq)]
pub enum Deadline {
    Date(NaiveDate),
    /// 「未定」「なし」など、日付ではないもの
    Text(String),
}

impl Project {
    pub fn is_active(&self) -> bool {
        self.status == "進行中"
    }
}

/// ファイルの一覧から `概要.md` を探して読む。
/// 進行中のものが先。その中では、期限が近い順、期限の日付がなければ最近変えた順
pub fn load(files: &[PathBuf]) -> Vec<Project> {
    let mut projects: Vec<Project> = files
        .iter()
        .filter(|path| path.file_name().is_some_and(|name| name == "概要.md"))
        .filter_map(|path| {
            let doc = markdown::parse(&read_to_string(path).ok()?);
            let mut project = from_document(path, &doc)?;
            let dir = path.parent()?;
            project.updated = files
                .iter()
                .filter(|file| file.starts_with(dir))
                .filter_map(|file| modified(file))
                .max();
            Some(project)
        })
        .collect();
    sort(&mut projects);
    projects
}

fn modified(path: &Path) -> Option<NaiveDate> {
    let time = metadata(path).ok()?.modified().ok()?;
    Some(DateTime::<Local>::from(time).date_naive())
}

fn sort(projects: &mut [Project]) {
    projects.sort_by_key(|p| {
        let date = match p.deadline {
            Deadline::Date(date) => date,
            Deadline::Text(_) => NaiveDate::MAX,
        };
        // 進行中以外は、同じ状態のものを並べる
        let group = if p.is_active() {
            String::new()
        } else {
            format!("1{}", p.status)
        };
        (group, date, Reverse(p.updated), p.name.clone())
    });
}

/// 読んだ `概要.md` から抜き出す。`種類: プロジェクト` でなければ None（領域の概要など）
pub fn from_document(path: &Path, doc: &Document) -> Option<Project> {
    let field = |key: &str| {
        doc.frontmatter
            .iter()
            .find(|(k, _)| k == key)
            .map_or("", |(_, value)| value.as_str())
    };
    if field("種類") != "プロジェクト" {
        return None;
    }

    let (status, status_note) = split_note(field("状態"));
    let deadline = field("期限");
    let deadline = match NaiveDate::parse_and_remainder(deadline, "%Y-%m-%d") {
        Ok((date, _)) => Deadline::Date(date),
        Err(_) => Deadline::Text(split_note(deadline).0),
    };

    let mut milestones = (0, 0);
    let mut next = Vec::new();
    for (marker, text) in items(doc, "マイルストーン") {
        if let Marker::Task(done) = marker {
            milestones.1 += 1;
            if *done {
                milestones.0 += 1;
            } else if !text.is_empty() {
                next.push(text);
            }
        }
    }

    Some(Project {
        path: path.to_path_buf(),
        name: path.parent()?.file_name()?.to_string_lossy().into_owned(),
        status,
        status_note,
        deadline,
        milestones,
        next,
        // チェックがついたものは、もう決まったもの
        undecided: items(doc, "まだ決めていないこと")
            .into_iter()
            .filter(|(marker, text)| **marker != Marker::Task(true) && !text.is_empty())
            .map(|(_, text)| text)
            .collect(),
        decisions: items(doc, "決定事項")
            .into_iter()
            .filter_map(|(_, text)| {
                let date = leading_date(&text)?;
                let rest = text.trim_start().get("YYYY-MM-DD".len()..)?;
                let rest = rest.trim_start_matches(['：', ':', ' ', '　']);
                Some((date, rest.to_string()))
            })
            .collect(),
        updated: None,
    })
}

/// 「止めている（2026-12-08）」を「止めている」と「2026-12-08」に分ける
fn split_note(text: &str) -> (String, String) {
    match text.split_once(['（', '(']) {
        Some((head, note)) => (
            head.trim().to_string(),
            note.trim_end_matches(['）', ')']).trim().to_string(),
        ),
        None => (text.trim().to_string(), String::new()),
    }
}

/// 見出しの下にある、いちばん上の段の項目。次の同じ大きさの見出しまでを見る
fn items<'a>(doc: &'a Document, title: &str) -> Vec<(&'a Marker, String)> {
    let mut found = Vec::new();
    // 探している見出しの中にいるあいだ、その見出しの大きさが入る
    let mut inside = None;
    for block in &doc.blocks {
        match block {
            Block::Heading { level, text } => {
                if inside.is_none_or(|l| *level <= l) {
                    inside = text.starts_with(title).then_some(*level);
                }
            }
            Block::ListItem {
                indent: 0,
                marker,
                text,
                ..
            } if inside.is_some() => {
                found.push((marker, first_sentence(&inline(text).0).to_string()))
            }
            _ => {}
        }
    }
    found
}

/// 最初の「。」まで。一覧では、くわしい説明は省く。かっこの中の「。」では切らない
fn first_sentence(text: &str) -> &str {
    let mut depth = 0;
    for (i, c) in text.char_indices() {
        match c {
            '（' | '(' | '「' => depth += 1,
            '）' | ')' | '」' => depth -= 1,
            '。' if depth <= 0 => return &text[..i],
            _ => {}
        }
    }
    text
}

/// 期限までの日数を言葉にする。もうすぐ（2週間以内）か過ぎていれば true
pub fn days_left(date: NaiveDate, today: NaiveDate) -> (String, bool) {
    match (date - today).num_days() {
        0 => ("今日まで".to_string(), true),
        days if days < 0 => (format!("{}日過ぎた", -days), true),
        days => (format!("あと{days}日"), days <= 14),
    }
}

/// 最後に変えた日を言葉にする
pub fn days_ago(date: NaiveDate, today: NaiveDate) -> String {
    match (today - date).num_days() {
        days if days <= 0 => "今日更新".to_string(),
        days => format!("{days}日前に更新"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Option<Project> {
        let path = Path::new("10_projects/例/概要.md");
        from_document(path, &markdown::parse(text))
    }

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn 概要から抜き出す() {
        let p = read(
            "---\n種類: プロジェクト\n状態: 進行中\n期限: 2027-01-31（仮）\n---\n# 例\n\
             ## マイルストーン\n- [x] 済み\n  - [ ] 中の段\n- [ ] **次**は[[ページ]]\n### 小さい見出し\n- [ ] その次\n\
             ## まだ決めていないこと\n- 場所\n- [x] 決まった\n## 決定事項\n- 関係ない\n",
        )
        .unwrap();
        assert_eq!(p.name, "例");
        assert!(p.is_active());
        assert_eq!(p.deadline, Deadline::Date(day("2027-01-31")));
        assert_eq!(p.milestones, (1, 3));
        assert_eq!(p.next, ["次はページ", "その次"]);
        assert_eq!(p.undecided, ["場所"]);
    }

    #[test]
    fn かっこの中を分ける() {
        let p = read(
            "---\n種類: プロジェクト\n状態: 止めている（2026-12-08）\n期限: なし（育てる）\n---\n",
        )
        .unwrap();
        assert_eq!(
            (p.status.as_str(), p.status_note.as_str()),
            ("止めている", "2026-12-08")
        );
        assert_eq!(p.deadline, Deadline::Text("なし".to_string()));
    }

    #[test]
    fn プロジェクトでなければ読まない() {
        assert!(read("---\n種類: 領域\n---\n").is_none());
        assert!(read("# 見出しだけ").is_none());
    }

    #[test]
    fn 進行中を先に期限の近い順に並べる() {
        let make = |name: &str, status: &str, deadline: &str| {
            let mut p = read(&format!(
                "---\n種類: プロジェクト\n状態: {status}\n期限: {deadline}\n---\n"
            ))
            .unwrap();
            p.name = name.to_string();
            p
        };
        let mut projects = vec![
            make("止", "止めている", "2026-01-01"),
            make("未定", "進行中", "未定"),
            make("遠い", "進行中", "2027-03-31"),
            make("近い", "進行中", "2027-01-31"),
        ];
        sort(&mut projects);
        let names: Vec<&str> = projects.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["近い", "遠い", "未定", "止"]);
    }

    #[test]
    fn 最初の一文だけにする() {
        assert_eq!(first_sentence("決める。理由は長い"), "決める");
        assert_eq!(
            first_sentence("聞く（済み。返事待ち）人に。次"),
            "聞く（済み。返事待ち）人に"
        );
        assert_eq!(first_sentence("句点なし"), "句点なし");
    }

    #[test]
    fn 日数を言葉にする() {
        let today = day("2026-12-23");
        assert_eq!(days_left(today, today), ("今日まで".to_string(), true));
        assert_eq!(
            days_left(day("2026-12-20"), today),
            ("3日過ぎた".to_string(), true)
        );
        assert_eq!(
            days_left(day("2027-01-31"), today),
            ("あと39日".to_string(), false)
        );
        assert_eq!(days_ago(day("2026-12-18"), today), "5日前に更新");
    }
}
