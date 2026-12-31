//! 記録のカレンダー。プロジェクト、メンバー、議事録に書いてある日付を集めて、日ごとに並べる。
//! 予定表ではないので、書いてあるもの以外は出さない

use std::{
    cmp::Reverse,
    path::{Path, PathBuf},
};

use chrono::{Datelike, Days, Months, NaiveDate};

use crate::{
    markdown::{Block, inline},
    meetings::Minutes,
    people::{Person, first_line},
    projects::{Deadline, Project},
    search::normalize,
    today::{Source, promise},
};

/// 日付の種類。1つずつ隠せる。同じ日の中では、この順に並ぶ
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Deadline,
    Promise,
    OneOnOne,
    Meeting,
    Decision,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Deadline,
        Kind::Promise,
        Kind::OneOnOne,
        Kind::Meeting,
        Kind::Decision,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Deadline => "期限",
            Kind::Promise => "約束",
            Kind::OneOnOne => "1on1",
            Kind::Meeting => "議事録",
            Kind::Decision => "決定",
        }
    }

    /// 設定ファイルに書く名前。変えると、前の設定が効かなくなる
    pub fn id(self) -> &'static str {
        match self {
            Kind::Deadline => "deadline",
            Kind::Promise => "promise",
            Kind::OneOnOne => "1on1",
            Kind::Meeting => "meeting",
            Kind::Decision => "decision",
        }
    }
}

/// カレンダーの1マスの大きさ
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    /// 1日が1マス。1か月分を出す
    Day,
    /// 1週間が1マス。3か月分を出す
    Week,
    /// 1か月が1マス。1年分を出す
    Month,
}

/// 1マスや、出している期間。最初の日と最後の日で、両方とも入る
pub type Period = (NaiveDate, NaiveDate);

impl Unit {
    pub const ALL: [Unit; 3] = [Unit::Day, Unit::Week, Unit::Month];

    pub fn name(self) -> &'static str {
        match self {
            Unit::Day => "日単位",
            Unit::Week => "週単位",
            Unit::Month => "月単位",
        }
    }

    /// 設定ファイルに書く名前
    pub fn id(self) -> &'static str {
        match self {
            Unit::Day => "day",
            Unit::Week => "week",
            Unit::Month => "month",
        }
    }

    /// その日が入るマス
    pub fn cell(self, day: NaiveDate) -> Period {
        match self {
            Unit::Day => (day, day),
            Unit::Week => {
                let week = week(day);
                (week[0], week[6])
            }
            Unit::Month => month(first_day(day)),
        }
    }

    /// 出す期間。日単位の表にまざる、前後の月の日は入れない
    pub fn range(self, at: NaiveDate) -> Period {
        match self {
            Unit::Day => month(first_day(at)),
            Unit::Week => {
                let columns = week_columns(at);
                let last = columns[2].last().or(columns[0].last());
                (columns[0][0].0, last.map_or(at, |cell| cell.1))
            }
            Unit::Month => {
                let months = year(at);
                (months[0].0, months[11].1)
            }
        }
    }

    /// 前か次の期間に移る
    pub fn turn(self, at: NaiveDate, next: bool) -> NaiveDate {
        let months = match self {
            Unit::Day => 1,
            Unit::Week => 3,
            Unit::Month => 12,
        };
        shift(at, if next { months } else { -months })
    }
}

fn month(first: NaiveDate) -> Period {
    let next = shift(first, 1);
    (first, next.pred_opt().unwrap_or(first))
}

/// 前の月、その月、次の月の3列。中身は1週間ずつ。
/// 月をまたぐ週は、月曜がある月に入れる。いちばん前の月だけは、1日が抜けないように、またぐ週も入れる
pub fn week_columns(at: NaiveDate) -> [Vec<Period>; 3] {
    [-1, 0, 1].map(|months| {
        let first = shift(at, months);
        let weeks = weeks(first).into_iter();
        let weeks = weeks.filter(|week| months == -1 || week[0] >= first);
        weeks.map(|week| (week[0], week[6])).collect()
    })
}

/// その年の12か月
pub fn year(at: NaiveDate) -> [Period; 12] {
    let january = at.with_ordinal(1).unwrap_or(at);
    std::array::from_fn(|i| month(shift(january, i as i32)))
}

/// 押したときに開くところ
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// その人の1on1の画面（`プロフィール.md`）
    OneOnOne(PathBuf),
    Profile(PathBuf),
    Meeting(PathBuf),
    File(PathBuf),
}

