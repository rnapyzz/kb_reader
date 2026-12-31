//! 記録のカレンダーの画面。何を集めるかは calendar.rs にあり、ここは並べるところだけ

use super::people_view::{Tab, big_title, file_row, muted, panel};
use super::*;
use crate::calendar::{self, Entry, Kind, Place};

/// 1日のマスに出す数。これより多い分は「ほか2件」にまとめる
const SHOWN: usize = 3;

/// カレンダーの、どこを、どう出しているか。「戻る」で同じところに戻れるように覚えておく
#[derive(Clone, PartialEq)]
pub(super) struct Span {
    /// 週ごとに出すか。違えば月ごと
    is_week: bool,
    /// 出している月か週の中の、どれか1日
    at: NaiveDate,
    /// 月の表の下に、中身を出している日
    day: Option<NaiveDate>,
    /// このプロジェクト（`概要.md`）のものだけを出す
    project: Option<PathBuf>,
}

#[derive(PartialEq)]
pub(super) struct Calendar {
    entries: Vec<Entry>,
    /// 絞り込みに出すプロジェクト。場所、名前、進行中か
    projects: Vec<(PathBuf, String, bool)>,
    pub(super) span: Span,
}

impl Calendar {
    /// 出している月か週に入る日か。月の表にまざる、前後の月の日は入れない
    fn covers(&self, day: NaiveDate) -> bool {
        if self.span.is_week {
            calendar::week(day) == calendar::week(self.span.at)
        } else {
            calendar::first_day(day) == calendar::first_day(self.span.at)
        }
    }

    /// 選んだプロジェクトのものか。選んでいなければ、全部
    fn is_about(&self, entry: &Entry) -> bool {
        let project = self.span.project.as_ref();
        project.is_none_or(|path| entry.projects.contains(path))
    }
}

impl Viewer {
    pub(super) fn load_calendar(&self, mut span: Span) -> Calendar {
        let (people, projects, meetings) = self.load_records();
        // 選んでいたプロジェクトがなくなったら、絞り込みをやめる
        let exists = |path: &PathBuf| projects.iter().any(|p| p.path == *path);
        span.project = span.project.filter(exists);
        let today = Local::now().date_naive();
        Calendar {
            entries: calendar::collect(&people, &projects, &meetings, today),
            projects: projects
                .into_iter()
                .map(|p| (p.is_active(), p))
                .map(|(is_active, p)| (p.path, p.name, is_active))
                .collect(),
            span,
        }
    }

    pub(super) fn open_calendar(&mut self) {
        if self.calendar.is_none() {
            self.remember();
            let today = Local::now().date_naive();
            self.show_calendar(Span {
                is_week: Config::load().calendar_week.unwrap_or(false),
                at: today,
                day: Some(today),
                project: None,
            });
        }
    }

    pub(super) fn show_calendar(&mut self, span: Span) {
        self.clear_page();
        self.calendar = Some(self.load_calendar(span));
    }

    /// 出す月か週を変える。今日が入るところに戻ったときだけ、今日を選んでおく
    fn turn_calendar(&mut self, at: NaiveDate) {
        let today = Local::now().date_naive();
        if let Some(calendar) = &mut self.calendar {
            calendar.span.at = at;
            let has_today = calendar.covers(today);
            calendar.span.day = has_today.then_some(today);
            if has_today {
                calendar.span.at = today;
            }
        }
    }

    /// 週と月を切り替えて、設定ファイルに覚えておく。月から移るときは、選んでいる日の週を出す
    fn set_week(&mut self, is_week: bool) {
        if let Some(calendar) = &mut self.calendar {
            let span = &mut calendar.span;
            if is_week && let Some(day) = span.day {
                span.at = day;
            }
            span.is_week = is_week;
            Config::update(|config| config.calendar_week = Some(is_week));
        }
    }

    fn shows_kind(&self, kind: Kind) -> bool {
        !self.hidden_kinds.iter().any(|id| id == kind.id())
    }

    /// 出す種類を変えて、設定ファイルに覚えておく
    fn set_hidden_kinds(&mut self, hidden: Vec<String>) {
        self.hidden_kinds = hidden.clone();
        Config::update(|config| config.hidden_kinds = Some(hidden));
    }

