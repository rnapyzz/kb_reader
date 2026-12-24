//! メンバーの一覧と、1on1の前に見るところ。
//!
//! 1人1フォルダで、中に2つのファイルを置く。
//! - `プロフィール.md`（`種類: メンバー`）：その人のこと。経歴、強み、目標、ふだんの会話など
//! - `1on1.md`：次に話すこと、約束したこと、1on1の記録
//!
//! 名前は、フォルダの名前を使う

use std::{
    cmp::Reverse,
    fs::read_to_string,
    path::{Path, PathBuf},
};

use chrono::NaiveDate;

use crate::{
    markdown::{self, Block, Document, Marker, inline},
    search::normalize,
};

const PROFILE: &str = "プロフィール.md";
const RECORD: &str = "1on1.md";
/// 前回の1on1から、これだけ日があいたら目立たせる
const LONG_AGO: i64 = 21;

/// 1人分
#[derive(PartialEq)]
pub struct Person {
    pub name: String,
    pub role: String,
    /// `プロフィール.md` の場所。人を見分けるのにも使う
    pub path: PathBuf,
    pub profile: Document,
    /// `1on1.md` の場所と中身。まだなければ None
    pub record: Option<(PathBuf, Document)>,
}

/// 1on1の1回分
pub struct Meeting<'a> {
    pub date: NaiveDate,
    pub blocks: Vec<&'a Block>,
}

/// 目標1つ分
pub struct Goal<'a> {
    pub name: &'a str,
    pub deadline: Option<NaiveDate>,
    /// チェックの (できた数, 全部の数)。字下げしたものは数えない
    pub steps: (usize, usize),
    /// 期限の行を除いた中身
    pub blocks: Vec<&'a Block>,
}

/// ファイルの一覧から、メンバーを探して読む。前回の1on1から長くあいた人が先
pub fn load(files: &[PathBuf], today: NaiveDate) -> Vec<Person> {
    let read = |path: &Path| Some(markdown::parse(&read_to_string(path).ok()?));
    let mut people: Vec<Person> = files
        .iter()
        .filter(|path| path.file_name().is_some_and(|name| name == PROFILE))
        .filter_map(|path| {
            let record = path.with_file_name(RECORD);
            let record = read(&record).map(|doc| (record, doc));
            Person::new(path, read(path)?, record)
        })
        .collect();
    // まだ1回もしていない人（None）は、いちばん先になる
    people.sort_by_cached_key(|p| (p.last(today), p.name.clone()));
    people
}

/// その人の名前が出てくるページ。本人のフォルダの中は除く。「さん」がなくても見つける
pub fn mentions(person: &Person, files: &[PathBuf]) -> Vec<PathBuf> {
    let name = normalize(person.name.trim_end_matches("さん"));
    let own = person.path.parent();
    if name.trim().is_empty() {
        return Vec::new();
    }
    files
        .iter()
        .filter(|path| own.is_none_or(|dir| !path.starts_with(dir)))
        .filter(|path| read_to_string(path).is_ok_and(|text| normalize(&text).contains(&name)))
        .cloned()
        .collect()
}

