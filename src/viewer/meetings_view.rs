//! 議事録の一覧と、1回分の画面。何を抜き出すかは meetings.rs にあり、ここは並べるところだけ

use super::people_view::{big_title, muted, panel};
use super::*;
use crate::meetings::{self, Minutes, count_open};

/// 一覧の1件に、決まったことをいくつまで出すか
const DECISIONS_SHOWN: usize = 2;

/// 議事録の画面を出しているあいだだけある
#[derive(PartialEq)]
pub(super) struct Meetings {
    list: Vec<Minutes>,
    /// 開いている議事録。None なら一覧
    pub(super) current: Option<PathBuf>,
    /// 「話したこと」を開いているか
    talk_open: bool,
}

impl Meetings {
    pub(super) fn load(files: &[PathBuf], current: Option<PathBuf>) -> Self {
        let list = meetings::load(files);
        // ファイルが消えていたら、一覧に戻す
        let current = current.filter(|path| list.iter().any(|m| m.path == *path));
        Meetings {
            list,
            current,
            talk_open: false,
        }
    }

    /// 読み直す。「話したこと」を開いているかは、そのまま残す
    pub(super) fn reload(&self, files: &[PathBuf]) -> Self {
        Meetings {
            talk_open: self.talk_open,
            ..Meetings::load(files, self.current.clone())
        }
    }

    fn minutes(&self) -> Option<&Minutes> {
        let path = self.current.as_ref()?;
        self.list.iter().find(|m| m.path == *path)
    }
}

impl Viewer {
    /// 議事録の一覧か、1回分の画面を開く
    pub(super) fn open_meetings(&mut self, current: Option<PathBuf>) {
        if self.meetings.as_ref().is_some_and(|m| m.current == current) {
            return;
        }
        self.remember();
        self.show_meetings(current);
    }

    pub(super) fn show_meetings(&mut self, current: Option<PathBuf>) {
        self.clear_page();
        self.meetings = Some(Meetings::load(&self.files, current));
    }

