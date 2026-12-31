//! 朝に見る「今日」の画面。何を集めるかは today.rs にあり、ここは並べるところだけ

use super::people_view::{Tab, big_title, file_row, muted, panel};
use super::*;
use crate::meetings::{self, Minutes};
use crate::people::{self, Person, days_since};
use crate::today::{Owner, Promise, Source, Today};

/// 約束の期限が、あと何日になったら目立たせるか
const SOON: i64 = 3;

impl Viewer {
    /// メンバー、プロジェクト、議事録を読む。設定で隠しているものの分は、空にする
    pub(super) fn load_records(&self) -> (Vec<Person>, Vec<Project>, Vec<Minutes>) {
        let today = Local::now().date_naive();
        // ファイルを渡さなければ、1つも見つからない
        let files = |menu| {
            if self.shows(menu) {
                self.files.as_slice()
            } else {
                &[]
            }
        };
        (
            people::load(files(Menu::People), today),
            projects::load(files(Menu::Projects)),
            meetings::load(files(Menu::Meetings)),
        )
    }

    /// 今日の画面に出すものを、ファイルから集め直す
    pub(super) fn load_today(&self) -> Today {
        let (people, projects, meetings) = self.load_records();
        let today = Local::now().date_naive();
        Today::collect(&people, &projects, &meetings, today, |file| {
            self.checked_in(file)
        })
    }

    pub(super) fn open_today(&mut self) {
        if self.today.is_none() {
            self.remember();
            self.show_today();
        }
    }

    pub(super) fn show_today(&mut self) {
        self.clear_page();
        self.today = Some(self.load_today());
    }

