//! 記録のカレンダーの画面。何を集めるかは calendar.rs にあり、ここは並べるところだけ

use super::people_view::{Tab, big_title, file_row, muted, panel};
use super::*;
use crate::calendar::{self, Entry, Kind, Place};

/// 1日のマスに出す数。これより多い分は「ほか2件」にまとめる
const SHOWN: usize = 3;

#[derive(PartialEq)]
pub(super) struct Calendar {
    entries: Vec<Entry>,
    /// 出している月の1日
    pub(super) month: NaiveDate,
    /// 下に中身を出している日
    pub(super) day: Option<NaiveDate>,
}

impl Viewer {
    pub(super) fn load_calendar(&self, month: NaiveDate, day: Option<NaiveDate>) -> Calendar {
        let (people, projects, meetings) = self.load_records();
        let today = Local::now().date_naive();
        Calendar {
            entries: calendar::collect(&people, &projects, &meetings, today),
            month,
            day,
        }
    }

    pub(super) fn open_calendar(&mut self) {
        if self.calendar.is_none() {
            self.remember();
            let today = Local::now().date_naive();
            self.show_calendar(calendar::first_day(today), Some(today));
        }
    }

    pub(super) fn show_calendar(&mut self, month: NaiveDate, day: Option<NaiveDate>) {
        self.clear_page();
        self.calendar = Some(self.load_calendar(month, day));
    }

    /// 出す月を変える。今月に戻ったときだけ、今日を選んでおく
    fn turn_calendar(&mut self, month: NaiveDate) {
        let today = Local::now().date_naive();
        if let Some(calendar) = &mut self.calendar {
            calendar.month = month;
            calendar.day = (calendar::first_day(today) == month).then_some(today);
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
        let month = calendar.month;
        let this_month = calendar::first_day(Local::now().date_naive());
        let turn = |id, label, to: NaiveDate| {
            small_button(id, label, theme)
                .border_1()
                .border_color(rgb(theme.border))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.turn_calendar(to);
                    cx.notify();
                }))
        };
        let names = ["月", "火", "水", "木", "金", "土", "日"];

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
                            .child(big_title(month.format("%Y年%-m月").to_string(), theme).pr_2())
                            .child(turn(
                                "previous-month",
                                "前の月",
                                calendar::turn(month, false),
                            ))
                            .child(turn("next-month", "次の月", calendar::turn(month, true)))
                            .when(month != this_month, |d| {
                                d.child(turn("this-month", "今月", this_month))
                            }),
                    )
                    .child(self.render_kinds(calendar, cx))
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
                            .children(calendar::weeks(month).into_iter().map(|week| {
                                div()
                                    .flex()
                                    .children(week.map(|day| self.render_day(calendar, day, cx)))
                            })),
                    )
                    .children(
                        calendar
                            .day
                            .map(|day| self.render_day_list(calendar, day, cx)),
                    ),
            )
    }

    /// 出す種類を選ぶところ。数は、出している月の分
    fn render_kinds(&self, calendar: &Calendar, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let in_month = |entry: &&Entry| calendar::first_day(entry.date) == calendar.month;
        let chip = |kind: Kind| {
            let count = calendar.entries.iter().filter(in_month);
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
        entries.filter(move |(_, entry)| entry.date == day && self.shows_kind(entry.kind))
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
        let is_inside = calendar::first_day(day) == calendar.month;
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
            .when(calendar.day == Some(day), |d| d.bg(rgb(theme.selected_bg)))
            .when(!is_inside, |d| d.opacity(0.45))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(calendar) = &mut this.calendar {
                    calendar.day = Some(day);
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
        let rows: Vec<AnyElement> = self
            .entries_on(calendar, day)
            .map(|(i, entry)| {
                let place = entry.place.clone();
                file_row("day-entry", i, theme)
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
            .collect();
        let is_empty = rows.is_empty();
        panel(title, theme).children(rows).when(is_empty, |d| {
            d.child(muted("この日のものはありません", theme))
        })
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
