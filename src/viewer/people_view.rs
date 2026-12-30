//! メンバーの一覧と、1人分の画面。何を抜き出すかは people.rs にあり、ここは並べるところだけ

use super::*;
use crate::people::{self, Goal, Person, count_items, days_since, first_line};

/// これまでの1on1を、いくつまで出すか
const PAST_SHOWN: usize = 5;

/// 1人分の画面の、2つの面
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tab {
    /// 1on1の前に見るもの
    OneOnOne,
    /// その人のこと
    Profile,
}

/// 開いている人（`プロフィール.md` の場所）と、面
pub(super) type Current = (PathBuf, Tab);

/// メンバーの画面を出しているあいだだけある
#[derive(PartialEq)]
pub(super) struct People {
    pub(super) list: Vec<Person>,
    /// 開いている人。None なら一覧
    pub(super) current: Option<Current>,
    /// 開いている人の名前が出てくるページ
    mentions: Vec<PathBuf>,
}

impl People {
    fn new(list: Vec<Person>, files: &[PathBuf], current: Option<Current>) -> Self {
        // ファイルが消えていたら、一覧に戻す
        let current = current.filter(|(path, _)| list.iter().any(|p| p.path == *path));
        let mut people = People {
            list,
            current,
            mentions: Vec::new(),
        };
        if let Some((person, _)) = people.person() {
            people.mentions = people::mentions(person, files);
        }
        people
    }

    fn person(&self) -> Option<(&Person, Tab)> {
        let (path, tab) = self.current.as_ref()?;
        let person = self.list.iter().find(|p| p.path == *path)?;
        Some((person, *tab))
    }

    /// 今見ている面の、もとのファイル。付箋を貼る先になる
    pub(super) fn page(&self) -> Option<&PathBuf> {
        let (person, tab) = self.person()?;
        match (&person.record, tab) {
            (Some((record, _)), Tab::OneOnOne) => Some(record),
            _ => Some(&person.path),
        }
    }
}

impl Viewer {
    /// メンバーの一覧か、1人分の画面を開く
    pub(super) fn open_people(&mut self, current: Option<Current>) {
        if self.people.as_ref().is_some_and(|p| p.current == current) {
            return;
        }
        self.remember();
        self.show_people(current);
    }

    pub(super) fn show_people(&mut self, current: Option<Current>) {
        self.clear_page();
        self.people = Some(self.load_people(current));
    }

    /// メンバーを読んで、自分で決めた順に並べる
    pub(super) fn load_people(&self, current: Option<Current>) -> People {
        let mut list = people::load(&self.files, Local::now().date_naive());
        order::arrange(&mut list, &self.people_order, |p| self.key(&p.path));
        People::new(list, &self.files, current)
    }