impl Person {
    fn new(path: &Path, profile: Document, record: Option<(PathBuf, Document)>) -> Option<Self> {
        let field = |key: &str| {
            profile
                .frontmatter
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, value)| value.clone())
        };
        if field("種類")? != "メンバー" {
            return None;
        }
        Some(Person {
            name: path.parent()?.file_name()?.to_string_lossy().into_owned(),
            role: field("役割").unwrap_or_default(),
            path: path.to_path_buf(),
            profile,
            record,
        })
    }

    fn record_section(&self, title: &str) -> Vec<&Block> {
        self.record
            .as_ref()
            .map_or(Vec::new(), |(_, doc)| section(doc, title))
    }

    /// 次に話すこと。チェックのついていないものと、keep の行だけ。
    /// keep は、今この画面でチェックをつけた行。押してすぐ消えると、間違えたときに戻せないので残す
    pub fn topics(&self, keep: &[usize]) -> Vec<&Block> {
        open_items(self.record_section("次に話すこと"), keep)
    }

    /// 約束したこと。チェックのついていないものと、keep の行だけ
    pub fn promises(&self, keep: &[usize]) -> Vec<&Block> {
        open_items(self.record_section("約束したこと"), keep)
    }

    /// 今日までにした1on1。新しい順。先の日付（準備で書いたもの）は入れない
    pub fn meetings(&self, today: NaiveDate) -> Vec<Meeting<'_>> {
        let mut meetings: Vec<Meeting> = split(self.record_section("記録"))
            .1
            .into_iter()
            .filter_map(|(title, blocks)| {
                let date = leading_date(title)?;
                Some(Meeting { date, blocks })
            })
            .filter(|meeting| meeting.date <= today)
            .collect();
        meetings.sort_by_key(|meeting| Reverse(meeting.date));
        meetings
    }

    /// 前回の1on1の日
    pub fn last(&self, today: NaiveDate) -> Option<NaiveDate> {
        self.meetings(today).first().map(|meeting| meeting.date)
    }

    /// しばらく1on1をしていないか。まだ1回もしていない人も入る
    pub fn is_quiet(&self, today: NaiveDate) -> bool {
        self.last(today)
            .is_none_or(|last| (today - last).num_days() >= LONG_AGO)
    }

    /// 前回の1on1の日からあとに、1on1の外で話したこと
    pub fn talks_since(&self, last: Option<NaiveDate>) -> Vec<&Block> {
        keep_items(section(&self.profile, "会話のメモ"), |_, _, text| {
            leading_date(text).is_some_and(|date| last.is_none_or(|last| date >= last))
        })
    }

    pub fn goals(&self) -> Vec<Goal<'_>> {
        split(section(&self.profile, "目標"))
            .1
            .into_iter()
            .map(|(name, blocks)| Goal::new(name, blocks))
            .collect()
    }

    /// 目標のうち、`### 目標の名前` より前に書いてあるもの
    pub fn goals_lead(&self) -> Vec<&Block> {
        split(section(&self.profile, "目標")).0
    }

    /// プロフィールの、目標のほかのところ。書いてある順。
    /// 知らない見出しもそのまま出すので、項目は自由に足せる
    pub fn about(&self) -> Vec<&Block> {
        let mut in_goals = false;
        self.profile
            .blocks
            .iter()
            .filter(|block| {
                if let Block::Heading { level, text } = block {
                    if *level <= 2 {
                        in_goals = *level == 2 && text.starts_with("目標");
                    }
                    // いちばん上の見出しは名前なので、画面の上に出すものと重なる
                    if *level == 1 {
                        return false;
                    }
                }
                !in_goals
            })
            .collect()
    }
}

impl<'a> Goal<'a> {
    fn new(name: &'a str, mut blocks: Vec<&'a Block>) -> Self {
        let mut deadline = None;
        let mut steps = (0, 0);
        blocks.retain(|block| {
            let Block::ListItem {
                indent: 0,
                marker,
                text,
                ..
            } = block
            else {
                return true;
            };
            if let Marker::Task(done) = marker {
                steps.1 += 1;
                steps.0 += usize::from(*done);
            }
            let date = text
                .strip_prefix("期限")
                .map(|rest| rest.trim_start_matches(['：', ':', ' ']))
                .and_then(leading_date);
            // 日付として読めない期限（「未定」など）は、中身に残す
            deadline = deadline.or(date);
            date.is_none()
        });
        Goal {
            name,
            deadline,
            steps,
            blocks,
        }
    }
}

/// `2026-12-16（水）` のように、日付で始まる文から日付を読む
pub fn leading_date(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_and_remainder(text.trim_start(), "%Y-%m-%d")
        .ok()
        .map(|(date, _)| date)
}