    /// 左の一覧の上に置く、議事録の一覧への入口
    pub(super) fn render_meetings_link(&self, cx: &mut Context<Self>) -> impl IntoElement {
        link_row("meetings", 0, self.meetings.is_some(), self.theme)
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_meetings(None);
                cx.notify();
            }))
            .child("議事録")
    }

    pub(super) fn render_meetings(
        &self,
        meetings: &Meetings,
        back: Option<AnyElement>,
        ctx: &RenderCtx,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let page = div()
            .id(("meetings-page", self.open_count))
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

        match meetings.minutes() {
            Some(minutes) => page
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        this.press_content(event, cx);
                        cx.notify();
                    }),
                )
                .child(self.render_minutes(column, minutes, meetings.talk_open, ctx, cx)),
            None => page.child(self.render_meetings_list(column, &meetings.list, cx)),
        }
    }

    /// 議事録の一覧。開かなくても「これだ」と分かるように、決まったことも出す
    fn render_meetings_list(&self, column: Div, list: &[Minutes], cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let column = column.child(big_title("議事録".to_string(), theme));
        if list.is_empty() {
            return column.child(muted(
                "議事録がまだありません。先頭に「種類: 議事録」と書いたファイルを置くと、ここに出ます",
                theme,
            ));
        }
        let query = self.meeting_filter.read(cx).text().to_string();
        let found: Vec<&Minutes> = list.iter().filter(|m| m.matches(&query)).collect();
        column
            .child(
                div()
                    .mt_3()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(theme.border))
                    .text_color(rgb(theme.strong))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    // Esc で、絞り込みをやめて全部出す
                    .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                        this.meeting_filter.update(cx, |input, cx| input.clear(cx));
                        this.focus_handle.focus(window);
                        cx.notify();
                    }))
                    .child(self.meeting_filter.clone()),
            )
            .when(found.is_empty(), |d| {
                d.child(muted("見つかりませんでした", theme).mt_3())
            })
            .children(
                found
                    .into_iter()
                    .enumerate()
                    .map(|(i, minutes)| self.render_meeting_row(i, minutes, cx)),
            )
    }

    fn render_meeting_row(
        &self,
        number: usize,
        minutes: &Minutes,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        let path = minutes.path.clone();
        let decisions = minutes.decisions();
        let rest = decisions.len().saturating_sub(DECISIONS_SHOWN);
        let open = count_open(minutes);
        let small = || div().flex_none().text_sm().text_color(rgb(theme.muted));
        div()
            .id(("meeting", number))
            .mt_2()
            .px_4()
            .py_2()
            .rounded_lg()
            .border_1()
            .border_color(rgb(theme.border))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(theme.hover_bg)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_meetings(Some(path.clone()));
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_3()
                    .child(
                        small()
                            .w(rems(7.25))
                            .whitespace_nowrap()
                            .child(date_label(minutes)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme.strong))
                            .child(minutes.title.clone()),
                    )
                    .when(open > 0, |d| d.child(small().child(format!("宿題 {open}")))),
            )
            .children(decisions.into_iter().take(DECISIONS_SHOWN).map(|text| {
                div()
                    .flex()
                    .gap_2()
                    .text_sm()
                    .child(div().flex_none().text_color(rgb(theme.accent)).child("•"))
                    .child(div().flex_1().min_w(px(0.)).truncate().child(text))
            }))
            .when(rest > 0, |d| {
                d.child(small().text_xs().child(format!("ほか{rest}件")))
            })
            .when(!minutes.people.is_empty(), |d| {
                d.child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(minutes.people.join("、")),
                )
            })
    }

    /// 1回分の画面。要点を上に出し、細かいやりとりは閉じておく
    fn render_minutes(
        &self,
        column: Div,
        minutes: &Minutes,
        talk_open: bool,
        ctx: &RenderCtx,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = self.theme;
        ctx.set_file(Some(minutes.path.clone()));
        let (decided, homework) = (minutes.decided(), minutes.homework());
        let (undecided, lead) = (minutes.undecided(), minutes.lead());
        let talk = minutes.talk();
        // 要点が1つもなければ、閉じておくと何も見えないので、開いて出す
        let has_points = !(decided.is_empty() && homework.is_empty() && undecided.is_empty());
        let talk_open = talk_open || !has_points;

        column
            .child(self.render_minutes_head(minutes, cx))
            .when(!lead.is_empty(), |d| {
                d.child(div().mt_3().child(self.blocks_or(&lead, "", ctx)))
            })
            .when(has_points, |d| {
                d.child(
                    panel("決まったこと".to_string(), theme).child(self.blocks_or(
                        &decided,
                        "ありません",
                        ctx,
                    )),
                )
                .child(panel("宿題".to_string(), theme).child(self.blocks_or(
                    &homework,
                    "ありません",
                    ctx,
                )))
                .child(
                    panel("まだ決めていないこと".to_string(), theme).child(self.blocks_or(
                        &undecided,
                        "ありません",
                        ctx,
                    )),
                )
            })
            .when(!talk.is_empty() && has_points, |d| {
                d.child(
                    div().flex().mt_4().child(
                        small_button(
                            "toggle-talk",
                            if talk_open {
                                "▾ 話したことを閉じる"
                            } else {
                                "▸ 話したことを開く"
                            },
                            theme,
                        )
                        .text_sm()
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(meetings) = &mut this.meetings {
                                meetings.talk_open = !meetings.talk_open;
                            }
                            // 出ている文が変わるので、選んでいた場所がずれる
                            this.selection = None;
                            this.selecting = None;
                            cx.notify();
                        })),
                    ),
                )
            })
            .when(talk_open, |d| d.child(self.blocks_or(&talk, "", ctx)))
    }

    /// 会議の名前と日付と、もとのファイルを開くボタン
    fn render_minutes_head(&self, minutes: &Minutes, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let file = minutes.path.clone();
        let source = minutes
            .source
            .as_ref()
            .map(|name| self.find_source(&minutes.path, name));
        let mut about = vec![date_label(minutes), minutes.people.join("、")];
        about.retain(|text| !text.is_empty());

        div()
            .child(big_title(minutes.title.clone(), theme))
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
                    .gap_2()
                    .mt_2()
                    .children(source.map(|source| {
                        match source {
                            Some(path) => small_button("open-talk", "元の書き起こしを開く", theme)
                                .border_1()
                                .border_color(rgb(theme.border))
                                .text_color(rgb(theme.accent))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open(path.clone());
                                    cx.notify();
                                }))
                                .into_any_element(),
                            None => muted("元の書き起こしが見つかりません", theme)
                                .text_xs()
                                .into_any_element(),
                        }
                    }))
                    .child(
                        small_button("open-minutes", "議事録のファイルを開く", theme).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.open(file.clone());
                                cx.notify();
                            }),
                        ),
                    ),
            )
    }

    /// 書き起こしのファイルを探す。議事録と同じフォルダが先で、なければ全体から
    fn find_source(&self, minutes: &Path, name: &str) -> Option<PathBuf> {
        let name = name.trim_end_matches(".md");
        let beside = minutes.with_file_name(format!("{name}.md"));
        if self.files.contains(&beside) {
            return Some(beside);
        }
        // 書き間違いで議事録そのものを指していたら、見つからなかったことにする
        self.resolve(name).filter(|path| path != minutes)
    }
}

/// 「2026/12/22（火）」。日付がなければ空
fn date_label(minutes: &Minutes) -> String {
    minutes.date.map_or(String::new(), |date| {
        format!("{}（{}）", date.format("%Y/%-m/%-d"), weekday(date))
    })
}
