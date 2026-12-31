//! 記録のカレンダーの画面。何を集めるかは calendar.rs にあり、ここは並べるところだけ

use super::people_view::{Tab, big_title, file_row, muted, panel};
use super::*;
use crate::calendar::{self, Entry, Kind, Period, Place, Unit};

/// カレンダーの、どこを、どう出しているか。「戻る」で同じところに戻れるように覚えておく
#[derive(Clone, PartialEq)]
pub(super) struct Span {
    /// 1マスの大きさ
    unit: Unit,
    /// 出している期間を決める日
    at: NaiveDate,
    /// この日が入るマスの中身を、表の下に出す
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
    /// 出している期間に入る日か
    fn covers(&self, day: NaiveDate) -> bool {
        let (start, end) = self.span.unit.range(self.span.at);
        start <= day && day <= end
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
                unit: self.saved_unit(),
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

    /// 前に選んだ1マスの大きさ。なければ1日
    fn saved_unit(&self) -> Unit {
        let id = Config::load().calendar_unit;
        let mut units = Unit::ALL.into_iter();
        units
            .find(|unit| Some(unit.id()) == id.as_deref())
            .unwrap_or(Unit::Day)
    }

    /// 出す期間を変える。今日が入っていれば、今日を選んでおく
    fn turn_calendar(&mut self, at: NaiveDate) {
        let today = Local::now().date_naive();
        if let Some(calendar) = &mut self.calendar {
            calendar.span.at = at;
            calendar.span.day = calendar.covers(today).then_some(today);
        }
    }

    /// 1マスの大きさを変えて、設定ファイルに覚えておく。選んでいる日があれば、そのまわりを出す
    fn set_unit(&mut self, unit: Unit) {
        if let Some(calendar) = &mut self.calendar {
            let span = &mut calendar.span;
            span.at = span.day.unwrap_or(span.at);
            span.unit = unit;
            Config::update(|config| config.calendar_unit = Some(unit.id().to_string()));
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
        let Span { unit, at, .. } = calendar.span;
        let today = Local::now().date_naive();
        let names = match unit {
            Unit::Day => ["前の月", "次の月", "今月"],
            Unit::Week => ["前の3か月", "次の3か月", "今月"],
            Unit::Month => ["前の年", "次の年", "今年"],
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
        let switch = |to: Unit| {
            small_button(to.id(), to.name(), theme)
                .when(unit == to, |d| {
                    d.bg(rgb(theme.selected_bg)).text_color(rgb(theme.strong))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_unit(to);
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
                            .child(big_title(range_name(unit, at), theme).pr_2())
                            .child(turn("calendar-before", names[0], unit.turn(at, false)))
                            .child(turn("calendar-after", names[1], unit.turn(at, true)))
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
                                    .children(Unit::ALL.map(switch)),
                            ),
                    )
                    .children(self.render_project_filter(calendar, cx))
                    .child(self.render_kinds(calendar, cx))
                    .child(match unit {
                        Unit::Day => self.render_days(calendar, cx),
                        Unit::Week => self.render_weeks(calendar, cx),
                        Unit::Month => self.render_months(calendar, cx),
                    })
                    .children(
                        calendar
                            .span
                            .day
                            .map(|day| self.render_list(calendar, unit.cell(day), cx)),
                    ),
            )
    }

    /// 1か月分。1日が1マス
    fn render_days(&self, calendar: &Calendar, cx: &mut Context<Self>) -> Div {
        let names = ["月", "火", "水", "木", "金", "土", "日"];
        let weeks = calendar::weeks(calendar.span.at);
        let head = names.map(str::to_string).to_vec();
        self.table_head(head)
            .child(self.table_body().children(weeks.into_iter().map(|week| {
                let cells = week.map(|day| self.render_cell(calendar, (day, day), cx));
                div().flex().children(cells)
            })))
    }

    /// 3か月分。1週間が1マスで、1か月が1列
    fn render_weeks(&self, calendar: &Calendar, cx: &mut Context<Self>) -> Div {
        let columns = calendar::week_columns(calendar.span.at);
        // 1つ目の列は、前の月の終わりから始まることがあるので、週の最後の日で見る
        let head = columns.iter().filter_map(|weeks| weeks.first());
        let head = head.map(|(_, end)| end.format("%-m月").to_string());
        let rows = columns.iter().map(Vec::len).max().unwrap_or(0);
        let head = head.collect();
        self.table_head(head)
            .child(self.table_body().children((0..rows).map(|i| {
                div()
                    .flex()
                    .children(columns.iter().map(|weeks| match weeks.get(i) {
                        Some(week) => self.render_cell(calendar, *week, cx).into_any_element(),
                        None => self.empty_cell().into_any_element(),
                    }))
            })))
    }

    /// 1年分。1か月が1マス
    fn render_months(&self, calendar: &Calendar, cx: &mut Context<Self>) -> Div {
        let months = calendar::year(calendar.span.at);
        div().child(self.table_body().children(months.chunks(4).map(|row| {
            let cells: Vec<_> = row
                .iter()
                .map(|month| self.render_cell(calendar, *month, cx))
                .collect();
            div().flex().children(cells)
        })))
    }

    /// 表の上の、列の名前
    fn table_head(&self, names: Vec<String>) -> Div {
        let names = names.into_iter();
        div().child(
            div()
                .flex()
                .text_xs()
                .text_color(rgb(self.theme.muted))
                .children(names.map(|name| div().flex_1().px_1().child(name))),
        )
    }

    fn table_body(&self) -> Div {
        div()
            .border_t_1()
            .border_l_1()
            .border_color(rgb(self.theme.border))
    }

    fn empty_cell(&self) -> Div {
        div()
            .flex_1()
            .min_w(px(0.))
            .p(rems(0.2))
            .border_r_1()
            .border_b_1()
            .border_color(rgb(self.theme.border))
    }

    /// プロジェクトで絞り込むところ。進行中のものと、出している期間に何かあるものを並べる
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

    /// 出す種類を選ぶところ。数は、出している期間の分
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
                .items_center()
                .gap(rems(0.35))
                .px_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(theme.border))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme.hover_bg)))
                .when(!is_shown, |d| d.text_color(rgb(theme.muted)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_kind(kind);
                    cx.notify();
                }))
                .child(
                    // 種類の色のチェックボックス。色の見本も兼ねる
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(rems(0.9))
                        .rounded(rems(0.2))
                        .border_1()
                        .border_color(rgb(kind_color(kind, theme)))
                        .text_size(rems(0.7))
                        .text_color(rgb(theme.bg))
                        .when(is_shown, |d| d.bg(rgb(kind_color(kind, theme))).child("✓")),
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

    /// そのマスに入る、出すことにしているもの。日付の順
    fn entries_in<'a>(
        &'a self,
        calendar: &'a Calendar,
        (start, end): Period,
    ) -> impl Iterator<Item = (usize, &'a Entry)> {
        let entries = calendar.entries.iter().enumerate();
        entries.filter(move |(_, entry)| {
            start <= entry.date
                && entry.date <= end
                && self.shows_kind(entry.kind)
                && calendar.is_about(entry)
        })
    }

    /// 1マス。押すと、そのマスの分が下に全部出る
    fn render_cell(
        &self,
        calendar: &Calendar,
        cell: Period,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        let (start, end) = cell;
        let unit = calendar.span.unit;
        let today = Local::now().date_naive();
        let is_now = start <= today && today <= end;
        let is_chosen = calendar.span.day.is_some_and(|day| unit.cell(day) == cell);
        // 日単位の表にまざる、前後の月の日
        let is_outside = unit == Unit::Day && !calendar.covers(start);
        let mut found: Vec<(usize, &Entry)> = self.entries_in(calendar, cell).collect();
        let (name, now, shown, height) = match unit {
            Unit::Day => (start.format("%-d").to_string(), "今日", 3, 6.4),
            Unit::Week => (cell_name(unit, cell), "今週", 4, 7.8),
            Unit::Month => (cell_name(unit, cell), "今月", 6, 11.),
        };
        let rest = found.len().saturating_sub(shown);
        if unit == Unit::Month {
            // 1か月分は入りきらないことが多いので、区切りになる期限と決定を先に選んで、日付の順に戻す
            found.sort_by_key(|(_, entry)| !matches!(entry.kind, Kind::Deadline | Kind::Decision));
            found.truncate(shown);
            found.sort_by_key(|(i, _)| *i);
        }
        let line = |(i, entry): &(usize, &Entry)| {
            let place = entry.place.clone();
            let color = kind_color(entry.kind, theme);
            div()
                .id(("entry", *i))
                .flex()
                .gap_1()
                .mb(rems(0.15))
                .px_1()
                .rounded_sm()
                .text_xs()
                .text_color(rgb(theme.strong))
                .border_l(rems(0.2))
                .border_color(rgb(color))
                .bg(rgb(tint(color, theme, 15)))
                .hover(|s| s.bg(rgb(tint(color, theme, 30))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    // 後ろのマスまで押したことにしない
                    cx.stop_propagation();
                    this.open_place(place.clone());
                    cx.notify();
                }))
                .when(unit != Unit::Day, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .text_color(rgb(theme.muted))
                            .child(entry.date.format("%-m/%-d").to_string()),
                    )
                })
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .child(entry.title.clone()),
                )
        };
        self.empty_cell()
            .id(("day", start.num_days_from_ce() as usize))
            .min_h(rems(height))
            .cursor_pointer()
            .when(is_chosen, |d| d.bg(rgb(theme.selected_bg)))
            .when(is_outside, |d| d.opacity(0.45))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(calendar) = &mut this.calendar {
                    calendar.span.day = Some(if is_now { today } else { start });
                }
                cx.notify();
            }))
            .child(
                div()
                    .px_1()
                    .text_xs()
                    .text_color(rgb(if is_now { theme.accent } else { theme.muted }))
                    .when(is_now, |d| d.font_weight(FontWeight::BOLD))
                    .child(if is_now {
                        format!("{name} {now}")
                    } else {
                        name
                    }),
            )
            .children(found.iter().take(shown).map(line))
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

    /// 選んだマスの分を、省かずに、何の話かもつけて出す
    fn render_list(&self, calendar: &Calendar, cell: Period, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let unit = calendar.span.unit;
        let entries = self.entries_in(calendar, cell);
        let rows: Vec<_> = entries
            .map(|(i, entry)| {
                let place = entry.place.clone();
                let date = entry.date;
                file_row("calendar-entry", i, theme)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_place(place.clone());
                        cx.notify();
                    }))
                    .when(unit != Unit::Day, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .w(rems(4.6))
                                .text_color(rgb(theme.muted))
                                .child(format!("{}（{}）", date.format("%-m/%-d"), weekday(date))),
                        )
                    })
                    .child(
                        div()
                            .flex_none()
                            .w(rems(3.4))
                            .text_color(rgb(kind_color(entry.kind, theme)))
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
            })
            .collect();
        let is_empty = rows.is_empty();
        panel(cell_name(unit, cell), theme)
            .children(rows)
            .when(is_empty, |d| {
                d.child(muted("ここに入るものはありません", theme))
            })
    }
}

