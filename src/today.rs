//! 朝に見る「今日」の画面に出すものを、メンバーとプロジェクトのファイルから集める。
//! 人ごと、プロジェクトごとに開かなくても、落としたくないものが1枚で見えるようにする

use std::path::{Path, PathBuf};

use chrono::{Datelike, NaiveDate};

use crate::{
    markdown::{Block, Marker},
    people::Person,
    projects::{Deadline, Project, days_left},
};

#[derive(Debug, Default, PartialEq)]
pub struct Today {
    /// 自分が約束したこと。全員分を、期限の近い順に
    pub mine: Vec<Promise>,
    /// 相手が約束したこと
    pub theirs: Vec<Promise>,
    /// 期限が近いか、過ぎた目標とプロジェクト
    pub deadlines: Vec<Near>,
    /// しばらく1on1をしていない人
    pub quiet: Vec<Quiet>,
}

/// 約束1つ分
#[derive(Debug, PartialEq)]
pub struct Promise {
    pub name: String,
    /// その人の `プロフィール.md`
    pub person: PathBuf,
    /// 書いてある `1on1.md` と、その行の始まり。チェックを書き換えるときに使う
    pub file: PathBuf,
    pub at: usize,
    /// ファイルに書いてあるとおりの文
    pub text: String,
    /// 「自分：」を外した文
    pub shown: String,
    pub done: bool,
    /// 「12/25まで」から読んだ期限
    pub due: Option<NaiveDate>,
}

/// 期限が近いもの1つ分
#[derive(Debug, PartialEq)]
pub struct Near {
    pub title: String,
    pub date: NaiveDate,
    pub steps: (usize, usize),
    pub owner: Owner,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Owner {
    /// 名前と `プロフィール.md`
    Person(String, PathBuf),
    /// `概要.md`
    Project(PathBuf),
}

#[derive(Debug, PartialEq)]
pub struct Quiet {
    pub name: String,
    pub person: PathBuf,
    /// 前回の1on1。まだなら None
    pub last: Option<NaiveDate>,
}

impl Today {
    /// kept は、そのファイルで今チェックをつけたばかりの行。押し間違えても戻せるように、まだ出しておく
    pub fn collect(
        people: &[Person],
        projects: &[Project],
        today: NaiveDate,
        kept: impl Fn(&Path) -> Vec<usize>,
    ) -> Self {
        let mut found = Today::default();
        for person in people {
            if let Some((file, _)) = &person.record {
                for block in person.promises(&kept(file)) {
                    let Some((promise, is_mine)) = promise(person, file, block, today) else {
                        continue;
                    };
                    if is_mine {
                        found.mine.push(promise);
                    } else {
                        found.theirs.push(promise);
                    }
                }
            }
            for goal in person.goals() {
                let is_done = goal.steps.1 > 0 && goal.steps.0 == goal.steps.1;
                if let (Some(date), false) = (goal.deadline, is_done) {
                    found.deadlines.push(Near {
                        title: goal.name.to_string(),
                        date,
                        steps: goal.steps,
                        owner: Owner::Person(person.name.clone(), person.path.clone()),
                    });
                }
            }
            if person.is_quiet(today) {
                found.quiet.push(Quiet {
                    name: person.name.clone(),
                    person: person.path.clone(),
                    last: person.last(today),
                });
            }
        }
        for project in projects.iter().filter(|p| p.is_active()) {
            if let Deadline::Date(date) = project.deadline {
                found.deadlines.push(Near {
                    title: project.name.clone(),
                    date,
                    steps: project.milestones,
                    owner: Owner::Project(project.path.clone()),
                });
            }
        }
        found.deadlines.retain(|near| days_left(near.date, today).1);
        found.deadlines.sort_by_key(|near| near.date);
        // 期限のないものは、あとに回す
        let by_due = |p: &Promise| p.due.unwrap_or(NaiveDate::MAX);
        found.mine.sort_by_key(by_due);
        found.theirs.sort_by_key(by_due);
        found
    }