    /// 左の一覧の上に置く、メンバーの一覧への入口
    pub(super) fn render_people_link(&self, cx: &mut Context<Self>) -> impl IntoElement {
        link_row("people", 0, self.people.is_some(), self.theme)
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_people(None);
                cx.notify();
            }))
            .child("メンバー")
    }

    pub(super) fn render_people(
        &self,
        people: &People,
        back: Option<AnyElement>,
        ctx: &RenderCtx,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let today = Local::now().date_naive();
        let page = div()
            .id(("people-page", self.open_count))
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .line_height(relative(1.6));
        let column = div()
            .w_full()
            .max_w(rems(PROJECTS_WIDTH))
            .px_8()
            .py_6()
            .children(back.map(|back| div().flex().pb_2().child(back)));

        match people.person() {
            Some((person, tab)) => page
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        this.press_content(event, cx);
                        cx.notify();
                    }),
                )
                .child(
                    column
                        .child(self.render_person_head(person, tab, today, cx))
                        .child(match tab {
                            Tab::OneOnOne => {
                                let record = person.record.as_ref();
                                let checked = record.map(|(path, _)| self.checked_in(path));
                                self.render_one_on_one(
                                    person,
                                    &checked.unwrap_or_default(),
                                    today,
                                    ctx,
                                    cx,
                                )
                            }
                            Tab::Profile => {
                                self.render_profile(person, &people.mentions, today, ctx, cx)
                            }
                        }),
                ),
            None => page.child(self.render_people_list(column, &people.list, today, cx)),
        }
    }

    /// メンバーの一覧。1人1行
    fn render_people_list(
        &self,
        column: Div,
        list: &[Person],
        today: NaiveDate,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = self.theme;
        column
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_3()
                    .child(big_title("メンバー".to_string(), theme))
                    .when(list.len() > 1, |d| {
                        d.child(self.order_hint(List::People, "1on1があいた順に戻す", cx))
                    }),
            )
            .when(list.is_empty(), |d| {
                d.child(muted("メンバーがまだいません。1人につき1つフォルダを作り、「種類: メンバー」と書いた プロフィール.md と、1on1.md を置くと、ここに出ます", theme))
            })
            .children(list.iter().enumerate().map(|(i, person)| {
                let path = person.path.clone();
                let last = person.last(today);
                let is_long = person.is_quiet(today);
                let last = match last {
                    Some(last) => format!("前回 {}", days_since(last, today)),
                    None => "1on1はまだ".to_string(),
                };
                let count = |label: &str, count: usize| {
                    div()
                        .flex_none()
                        .w(rems(6.))
                        .text_color(rgb(theme.muted))
                        .when(count > 0, |d| d.child(format!("{label} {count}")))
                };
                let row = div()
                    .id(("person", i))
                    .flex()
                    .items_baseline()
                    .gap_3()
                    .mt_2()
                    .px_4()
                    .py_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(theme.border))
                    .text_sm()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(theme.hover_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_people(Some((path.clone(), Tab::OneOnOne)));
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_none()
                            .w(rems(9.))
                            .truncate()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme.strong))
                            .child(person.name.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .child(person.role.clone()),
                    )
                    .child(count("話すこと", count_items(&person.topics(&[]))))
                    .child(count("約束", count_items(&person.promises(&[]))))
                    .child(
                        div()
                            .flex_none()
                            .w(rems(6.))
                            .text_color(rgb(if is_long { theme.heading } else { theme.muted }))
                            .when(is_long, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .child(last),
                    );
                let key = self.key(&person.path);
                    let moved = |this: &mut Self, from: &str, to: &str| {
                        this.move_item(List::People, from, to)
                    };
                    self.sortable(row, (0, i), key, &person.name, moved, cx)
            }))
    }

    /// 名前と、面の切り替え
    fn render_person_head(
        &self,
        person: &Person,
        tab: Tab,
        today: NaiveDate,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = self.theme;
        let tab_button = |id: &'static str, label: &'static str, to: Tab| {
            let path = person.path.clone();
            div()
                .id(id)
                .px_3()
                .py_1()
                .cursor_pointer()
                .border_b_2()
                .border_color(rgb(if tab == to { theme.accent } else { theme.bg }))
                .text_color(rgb(if tab == to { theme.strong } else { theme.muted }))
                .hover(|s| s.text_color(rgb(theme.strong)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    // 面の切り替えは「戻る」に数えない
                    this.show_people(Some((path.clone(), to)));
                    cx.notify();
                }))
                .child(label)
        };
        let (label, file) = match (tab, &person.record) {
            (Tab::OneOnOne, Some((record, _))) => ("1on1.md を開く", record.clone()),
            _ => ("プロフィール.md を開く", person.path.clone()),
        };
        let mut about = vec![person.role.clone()];
        if let Some(last) = person.last(today) {
            about.push(format!("前回の1on1は{}", days_since(last, today)));
        }
        about.retain(|text| !text.is_empty());

        div()
            .child(big_title(person.name.clone(), theme))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(theme.muted))
                    .child(about.join("　")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .mt_3()
                    .border_b_1()
                    .border_color(rgb(theme.border))
                    .child(tab_button("tab-1on1", "1on1", Tab::OneOnOne))
                    .child(tab_button("tab-profile", "その人のこと", Tab::Profile))
                    .child(div().flex_1())
                    .child(
                        small_button("open-source", label, theme).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.open(file.clone());
                                cx.notify();
                            },
                        )),
                    ),
            )
    }

    /// 1on1の前に見る面。いちばん上に、前回話したことと、次に話すことを並べる
    fn render_one_on_one(
        &self,
        person: &Person,
        checked: &[usize],
        today: NaiveDate,
        ctx: &RenderCtx,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = self.theme;
        let meetings = person.meetings(today);
        let last = meetings.first();
        let last_title = match last {
            Some(last) => format!(
                "前回の1on1　{}（{}）",
                last.date.format("%-m/%-d"),
                days_since(last.date, today)
            ),
            None => "前回の1on1".to_string(),
        };
        let talks = person.talks_since(last.map(|last| last.date));
        let goals = person.goals();
        let record = person.record.as_ref().map(|(path, _)| path.clone());
        // 会話のメモだけは、プロフィール.md から来ている
        let talks = (!talks.is_empty()).then(|| {
            ctx.set_file(Some(person.path.clone()));
            panel("前回のあとに、1on1の外で話したこと".to_string(), theme)
                .child(self.blocks_or(&talks, "", ctx))
        });
        ctx.set_file(record);

        div()
            .child(
                div()
                    .w_full()
                    .flex()
                    .justify_between()
                    .child(
                        panel(last_title, theme)
                            .w(relative(0.49))
                            .flex_none()
                            .child(self.blocks_or(
                                last.map_or(&[], |last| &last.blocks),
                                "まだ記録がありません",
                                ctx,
                            )),
                    )
                    .child(
                        panel("次に話すこと".to_string(), theme)
                            .w(relative(0.49))
                            .flex_none()
                            .child(self.blocks_or(&person.topics(checked), "まだありません", ctx)),
                    ),
            )
            .child(
                panel("終わっていない約束".to_string(), theme).child(self.blocks_or(
                    &person.promises(checked),
                    "ありません",
                    ctx,
                )),
            )
            .children(talks)
            .when(!goals.is_empty(), |d| {
                d.child(
                    panel("目標".to_string(), theme)
                        .children(goals.iter().map(|goal| goal_line(goal, today, theme))),
                )
            })
            .when(meetings.len() > 1, |d| {
                let file = person.record.as_ref().map(|(path, _)| path.clone());
                let past = meetings.iter().skip(1).take(PAST_SHOWN).enumerate();
                d.child(
                    panel("これまでの1on1".to_string(), theme).children(past.map(
                        |(i, meeting)| {
                            let file = file.clone();
                            file_row("past", i, theme)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(file) = &file {
                                        this.open(file.clone());
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .flex_none()
                                        .w(rems(5.5))
                                        .text_color(rgb(theme.muted))
                                        .child(meeting.date.format("%Y/%-m/%-d").to_string()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .truncate()
                                        .child(first_line(&meeting.blocks)),
                                )
                        },
                    )),
                )
            })
    }

    /// その人のことの面。目標を上に出し、あとはファイルに書いてある順
    fn render_profile(
        &self,
        person: &Person,
        mentions: &[PathBuf],
        today: NaiveDate,
        ctx: &RenderCtx,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = self.theme;
        ctx.set_file(Some(person.path.clone()));
        let (goals, lead) = (person.goals(), person.goals_lead());
        let empty = if goals.is_empty() && lead.is_empty() {
            "プロフィール.md に、まだ何も書いてありません"
        } else {
            ""
        };
        div()
            .when(!goals.is_empty() || !lead.is_empty(), |d| {
                d.child(
                    panel("目標".to_string(), theme)
                        .when(!lead.is_empty(), |d| {
                            d.child(self.blocks_or(&lead, "", ctx))
                        })
                        .children(goals.iter().map(|goal| {
                            div()
                                .pb_2()
                                .child(goal_line(goal, today, theme))
                                .child(div().pl_4().child(self.blocks_or(&goal.blocks, "", ctx)))
                        })),
                )
            })
            .child(self.blocks_or(&person.about(), empty, ctx))
            .when(!mentions.is_empty(), |d| {
                d.child(panel("名前が出てくるページ".to_string(), theme).children(
                    mentions.iter().enumerate().map(|(i, path)| {
                        let file = path.clone();
                        let shown = self
                            .root
                            .as_ref()
                            .and_then(|root| path.strip_prefix(root).ok())
                            .unwrap_or(path)
                            .with_extension("");
                        file_row("mention", i, theme)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open(file.clone());
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .child(shown.to_string_lossy().into_owned()),
                            )
                    }),
                ))
            })
    }

    /// 抜き出したブロックを並べる。1つもなければ、代わりのことばを出す
    pub(super) fn blocks_or(&self, blocks: &[&Block], empty: &'static str, ctx: &RenderCtx) -> Div {
        if blocks.is_empty() {
            return div().when(!empty.is_empty(), |d| d.child(muted(empty, self.theme)));
        }
        div().children(blocks.iter().enumerate().map(|(i, block)| {
            let prev = i.checked_sub(1).map(|i| blocks[i]);
            self.render_block(block, prev, ctx)
        }))
    }
}