/// 日付のついたもの1つ
#[derive(Debug, PartialEq)]
pub struct Entry {
    pub date: NaiveDate,
    pub kind: Kind,
    pub title: String,
    /// だれの、どのプロジェクトの、何の話か
    pub note: String,
    pub place: Place,
    /// 関係するプロジェクト（`概要.md` の場所）。絞り込みに使う
    pub projects: Vec<PathBuf>,
}

/// プロジェクトの名前。文の中に出てくるかを探す
struct Names<'a>(Vec<(String, &'a Path)>);

impl<'a> Names<'a> {
    fn new(projects: &'a [Project]) -> Self {
        let names = projects.iter().map(|p| (normalize(&p.name), &*p.path));
        // 1文字の名前は、関係のない文にも出てくるので探さない
        let mut names: Vec<_> = names.filter(|(n, _)| n.chars().count() > 1).collect();
        names.sort_by_key(|(name, _)| Reverse(name.len()));
        Names(names)
    }

    /// `[[作る/概要]]` のようなリンクも、名前が入っているので見つかる
    fn find(&self, text: &str) -> Vec<PathBuf> {
        let text = normalize(text);
        // 「サイト改善」と書いてあるときに、「サイト」まで見つけないように、長い名前から探して、重なりを除く
        let mut found: Vec<(usize, usize, &Path)> = Vec::new();
        for (name, path) in &self.0 {
            for (at, _) in text.match_indices(name.as_str()) {
                let end = at + name.len();
                let is_inside = |&(from, to, _): &(usize, usize, &Path)| {
                    from <= at && end <= to && end - at < to - from
                };
                if !found.iter().any(is_inside) {
                    found.push((at, end, path));
                }
            }
        }
        let mut paths: Vec<PathBuf> = found.iter().map(|(.., path)| path.to_path_buf()).collect();
        paths.sort();
        paths.dedup();
        paths
    }

    fn find_in<'b>(&self, blocks: impl IntoIterator<Item = &'b Block>) -> Vec<PathBuf> {
        let mut text = String::new();
        for block in blocks {
            let lines: Vec<&String> = match block {
                Block::Heading { text, .. } | Block::ListItem { text, .. } => vec![text],
                Block::Paragraph(lines) | Block::Quote(lines) => lines.iter().collect(),
                Block::Table(rows) => rows.iter().flatten().collect(),
                Block::Code { .. } | Block::Rule => Vec::new(),
            };
            for line in lines {
                text.push_str(line);
                text.push('\n');
            }
        }
        self.find(&text)
    }
}

/// 日付のついたものを全部集めて、日付の順に並べる
pub fn collect(
    people: &[Person],
    projects: &[Project],
    meetings: &[Minutes],
    today: NaiveDate,
) -> Vec<Entry> {
    let names = Names::new(projects);
    let mut found = Vec::new();
    for person in people {
        let profile = || Place::Profile(person.path.clone());
        for goal in person.goals() {
            let is_done = goal.steps.1 > 0 && goal.steps.0 == goal.steps.1;
            if let (Some(date), false) = (goal.deadline, is_done) {
                found.push(Entry {
                    date,
                    kind: Kind::Deadline,
                    title: inline(goal.name).0,
                    note: person.name.clone(),
                    place: profile(),
                    projects: {
                        let mut paths = names.find(goal.name);
                        paths.extend(names.find_in(goal.blocks.iter().copied()));
                        paths
                    },
                });
            }
        }
        let one_on_one = || Place::OneOnOne(person.path.clone());
        // 準備で先の日付を書いてあれば、それも出す
        for meeting in person.meetings(NaiveDate::MAX) {
            found.push(Entry {
                date: meeting.date,
                kind: Kind::OneOnOne,
                title: person.name.clone(),
                note: first_line(&meeting.blocks),
                place: one_on_one(),
                projects: names.find_in(meeting.blocks.iter().copied()),
            });
        }
        if let Some((file, _)) = &person.record {
            for block in person.promises(&[]) {
                let source = Source::Person(person.path.clone());
                let Some((promise, is_mine)) = promise(&person.name, source, file, block, today)
                else {
                    continue;
                };
                let Some(date) = promise.due else {
                    continue;
                };
                let who = if is_mine {
                    "自分から"
                } else {
                    "相手から"
                };
                found.push(Entry {
                    date,
                    kind: Kind::Promise,
                    title: inline(&promise.shown).0,
                    note: format!("{}（{who}）", person.name),
                    place: one_on_one(),
                    projects: names.find_in([block]),
                });
            }
        }
    }
    for minutes in meetings {
        let place = || Place::Meeting(minutes.path.clone());
        // `プロジェクト:` に書いてあれば、それだけを使う。宿題も、その会議のプロジェクトのものにする
        let about = if minutes.project.is_empty() {
            let mut paths = names.find(&minutes.title);
            paths.extend(names.find_in(minutes.blocks()));
            paths
        } else {
            names.find(&minutes.project)
        };
        if let Some(date) = minutes.date {
            found.push(Entry {
                date,
                kind: Kind::Meeting,
                title: minutes.title.clone(),
                note: minutes.decisions().into_iter().next().unwrap_or_default(),
                place: place(),
                projects: about.clone(),
            });
        }
        // 「今日」と同じで、会議の宿題は自分の分だけ
        for block in minutes.open_homework(&[]) {
            let source = Source::Meeting(minutes.path.clone());
            let read = promise(&minutes.title, source, &minutes.path, block, today);
            if let Some((promise, _)) = read
                && minutes.is_mine(&promise.text)
                && let Some(date) = promise.due
            {
                found.push(Entry {
                    date,
                    kind: Kind::Promise,
                    title: inline(&promise.shown).0,
                    note: minutes.title.clone(),
                    place: place(),
                    projects: about.clone(),
                });
            }
        }
    }
    for project in projects {
        let place = || Place::File(project.path.clone());
        if let (Deadline::Date(date), true) = (&project.deadline, project.is_active()) {
            found.push(Entry {
                date: *date,
                kind: Kind::Deadline,
                title: project.name.clone(),
                note: "プロジェクト".to_string(),
                place: place(),
                projects: vec![project.path.clone()],
            });
        }
        // 終わったプロジェクトの決定も、振り返るときに要るので出す
        for (date, text) in &project.decisions {
            found.push(Entry {
                date: *date,
                kind: Kind::Decision,
                title: text.clone(),
                note: project.name.clone(),
                place: place(),
                projects: vec![project.path.clone()],
            });
        }
    }
    found.sort_by(|a, b| (a.date, a.kind, &a.title).cmp(&(b.date, b.kind, &b.title)));
    found
}