/// 出している期間の名前
fn range_name(unit: Unit, at: NaiveDate) -> String {
    match unit {
        Unit::Day => at.format("%Y年%-m月").to_string(),
        Unit::Week => {
            let first = Unit::Day.turn(at, false);
            let last = Unit::Day.turn(at, true);
            let end = if first.year() == last.year() {
                last.format("%-m月")
            } else {
                last.format("%Y年%-m月")
            };
            format!("{}〜{end}", first.format("%Y年%-m月"))
        }
        Unit::Month => at.format("%Y年").to_string(),
    }
}

/// 1マスの名前
fn cell_name(unit: Unit, (start, end): Period) -> String {
    match unit {
        Unit::Day => format!("{}（{}）", start.format("%-m/%-d"), weekday(start)),
        Unit::Week => format!("{}〜{}", start.format("%-m/%-d"), end.format("%-m/%-d")),
        Unit::Month => start.format("%-m月").to_string(),
    }
}

/// 種類の色。テーマごとに決めてある
fn kind_color(kind: Kind, theme: &Theme) -> u32 {
    theme.kinds[kind as usize]
}

/// 種類の色を、背景に percent だけまぜた薄い色。選んだマスの上でも、にごらないように、透かさずに塗る
fn tint(color: u32, theme: &Theme, percent: u32) -> u32 {
    let mix = |shift: u32| {
        let (over, under) = ((color >> shift) & 0xff, (theme.bg >> shift) & 0xff);
        ((over * percent + under * (100 - percent)) / 100) << shift
    };
    mix(16) | mix(8) | mix(0)
}