pub(super) fn big_title(text: String, theme: &Theme) -> Div {
    div()
        .text_2xl()
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(theme.heading))
        .child(text)
}

pub(super) fn muted(text: &'static str, theme: &Theme) -> Div {
    div().text_sm().text_color(rgb(theme.muted)).child(text)
}

/// 見出しのついた枠
pub(super) fn panel(title: String, theme: &Theme) -> Div {
    div()
        .mt_3()
        .px_4()
        .py_3()
        .rounded_lg()
        .border_1()
        .border_color(rgb(theme.border))
        .child(
            div()
                .pb_1()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme.heading))
                .child(title),
        )
}

/// 押すとファイルを開く1行
pub(super) fn file_row(
    name: &'static str,
    number: usize,
    theme: &'static Theme,
) -> gpui::Stateful<Div> {
    div()
        .id((name, number))
        .flex()
        .gap_3()
        .px_2()
        .py(rems(0.2))
        .rounded_md()
        .text_sm()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(theme.hover_bg)))
}

/// 目標の名前と、進みと、期限
fn goal_line(goal: &Goal, today: NaiveDate, theme: &'static Theme) -> Div {
    let deadline = goal.deadline.map(|date| {
        let (left, is_near) = days_left(date, today);
        div()
            .flex_none()
            .when(is_near, |d| {
                d.text_color(rgb(theme.heading))
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .child(format!("{}（{left}）", date.format("%-m/%-d")))
    });
    div()
        .flex()
        .items_center()
        .gap_4()
        .py(rems(0.2))
        .text_xs()
        .text_color(rgb(theme.muted))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme.strong))
                .child(goal.name.to_string()),
        )
        .when(goal.steps.1 > 0, |d| d.child(progress(goal.steps, theme)))
        .children(deadline)
}