/// その月の1日
pub fn first_day(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

/// 何か月か前か後の月の1日
fn shift(date: NaiveDate, months: i32) -> NaiveDate {
    let first = first_day(date);
    let size = Months::new(months.unsigned_abs());
    let moved = if months < 0 {
        first.checked_sub_months(size)
    } else {
        first.checked_add_months(size)
    };
    moved.unwrap_or(first)
}

/// その日が入る、月曜から始まる1週間
pub fn week(date: NaiveDate) -> [NaiveDate; 7] {
    let back = Days::new(date.weekday().num_days_from_monday() as u64);
    let monday = date.checked_sub_days(back).unwrap_or(date);
    std::array::from_fn(|i| monday + Days::new(i as u64))
}

/// その月が全部入る、月曜から始まる週の並び。前後の月の日もまざる
pub fn weeks(month: NaiveDate) -> Vec<[NaiveDate; 7]> {
    let first = first_day(month);
    let start = week(first)[0];
    let end = shift(first, 1);
    let days: Vec<NaiveDate> = start.iter_days().take(7 * 6).collect();
    let weeks = days.as_chunks::<7>().0.iter();
    weeks.filter(|week| week[0] < end).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{markdown::parse, projects::from_document};
    use std::path::Path;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn 月を週に分ける() {
        // 2027年2月は月曜から始まって、ちょうど4週
        assert_eq!(weeks(day("2027-02-01")).len(), 4);
        let weeks = weeks(day("2027-01-15"));
        assert_eq!(weeks.len(), 5);
        assert_eq!(weeks[0][0], day("2026-12-28"));
        assert_eq!(weeks[4][6], day("2027-01-31"));
    }

    #[test]
    fn 年をまたいで移る() {
        assert_eq!(Unit::Day.turn(day("2026-12-31"), true), day("2027-01-01"));
        assert_eq!(Unit::Day.turn(day("2027-01-31"), false), day("2026-12-01"));
        assert_eq!(Unit::Week.turn(day("2026-12-31"), true), day("2027-03-01"));
        assert_eq!(Unit::Month.turn(day("2026-12-31"), true), day("2027-12-01"));
    }

    #[test]
    fn 三か月を週に分けると抜けも重なりもない() {
        for at in ["2026-12-31", "2027-02-01", "2027-03-15", "2028-02-29"] {
            let cells = week_columns(day(at)).concat();
            for pair in cells.windows(2) {
                assert_eq!(pair[0].1.succ_opt(), Some(pair[1].0), "{at}");
            }
            // 3か月の最初の日と最後の日が、どちらも入っている
            let (start, end) = Unit::Week.range(day(at));
            assert!(start <= shift(day(at), -1), "{at}");
            assert!(end >= month(shift(day(at), 1)).1, "{at}");
        }
    }

    #[test]
    fn 一年と一マスの範囲() {
        let range = (day("2028-01-01"), day("2028-12-31"));
        assert_eq!(Unit::Month.range(day("2028-02-10")), range);
        assert_eq!(year(day("2028-02-10"))[1].1, day("2028-02-29"));
        let week = (day("2026-12-28"), day("2027-01-03"));
        assert_eq!(Unit::Week.cell(day("2027-01-01")), week);
    }

    #[test]
    fn 関係するプロジェクトを見つける() {
        let head = "---\n種類: プロジェクト\n状態: 進行中\n---\n";
        let project =
            |name: &str| from_document(&Path::new(name).join("概要.md"), &parse(head)).unwrap();
        let projects = [project("サイト"), project("サイト改善"), project("Tool")];
        let names = Names::new(&projects);
        let list = |text: &str| -> Vec<String> {
            let paths = names.find(text);
            let dirs = paths.iter().map(|p| p.parent().unwrap().display());
            dirs.map(|dir| dir.to_string()).collect()
        };
        assert_eq!(list("サイト改善の話"), ["サイト改善"]);
        assert_eq!(list("サイト改善と、サイトの話"), ["サイト", "サイト改善"]);
        assert_eq!(list("[[10_projects/tool/概要]]"), ["Tool"]);
        assert!(list("ほかの話").is_empty());

        // 議事録は、`プロジェクト:` があればそれだけ。宿題も同じプロジェクトになる
        let minutes = |project: &str| {
            let text = format!(
                "---\n種類: 議事録\n日付: 2026-12-22\n{project}---\n## 決まったこと\n- Tool を使う\n## 宿題\n- [ ] 自分：調べる（12/28まで）\n"
            );
            Minutes::new(Path::new("a.md"), parse(&text)).unwrap()
        };
        let about = |minutes: Minutes| -> Vec<Vec<PathBuf>> {
            let found = collect(&[], &projects, &[minutes], day("2026-12-23"));
            found.into_iter().map(|entry| entry.projects).collect()
        };
        let path = |name: &str| vec![Path::new(name).join("概要.md")];
        assert_eq!(about(minutes("")), [path("Tool"), path("Tool")]);
        assert_eq!(
            about(minutes("プロジェクト: サイト改善\n")),
            [path("サイト改善"), path("サイト改善")]
        );
    }

    #[test]
    fn 書いてある日付を日付の順に集める() {
        let path = Path::new("メンバー/甲/プロフィール.md").to_path_buf();
        let person = Person {
            name: "甲".to_string(),
            role: String::new(),
            profile: parse(
                "## 目標\n### 発表する\n- 期限：2027-01-20\n- [ ] a\n### 済み\n- 期限：2027-01-10\n- [x] a\n",
            ),
            record: Some((
                path.with_file_name("1on1.md"),
                parse(
                    "## 約束したこと\n- [ ] 自分：送る（1/8まで）\n- [ ] 相手：期限なし\n- [x] 自分：済み（1/7まで）\n## 記録\n### 2026-12-16\n- 話した\n",
                ),
            )),
            path,
        };
        let text = "---\n種類: 議事録\n会議: 定例\n日付: 2026-12-22\n---\n## 決まったこと\n- 続ける\n## 宿題\n- [ ] 自分：調べる（12/28まで）\n- [ ] 乙さん：作る（12/28まで）\n";
        let minutes = Minutes::new(Path::new("a.md"), parse(text)).unwrap();
        let text = "---\n種類: プロジェクト\n状態: 進行中\n期限: 2027-02-26\n---\n## 決定事項\n- 2026-12-08：**区切る**。理由：a\n- 日付なし\n";
        let project = from_document(Path::new("作る/概要.md"), &parse(text)).unwrap();

        let found = collect(&[person], &[project], &[minutes], day("2026-12-31"));
        let list: Vec<String> = found
            .iter()
            .map(|e| format!("{} {} {}／{}", e.date, e.kind.name(), e.title, e.note))
            .collect();
        assert_eq!(
            list,
            [
                "2026-12-08 決定 区切る／作る",
                "2026-12-16 1on1 甲／話した",
                "2026-12-22 議事録 定例／続ける",
                "2026-12-28 約束 調べる（12/28まで）／定例",
                "2027-01-08 約束 送る（1/8まで）／甲（自分から）",
                "2027-01-20 期限 発表する／甲",
                "2027-02-26 期限 作る／プロジェクト",
            ]
        );
    }
}