    fn toggle_kind(&mut self, kind: Kind) {
        let mut hidden = self.hidden_kinds.clone();
        if self.shows_kind(kind) {
            hidden.push(kind.id().to_string());
        } else {
            hidden.retain(|id| id != kind.id());
        }
        self.set_hidden_kinds(hidden);
    }

    fn open_place(&mut self, place: Place) {
        match place {
            Place::OneOnOne(path) => self.open_people(Some((path, Tab::OneOnOne))),
            Place::Profile(path) => self.open_people(Some((path, Tab::Profile))),
            Place::Meeting(path) => self.open_meetings(Some(path)),
            Place::File(path) => self.open(path),
        }
    }

    pub(super) fn render_calendar(
        &self,
        calendar: &Calendar,
        back: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        let Span { is_week, at, .. } = calendar.span;
        let today = Local::now().date_naive();
        let (title, names, before, after) = if is_week {
            let days = calendar::week(at);
            let title = format!(
                "{}〜{}",
                days[0].format("%Y年%-m/%-d"),
                days[6].format("%-m/%-d")
            );
            let turn = |next| calendar::turn_week(at, next);
            (title, ["前の週", "次の週", "今週"], turn(false), turn(true))
        } else {
            let title = at.format("%Y年%-m月").to_string();
            let turn = |next| calendar::turn(calendar::first_day(at), next);
            (title, ["前の月", "次の月", "今月"], turn(false), turn(true))
        };
        let turn = |id, label, to: NaiveDate| {
            small_button(id, label, theme)
                .border_1()
                .border_color(rgb(theme.border))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.turn_calendar(to);
                    cx.notify();
                }))
        };
        let switch = |id, label, to: bool| {
            small_button(id, label, theme)
                .when(is_week == to, |d| {
                    d.bg(rgb(theme.selected_bg)).text_color(rgb(theme.strong))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_week(to);
                    cx.notify();
                }))
        };

        div()
            .id(("calendar-page", self.open_count))
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .line_height(relative(1.6))
            .child(
                div()
                    .w_full()
                    .max_w(rems(PROJECTS_WIDTH))
                    .px_8()
                    .py_6()
                    .children(back.map(|back| div().flex().pb_2().child(back)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(big_title(title, theme).pr_2())
                            .child(turn("calendar-before", names[0], before))
                            .child(turn("calendar-after", names[1], after))
                            .when(!calendar.covers(today), |d| {
                                d.child(turn("calendar-now", names[2], today))
                            })
                            .child(div().flex_1())
                            .child(
                                div()
                                    .flex()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgb(theme.border))
                                    .child(switch("by-month", "月ごと", false))
                                    .child(switch("by-week", "週ごと", true)),
                            ),
                    )
                    .children(self.render_project_filter(calendar, cx))
                    .child(self.render_kinds(calendar, cx))
                    .map(|d| {
                        if is_week {
                            d.child(self.render_week(calendar, cx))
                        } else {
                            d.child(self.render_month(calendar, cx)).children(
                                calendar
                                    .span
                                    .day
                                    .map(|day| self.render_day_list(calendar, day, cx)),
                            )
                        }
                    }),
            )
    }

    /// 月の表
    fn render_month(&self, calendar: &Calendar, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let names = ["月", "火", "水", "木", "金", "土", "日"];
        let weeks = calendar::weeks(calendar.span.at);
        div()
            .child(
                div()
                    .flex()
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .children(names.map(|name| div().flex_1().px_1().child(name))),
            )
            .child(
                div()
                    .border_t_1()
                    .border_l_1()
                    .border_color(rgb(theme.border))
                    .children(weeks.into_iter().map(|week| {
                        div()
                            .flex()
                            .children(week.map(|day| self.render_day(calendar, day, cx)))
                    })),
            )
    }

    /// 1週間。1日を1段にして、その日の分を省かずに全部出す
    fn render_week(&self, calendar: &Calendar, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let today = Local::now().date_naive();
        let rows = calendar::week(calendar.span.at).map(|day| {
            let is_today = day == today;
            let entries = self.entry_rows("week-entry", calendar, day, cx);
            div()
                .flex()
                .gap_3()
                .px_3()
                .py_2()
                .min_h(rems(3.4))
                .border_b_1()
                .border_color(rgb(theme.border))
                .when(is_today, |d| d.bg(rgb(theme.selected_bg)))
                .child(
                    div()
                        .flex_none()
                        .w(rems(6.))
                        .py_1()
                        .text_sm()
                        .text_color(rgb(if is_today { theme.accent } else { theme.muted }))
                        .when(is_today, |d| d.font_weight(FontWeight::BOLD))
                        .child(format!("{}（{}）", day.format("%-m/%-d"), weekday(day)))
                        .when(is_today, |d| d.child(div().text_xs().child("今日"))),
                )
                .child(div().flex_1().min_w(px(0.)).children(entries))
        });
        div()
            .border_t_1()
            .border_color(rgb(theme.border))
            .children(rows)
    }

    /// プロジェクトで絞り込むところ。進行中のものと、出している月か週に何かあるものを並べる
    fn render_project_filter(&self, calendar: &Calendar, cx: &mut Context<Self>) -> Option<Div> {
        let theme = self.theme;
        let chosen = &calendar.span.project;
        let chip = |i: usize, name: String, path: Option<PathBuf>| {
            div()
                .id(("calendar-project", i))
                .px_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(theme.border))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme.hover_bg)))
                .map(|d| {
                    if *chosen == path {
                        d.bg(rgb(theme.selected_bg))
                    } else {
                        d.text_color(rgb(theme.muted))
                    }
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(calendar) = &mut this.calendar {
                        calendar.span.project = path.clone();
                    }
                    cx.notify();
                }))
                .child(name)
        };
        let has_entry = |path: &PathBuf| {
            let mut entries = calendar.entries.iter();
            entries.any(|entry| calendar.covers(entry.date) && entry.projects.contains(path))
        };
        let chips: Vec<_> = calendar
            .projects
            .iter()
            .enumerate()
            .filter(|(_, (path, _, is_active))| {
                *is_active || chosen.as_ref() == Some(path) || has_entry(path)
            })
            .map(|(i, (path, name, _))| chip(i + 1, name.clone(), Some(path.clone())))
            .collect();
        (!chips.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .pt_3()
                .text_sm()
                .child(chip(0, "すべて".to_string(), None))
                .children(chips)
        })
    }

    /// 出す種類を選ぶところ。数は、出している月か週の分
    fn render_kinds(&self, calendar: &Calendar, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let is_shown = |entry: &&Entry| calendar.covers(entry.date) && calendar.is_about(entry);
        let chip = |kind: Kind| {
            let count = calendar.entries.iter().filter(is_shown);
            let count = count.filter(|entry| entry.kind == kind).count();
            let is_shown = self.shows_kind(kind);
            div()
                .id(("kind", kind as usize))
                .flex()
                .gap_1()
                .px_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(theme.border))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme.hover_bg)))
                .when(is_shown, |d| d.bg(rgb(theme.selected_bg)))
                .when(!is_shown, |d| d.text_color(rgb(theme.muted)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_kind(kind);
                    cx.notify();
                }))
                .child(if is_shown { "☑" } else { "☐" })
                .child(
                    div()
                        .text_color(rgb(if is_shown {
                            mark_color(kind, theme)
                        } else {
                            theme.muted
                        }))
                        .child(kind.mark()),
                )
                .child(kind.name())
                .child(div().text_color(rgb(theme.muted)).child(count.to_string()))
        };
        let switch = |id, label, hidden: Vec<String>| {
            small_button(id, label, theme).on_click(cx.listener(move |this, _, _, cx| {
                this.set_hidden_kinds(hidden.clone());
                cx.notify();
            }))
        };
        let all = || Kind::ALL.iter().map(|kind| kind.id().to_string());
        let hidden = Kind::ALL.iter().filter(|kind| !self.shows_kind(**kind));
        let hidden = hidden.count();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .py_3()
            .text_sm()
            .children(Kind::ALL.map(chip))
            // 1つだけ見たいときは、全部外してから1つ選ぶ
            .when(hidden > 0, |d| {
                d.child(switch("all-kinds", "全部出す", Vec::new()))
            })
            .when(hidden < Kind::ALL.len(), |d| {
                d.child(switch("no-kinds", "全部外す", all().collect()))
            })
    }

    /// その日の、出すことにしているもの
    fn entries_on<'a>(
        &'a self,
        calendar: &'a Calendar,
        day: NaiveDate,
    ) -> impl Iterator<Item = (usize, &'a Entry)> {
        let entries = calendar.entries.iter().enumerate();
        entries.filter(move |(_, entry)| {
            entry.date == day && self.shows_kind(entry.kind) && calendar.is_about(entry)
        })
    }

    /// 1日のマス。押すと、その日の分が下に全部出る
    fn render_day(
        &self,
        calendar: &Calendar,
        day: NaiveDate,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        let is_today = day == Local::now().date_naive();
        let is_inside = calendar.covers(day);
        let found: Vec<(usize, &Entry)> = self.entries_on(calendar, day).collect();
        let rest = found.len().saturating_sub(SHOWN);
        let line = |(i, entry): &(usize, &Entry)| {
            let place = entry.place.clone();
            div()
                .id(("entry", *i))
                .flex()
                .gap_1()
                .px_1()
                .rounded_sm()
                .text_xs()
                .hover(|s| s.bg(rgb(theme.hover_bg)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    // 後ろのマスまで押したことにしない
                    cx.stop_propagation();
                    this.open_place(place.clone());
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(mark_color(entry.kind, theme)))
                        .child(entry.kind.mark()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .child(entry.title.clone()),
                )
        };
        div()
            .id(("day", day.num_days_from_ce() as usize))
            .flex_1()
            .min_w(px(0.))
            .min_h(rems(6.4))
            .p(rems(0.2))
            .border_r_1()
            .border_b_1()
            .border_color(rgb(theme.border))
            .cursor_pointer()
            .when(calendar.span.day == Some(day), |d| {
                d.bg(rgb(theme.selected_bg))
            })
            .when(!is_inside, |d| d.opacity(0.45))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(calendar) = &mut this.calendar {
                    calendar.span.day = Some(day);
                }
                cx.notify();
            }))
            .child(
                div()
                    .px_1()
                    .text_xs()
                    .text_color(rgb(if is_today { theme.accent } else { theme.muted }))
                    .when(is_today, |d| d.font_weight(FontWeight::BOLD))
                    .child(if is_today {
                        format!("{} 今日", day.day())
                    } else {
                        day.day().to_string()
                    }),
            )
            .children(found.iter().take(SHOWN).map(line))
            .when(rest > 0, |d| {
                d.child(
                    div()
                        .px_1()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(format!("ほか{rest}件")),
                )
            })
    }

    /// 選んだ日の分を、全部出す
    fn render_day_list(&self, calendar: &Calendar, day: NaiveDate, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let title = format!("{}（{}）", day.format("%-m/%-d"), weekday(day));
        let rows = self.entry_rows("day-entry", calendar, day, cx);
        let is_empty = rows.is_empty();
        panel(title, theme).children(rows).when(is_empty, |d| {
            d.child(muted("この日のものはありません", theme))
        })
    }

    /// その日の分を、1つ1行で、何の話かもつけて出す
    fn entry_rows(
        &self,
        id: &'static str,
        calendar: &Calendar,
        day: NaiveDate,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = self.theme;
        self.entries_on(calendar, day)
            .map(|(i, entry)| {
                let place = entry.place.clone();
                file_row(id, i, theme)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_place(place.clone());
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_none()
                            .w(rems(3.2))
                            .text_color(rgb(mark_color(entry.kind, theme)))
                            .child(entry.kind.name()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(entry.title.clone())
                            .when(!entry.note.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(theme.muted))
                                        .child(entry.note.clone()),
                                )
                            }),
                    )
                    .into_any_element()
            })
            .collect()
    }
}

/// これからすることと、もうあったことを、色で分ける
fn mark_color(kind: Kind, theme: &Theme) -> u32 {
    if kind.is_plan() {
        theme.code_text
    } else {
        theme.accent
    }
}