    pub(super) fn render_today(
        &self,
        found: &Today,
        back: Option<AnyElement>,
        ctx: &RenderCtx,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = self.theme;
        let today = Local::now().date_naive();
        let weekday = weekday(today);
        let notes: usize = self.note_files.iter().map(|file| file.open).sum();

        let mut promises = Vec::new();
        for (title, list) in [
            ("自分が約束したこと", &found.mine),
            ("相手が約束したこと", &found.theirs),
        ] {
            if !list.is_empty() {
                let rows: Vec<AnyElement> = list
                    .iter()
                    .map(|promise| self.render_promise(promise, today, ctx, cx))
                    .collect();
                promises.push(panel(title.to_string(), theme).children(rows));
            }
        }

        div()
            .id(("today-page", self.open_count))
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .line_height(relative(1.6))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.press_content(event, cx);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w_full()
                    .max_w(rems(PROJECTS_WIDTH))
                    .px_8()
                    .py_6()
                    .children(back.map(|back| div().flex().pb_2().child(back)))
                    .child(big_title(
                        format!("今日　{}（{weekday}）", today.format("%-m/%-d")),
                        theme,
                    ))
                    .when(found.is_empty() && notes == 0, |d| {
                        d.child(muted(
                            "約束も、近い期限も、たまっている付箋もありません",
                            theme,
                        ))
                    })
                    .children(promises)
                    .when(!found.deadlines.is_empty(), |d| {
                        d.child(
                            panel("期限が近い目標とプロジェクト".to_string(), theme)
                                .children(self.render_deadlines(found, today, cx)),
                        )
                    })
                    .when(!found.quiet.is_empty(), |d| {
                        d.child(
                            panel("しばらく1on1をしていない人".to_string(), theme)
                                .children(self.render_quiet(found, today, cx)),
                        )
                    })
                    .when(notes > 0, |d| {
                        let open = self.note_files.iter().filter(|file| file.open > 0);
                        d.child(panel("たまっている付箋".to_string(), theme).children(
                            open.enumerate().map(|(i, file)| {
                                let path = file.path.clone();
                                let place = if file.is_private {
                                    "（01-private）"
                                } else {
                                    ""
                                };
                                file_row("today-notes", i, theme)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open(path.clone());
                                        cx.notify();
                                    }))
                                    .child(format!("{}枚を見る{place}", file.open))
                            }),
                        ))
                    }),
            )
    }

    /// 約束1つ分。チェックはここからつけられて、名前を押すと、その人の1on1か議事録の画面が開く
    fn render_promise(
        &self,
        promise: &Promise,
        today: NaiveDate,
        ctx: &RenderCtx,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        ctx.set_file(Some(promise.file.clone()));
        let marker = Marker::Task(promise.done);
        let mark = if promise.done { "☑" } else { "☐" };
        let due = promise.due.filter(|_| !promise.done).map(|date| {
            let is_soon = (date - today).num_days() <= SOON;
            div()
                .flex_none()
                .text_sm()
                .text_color(rgb(if is_soon { theme.heading } else { theme.muted }))
                .when(is_soon, |d| d.font_weight(FontWeight::SEMIBOLD))
                .child(days_left(date, today).0)
        });
        let source = promise.source.clone();
        // AIに伝えるときに、どこの話かも分かるように、書いてあるファイルをつける
        let copied = format!(
            "「{}」（{}、{}）",
            markdown::inline(&promise.shown).0,
            promise.name,
            self.key(&promise.file)
        );
        let copy = self.copy_button(("copy-promise", ctx.next_id()), copied, cx);
        div()
            .flex()
            .gap_2()
            .pb_1()
            .child(self.render_mark(mark.to_string(), &marker, promise.at, &promise.text, ctx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .when(promise.done, |d| {
                        d.text_color(rgb(theme.muted)).line_through()
                    })
                    .child(self.rich_text(&promise.shown, ctx, "\n", "- ".to_string())),
            )
            .children(due)
            .child(copy)
            .child(
                div()
                    .id(("promise-person", ctx.next_id()))
                    .flex_none()
                    .w(rems(8.))
                    .truncate()
                    .text_sm()
                    .text_color(rgb(theme.accent))
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(theme.strong)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match &source {
                            Source::Person(path) => {
                                this.open_people(Some((path.clone(), Tab::OneOnOne)))
                            }
                            Source::Meeting(path) => this.open_meetings(Some(path.clone())),
                        }
                        cx.notify();
                    }))
                    .child(promise.name.clone()),
            )
            .into_any_element()
    }

    fn render_deadlines(
        &self,
        found: &Today,
        today: NaiveDate,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = self.theme;
        let row = |(i, near): (usize, &crate::today::Near)| {
            let owner = near.owner.clone();
            let label = match &near.owner {
                Owner::Person(name, _) => name.clone(),
                Owner::Project(_) => "プロジェクト".to_string(),
            };
            let copied = match &near.owner {
                Owner::Person(name, path) => {
                    format!("「{}」（{name}、{}）", near.title, self.key(path))
                }
                Owner::Project(_) => near.title.clone(),
            };
            let copy = self.copy_button(("copy-near", i), copied, cx);
            file_row("near", i, theme)
                .items_center()
                .on_click(cx.listener(move |this, _, _, cx| {
                    match &owner {
                        Owner::Person(_, path) => {
                            this.open_people(Some((path.clone(), Tab::Profile)))
                        }
                        Owner::Project(path) => this.open(path.clone()),
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .child(near.title.clone()),
                )
                .when(near.steps.1 > 0, |d| {
                    d.child(
                        progress(near.steps, theme)
                            .text_xs()
                            .text_color(rgb(theme.muted)),
                    )
                })
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(theme.heading))
                        .child(format!(
                            "{}（{}）",
                            near.date.format("%-m/%-d"),
                            days_left(near.date, today).0
                        )),
                )
                .child(copy)
                .child(
                    div()
                        .flex_none()
                        .w(rems(8.))
                        .truncate()
                        .text_color(rgb(theme.muted))
                        .child(label),
                )
                .into_any_element()
        };
        found.deadlines.iter().enumerate().map(row).collect()
    }

    fn render_quiet(
        &self,
        found: &Today,
        today: NaiveDate,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = self.theme;
        let row = |(i, quiet): (usize, &crate::today::Quiet)| {
            let person = quiet.person.clone();
            let last = match quiet.last {
                Some(last) => format!("前回 {}", days_since(last, today)),
                None => "1on1はまだ".to_string(),
            };
            file_row("quiet", i, theme)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_people(Some((person.clone(), Tab::OneOnOne)));
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .child(quiet.name.clone()),
                )
                .child(div().flex_none().text_color(rgb(theme.muted)).child(last))
                .into_any_element()
        };
        found.quiet.iter().enumerate().map(row).collect()
    }
}
