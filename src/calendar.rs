//! 記録のカレンダー。プロジェクト、メンバー、議事録に書いてある日付を集めて、日ごとに並べる。
//! 予定表ではないので、書いてあるもの以外は出さない

use std::path::PathBuf;

use chrono::{Datelike, Days, Months, NaiveDate};

use crate::{
    markdown::inline,
    meetings::Minutes,
    people::{Person, first_line},
    projects::{Deadline, Project},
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

    /// マスの中で、種類を見分けるための1文字
    pub fn mark(self) -> &'static str {
        match self {
            Kind::Deadline => "期",
            Kind::Promise => "約",
            Kind::OneOnOne => "話",
            Kind::Meeting => "議",
            Kind::Decision => "決",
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

    /// これからすること（期限と約束）か。ほかは、もうあったことの記録
    pub fn is_plan(self) -> bool {
        matches!(self, Kind::Deadline | Kind::Promise)
    }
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
}

/// 日付のついたものを全部集めて、日付の順に並べる
pub fn collect(
    people: &[Person],
    projects: &[Project],
    meetings: &[Minutes],
    today: NaiveDate,
) -> Vec<Entry> {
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
                });
            }
        }
    }
    for minutes in meetings {
        let place = || Place::Meeting(minutes.path.clone());
        if let Some(date) = minutes.date {
            found.push(Entry {
                date,
                kind: Kind::Meeting,
                title: minutes.title.clone(),
                note: minutes.decisions().into_iter().next().unwrap_or_default(),
                place: place(),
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

/// 前の月か、次の月の1日
pub fn turn(month: NaiveDate, next: bool) -> NaiveDate {
    let one = Months::new(1);
    let moved = if next {
        month.checked_add_months(one)
    } else {
        month.checked_sub_months(one)
    };
    moved.unwrap_or(month)
}

/// その月が全部入る、月曜から始まる週の並び。前後の月の日もまざる
pub fn weeks(month: NaiveDate) -> Vec<[NaiveDate; 7]> {
    let first = first_day(month);
    let blank = first.weekday().num_days_from_monday() as u64;
    let start = first.checked_sub_days(Days::new(blank)).unwrap_or(first);
    let end = turn(first, true);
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
    fn 年をまたいで月を移る() {
        assert_eq!(turn(day("2026-12-01"), true), day("2027-01-01"));
        assert_eq!(turn(day("2027-01-01"), false), day("2026-12-01"));
        assert_eq!(first_day(day("2026-12-31")), day("2026-12-01"));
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
            .map(|e| format!("{} {} {}／{}", e.date, e.kind.mark(), e.title, e.note))
            .collect();
        assert_eq!(
            list,
            [
                "2026-12-08 決 区切る／作る",
                "2026-12-16 話 甲／話した",
                "2026-12-22 議 定例／続ける",
                "2026-12-28 約 調べる（12/28まで）／定例",
                "2027-01-08 約 送る（1/8まで）／甲（自分から）",
                "2027-01-20 期 発表する／甲",
                "2027-02-26 期 作る／プロジェクト",
            ]
        );
    }
}