/// `## 見出し` の下の中身。次の `##` か `#` まで
pub fn section<'a>(doc: &'a Document, title: &str) -> Vec<&'a Block> {
    let mut inside = false;
    let mut found = Vec::new();
    for block in &doc.blocks {
        match block {
            Block::Heading { level, text } if *level <= 2 => {
                inside = *level == 2 && text.starts_with(title)
            }
            _ if inside => found.push(block),
            _ => {}
        }
    }
    found
}

/// `### 小さい見出し` で分ける。最初の見出しより前のものと、(見出し, 中身) の並び
#[allow(clippy::type_complexity)]
fn split<'a>(blocks: Vec<&'a Block>) -> (Vec<&'a Block>, Vec<(&'a str, Vec<&'a Block>)>) {
    let mut lead = Vec::new();
    let mut groups: Vec<(&str, Vec<&Block>)> = Vec::new();
    for block in blocks {
        match (block, groups.last_mut()) {
            (Block::Heading { level: 3, text }, _) => groups.push((text, Vec::new())),
            (_, Some((_, group))) => group.push(block),
            (_, None) => lead.push(block),
        }
    }
    (lead, groups)
}

/// いちばん上の段の項目のうち、keep が true のものだけを残す。
/// 字下げしたものは、上の項目と一緒に残すか消すかする
fn keep_items<'a>(
    blocks: Vec<&'a Block>,
    keep: impl Fn(usize, &Marker, &str) -> bool,
) -> Vec<&'a Block> {
    let mut keeping = true;
    blocks
        .into_iter()
        .filter(|block| {
            keeping = match block {
                Block::ListItem {
                    at,
                    indent: 0,
                    marker,
                    text,
                } => keep(*at, marker, text),
                Block::ListItem { .. } => keeping,
                _ => true,
            };
            keeping
        })
        .collect()
}

/// チェックがついたものと、ひな形のままの空の項目を除く
pub fn open_items<'a>(blocks: Vec<&'a Block>, kept: &[usize]) -> Vec<&'a Block> {
    keep_items(written_items(blocks), |at, marker, _| {
        *marker != Marker::Task(true) || kept.contains(&at)
    })
}

/// ひな形のままの空の項目を除く
pub fn written_items(blocks: Vec<&Block>) -> Vec<&Block> {
    keep_items(blocks, |_, _, text| {
        !matches!(text, "" | "自分：" | "相手：")
    })
}

/// いちばん上の段の項目の数
pub fn count_items(blocks: &[&Block]) -> usize {
    blocks
        .iter()
        .filter(|block| matches!(block, Block::ListItem { indent: 0, .. }))
        .count()
}

/// 一覧に1行で出すための、最初の文
pub fn first_line(blocks: &[&Block]) -> String {
    blocks
        .iter()
        .find_map(|block| match block {
            Block::ListItem { text, .. } => Some(inline(text).0),
            Block::Paragraph(lines) => lines.first().map(|line| inline(line).0),
            _ => None,
        })
        .unwrap_or_default()
}