    pub fn is_empty(&self) -> bool {
        self.mine.is_empty()
            && self.theirs.is_empty()
            && self.deadlines.is_empty()
            && self.quiet.is_empty()
    }
}

/// 約束の行を読む。自分の約束なら true。だれのか書いていないものは、落とさないように自分のほうに入れる
fn promise(
    person: &Person,
    file: &Path,
    block: &Block,
    today: NaiveDate,
) -> Option<(Promise, bool)> {
    let Block::ListItem {
        at,
        indent: 0,
        marker: Marker::Task(done),
        text,
    } = block
    else {
        return None;
    };
    let after = |who: &str| {
        text.strip_prefix(who)
            .and_then(|rest| rest.strip_prefix(['：', ':']))
            .map(str::trim)
    };
    let (shown, is_mine) = match (after("自分"), after("相手")) {
        (Some(rest), _) => (rest, true),
        (_, Some(rest)) => (rest, false),
        _ => (text.as_str(), true),
    };
    let promise = Promise {
        name: person.name.clone(),
        person: person.path.clone(),
        file: file.to_path_buf(),
        at: *at,
        text: text.clone(),
        shown: shown.to_string(),
        done: *done,
        due: due(text, today),
    };
    Some((promise, is_mine))
}

/// 「12/25まで」「12月25日まで」「2026-12-25まで」「12/25（金）まで」から期限を読む
fn due(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    text.match_indices("まで").find_map(|(i, _)| {
        let mut head = text[..i].trim_end();
        // 曜日のかっこを外す
        if head.ends_with(['）', ')']) {
            head = head[..head.rfind(['（', '('])?].trim_end();
        }
        let is_date = |c: char| c.is_ascii_digit() || "/-月日年".contains(c);
        let date = &head[head.trim_end_matches(is_date).len()..];
        let numbers: Vec<u32> = date
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().ok())
            .collect::<Option<_>>()?;
        match numbers[..] {
            [year, month, day] => NaiveDate::from_ymd_opt(year as i32, month, day),
            // 年がなければ、今日にいちばん近い年にする。12月に「1/10まで」と書いたら、来年のこと
            [month, day] => (-1..=1)
                .filter_map(|n| NaiveDate::from_ymd_opt(today.year() + n, month, day))
                .min_by_key(|date| (*date - today).num_days().abs()),
            _ => None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn person(name: &str, profile: &str, record: &str) -> Person {
        let path = PathBuf::from(format!("メンバー/{name}/プロフィール.md"));
        Person {
            name: name.to_string(),
            role: String::new(),
            profile: parse(profile),
            record: Some((path.with_file_name("1on1.md"), parse(record))),
            path,
        }
    }

    #[test]
    fn 期限を読む() {
        let today = day("2026-12-23");
        let read = |text: &str| due(text, today).map(|date| date.to_string());
        let some = |text: &str| Some(text.to_string());
        assert_eq!(read("頼む（12/25まで）"), some("2026-12-25"));
        assert_eq!(read("1月10日までに返す"), some("2027-01-10"));
        assert_eq!(read("2027-03-31まで"), some("2027-03-31"));
        assert_eq!(read("12/25（金）まで"), some("2026-12-25"));
        assert_eq!(read("11/30まで"), some("2026-11-30"));
        assert_eq!(read("来週まで"), None);
        assert_eq!(read("13/40まで"), None);
        assert_eq!(read("3つまで選ぶ"), None);
        assert_eq!(read("期限なし"), None);
    }

    #[test]
    fn 全員分の約束を期限の近い順に集める() {
        let today = day("2026-12-23");
        let people = [
            person(
                "甲",
                "",
                "## 約束したこと\n- [ ] 自分：あと\n- [ ] 相手：出す\n- [x] 自分：済み\n## 記録\n### 2026-12-16\n",
            ),
            person(
                "乙",
                "",
                "## 約束したこと\n- [ ] だれか不明（12/28まで）\n- [ ] 自分：先（12/24まで）\n",
            ),
        ];
        let found = Today::collect(&people, &[], today, |_| Vec::new());
        let shown: Vec<&str> = found.mine.iter().map(|p| p.shown.as_str()).collect();
        assert_eq!(
            shown,
            ["先（12/24まで）", "だれか不明（12/28まで）", "あと"]
        );
        assert_eq!(found.mine[0].text, "自分：先（12/24まで）");
        assert_eq!(found.theirs.len(), 1);
        // 1on1の記録がない人だけが、しばらくしていない人になる
        let quiet: Vec<&str> = found.quiet.iter().map(|q| q.name.as_str()).collect();
        assert_eq!(quiet, ["乙"]);
    }

    #[test]
    fn 期限が近くて終わっていない目標だけを出す() {
        let goals = "## 目標\n### 近い\n- 期限：2026-12-31\n- [ ] a\n### 済み\n- 期限：2026-12-31\n- [x] a\n\
            ### 遠い\n- 期限：2027-03-31\n### 過ぎた\n- 期限：2026-12-01\n";
        let people = [person("甲", goals, "")];
        let found = Today::collect(&people, &[], day("2026-12-23"), |_| Vec::new());
        let titles: Vec<&str> = found.deadlines.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["過ぎた", "近い"]);
        assert!(!found.is_empty());
    }
}