/// 前回からの日数を言葉にする
pub fn days_since(date: NaiveDate, today: NaiveDate) -> String {
    match (today - date).num_days() {
        0 => "今日".to_string(),
        days => format!("{days}日前"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROFILE_TEXT: &str = "---\n種類: メンバー\n役割: 担当\n---\n# 見本\n\
        ## 経歴\n- 前は営業\n\
        ## 目標\n上期の分\n### 締めを早くする\n- 期限：2027-03-31（仮）\n- [x] 調べる\n  - [ ] 中の段\n- [ ] 試す\n- 気になる点\n\
        ### 期限なし\n- 期限：未定\n\
        ## 会話のメモ\n- 2026-12-18 立ち話\n  - 続き\n- 2026-12-01 ランチ\n- 日付なし\n\
        ## 自由な見出し\n中身\n";
    const RECORD_TEXT: &str = "# 1on1\n\
        ## 次に話すこと\n- [ ] 来期\n  - 希望を聞く\n- [x] 済み\n  - 済みの続き\n- [ ]\n\
        ## 約束したこと\n- [ ] 自分：聞いておく\n- [ ] 相手：\n- [x] 相手：出す\n\
        ## 記録\n### 2026-12-02\n- 前の前\n### 2026-12-16（水）\n- **順調**\n### 2026-12-30\n- 準備\n### メモ\n- 日付ではない\n";

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn sample() -> Person {
        let path = Path::new("メンバー/見本さん/プロフィール.md");
        let record = (path.with_file_name(RECORD), markdown::parse(RECORD_TEXT));
        Person::new(path, markdown::parse(PROFILE_TEXT), Some(record)).unwrap()
    }

    fn texts(blocks: &[&Block]) -> Vec<String> {
        blocks
            .iter()
            .map(|block| match block {
                Block::ListItem { text, .. } | Block::Heading { text, .. } => text.clone(),
                Block::Paragraph(lines) => lines.join("\n"),
                _ => String::new(),
            })
            .collect()
    }

    #[test]
    fn メンバーだけを読む() {
        let p = sample();
        assert_eq!((p.name.as_str(), p.role.as_str()), ("見本さん", "担当"));
        let other = markdown::parse("---\n種類: 領域\n---\n");
        assert!(Person::new(Path::new("a/b/プロフィール.md"), other, None).is_none());
    }

    #[test]
    fn 終わっていないものだけを出す() {
        let p = sample();
        assert_eq!(texts(&p.topics(&[])), ["来期", "希望を聞く"]);
        assert_eq!(count_items(&p.topics(&[])), 1);
        assert_eq!(texts(&p.promises(&[])), ["自分：聞いておく"]);
        // 今つけたばかりのものは、まだ出しておく
        let done = RECORD_TEXT.find("- [x] 相手").unwrap();
        assert_eq!(
            texts(&p.promises(&[done])),
            ["自分：聞いておく", "相手：出す"]
        );
    }

    #[test]
    fn 今日までの1on1を新しい順に出す() {
        let p = sample();
        let today = day("2026-12-23");
        let meetings = p.meetings(today);
        let dates: Vec<NaiveDate> = meetings.iter().map(|m| m.date).collect();
        assert_eq!(dates, [day("2026-12-16"), day("2026-12-02")]);
        assert_eq!(first_line(&meetings[0].blocks), "順調");
        assert_eq!(p.last(today), Some(day("2026-12-16")));
        assert_eq!(days_since(day("2026-12-16"), today), "7日前");
        assert_eq!(days_since(today, today), "今日");
    }

    #[test]
    fn 前回のあとに話したことを出す() {
        let p = sample();
        let since = p.talks_since(Some(day("2026-12-16")));
        assert_eq!(texts(&since), ["2026-12-18 立ち話", "続き"]);
        assert_eq!(count_items(&p.talks_since(None)), 2);
    }

    #[test]
    fn 目標の期限と進みを読む() {
        let p = sample();
        let goals = p.goals();
        assert_eq!(goals.len(), 2);
        assert_eq!(goals[0].name, "締めを早くする");
        assert_eq!(goals[0].deadline, Some(day("2027-03-31")));
        assert_eq!(goals[0].steps, (1, 2));
        assert_eq!(goals[0].blocks.len(), 4);
        assert_eq!(goals[1].deadline, None);
        assert_eq!(texts(&goals[1].blocks), ["期限：未定"]);
        assert_eq!(texts(&p.goals_lead()), ["上期の分"]);
    }

    #[test]
    fn 目標のほかは書いてある順に全部出す() {
        let p = sample();
        let about = texts(&p.about());
        assert_eq!(about[..2], ["経歴", "前は営業"]);
        assert_eq!(about[about.len() - 2..], ["自由な見出し", "中身"]);
        assert!(!about.contains(&"締めを早くする".to_string()));
    }

    #[test]
    fn 記録がなくても読める() {
        let mut p = sample();
        p.record = None;
        assert!(p.topics(&[]).is_empty());
        assert_eq!(p.last(day("2026-12-23")), None);
    }
}
