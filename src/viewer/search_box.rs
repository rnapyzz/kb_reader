//! 検索の窓。Cmd(Ctrl)+P で開き、打つたびに候補を絞る

use gpui::{Subscription, hsla};

use super::*;
use crate::input::{Next, Previous};
use crate::search::{Found, Hit, Index, Results};

/// 検索の窓。開いているあいだだけある
pub(super) struct SearchBox {
    input: Entity<TextInput>,
    index: Index,
    /// 前に探したときの文字。カーソルを動かしただけのときに、探し直さないため
    query: String,
    results: Results,
    /// 上下キーで選んでいる候補の番号
    chosen: usize,
    scroll: ScrollHandle,
    /// 入力欄が変わったら知らせてもらう約束。捨てると、知らせが来なくなる
    _on_change: Subscription,
}

impl Viewer {
    /// 検索の窓を開く。開いていれば閉じる
    pub(super) fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_some() {
            self.close_search(window, cx);
            return;
        }
        self.settings_open = false;
        self.memo_open = false;
        let index = Index::load(&self.files);
        let input = cx.new(|cx| TextInput::new("ページの名前や、本文のことば", cx));
        input.read(cx).focus_handle.focus(window);
        self.search = Some(SearchBox {
            results: index.search(""),
            index,
            query: String::new(),
            chosen: 0,
            scroll: ScrollHandle::new(),
            _on_change: cx.observe(&input, |this, input, cx| {
                let Some(search) = &mut this.search else {
                    return;
                };
                let query = input.read(cx).text();
                if search.query != query {
                    search.query = query.to_string();
                    search.results = search.index.search(query);
                    search.chosen = 0;
                    search.scroll.set_offset(Point::default());
                    cx.notify();
                }
            }),
            input,
        });
    }

    /// 窓を閉じる。書きかけの付箋があれば、そこに戻る
    pub(super) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search = None;
        self.focus_back(window, cx);
    }

    /// 窓を閉じたあとの、キーの行き先。付箋を書きかけなら、その続きに戻す
    pub(super) fn focus_back(&self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.draft {
            Some(draft) => draft.input.read(cx).focus_handle.focus(window),
            None => self.focus_handle.focus(window),
        }
    }

    /// 選んでいる候補を、上下に動かす。端まで行ったら、反対の端に回る
    fn move_choice(&mut self, down: bool) {
        let Some(search) = &mut self.search else {
            return;
        };
        let count = search.results.hits.len();
        if count == 0 {
            return;
        }
        search.chosen = (search.chosen + if down { 1 } else { count - 1 }) % count;
        // 一覧には見出しの行もまざっているので、その分をずらす
        let titles = search.results.titles;
        let headings = usize::from(titles > 0) + usize::from(search.chosen >= titles);
        search.scroll.scroll_to_item(search.chosen + headings);
    }

    /// 候補を開く。本文が合ったものなら、その場所まで飛ぶ
    fn open_hit(&mut self, number: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hit) = self
            .search
            .as_ref()
            .and_then(|s| s.results.hits.get(number).cloned())
        else {
            return;
        };
        self.close_search(window, cx);
        self.open(hit.path);
        // 外した付箋の中で見つかったときも飛べるように、全部出しておく
        self.show_done_notes = hit.found.is_some();
        self.jump = hit.found;
    }

    /// 見つけた場所までスクロールして、選んだ状態にする（色がつくので、どこか分かる）。
    /// 文字の場所は一度描かないと分からないので、描いたあとに呼ぶ
    pub(super) fn finish_jump(&mut self) {
        let (Some(Found { line, range, .. }), Some(Ok(doc))) = (self.jump.take(), &self.document)
        else {
            return;
        };
        let pieces = self.pieces.borrow();
        // ページの名前を本文の上に足しているときは、かけらが1つ多い
        let Some(piece) = (pieces.len() + line).checked_sub(doc.lines().len()) else {
            return;
        };
        let Some((content, layout)) = pieces.get(piece) else {
            return;
        };
        // 探したあとにファイルが変わって、場所がずれたとき
        if content.text.get(range.clone()).is_none() {
            return;
        }
        if let Some(place) = layout.position_for_index(range.start) {
            // 画面の上から3分の1のところに来るようにする
            let bounds = self.scroll.bounds();
            let target = bounds.top() + bounds.size.height / 3.;
            let max = self.scroll.max_offset().height;
            let y = (self.scroll.offset().y - (place.y - target)).clamp(-max, px(0.));
            self.scroll.set_offset(point(px(0.), y));
        }
        let at = |byte| Position { piece, byte };
        self.selection = Some(Selection {
            anchor: at(range.start),
            head: at(range.end),
        });
    }

    pub(super) fn render_search(
        &self,
        search: &SearchBox,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        let results = &search.results;
        let heading = |text: &'static str| {
            div()
                .px_3()
                .pt_2()
                .pb_1()
                .text_xs()
                .text_color(rgb(theme.muted))
                .child(text)
                .into_any_element()
        };
        let is_blank = search.query.trim().is_empty();

        let mut rows = Vec::new();
        for (i, hit) in results.hits.iter().enumerate() {
            if i == 0 && results.titles > 0 {
                rows.push(heading(if is_blank {
                    "最近変えたページ"
                } else {
                    "ページの名前"
                }));
            }
            if i == results.titles {
                rows.push(heading("本文"));
            }
            rows.push(
                hit_row(i, hit, i == search.chosen, theme)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_hit(i, window, cx);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        if results.hits.is_empty() {
            rows.push(heading("見つかりませんでした"));
        }
        if results.hidden > 0 {
            rows.push(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(format!("ほか{}件。ことばを足すと絞れます", results.hidden))
                    .into_any_element(),
            );
        }

        // 後ろの画面を少し暗くして、窓の外を押したら閉じる
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(hsla(0., 0., 0., 0.35))
            .flex()
            .justify_center()
            .items_start()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_search(window, cx);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .mt(rems(4.))
                    .w(rems(44.))
                    .max_w(relative(0.9))
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(theme.border))
                    .bg(rgb(theme.sidebar_bg))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_action(cx.listener(|this, _: &Previous, _, cx| {
                        this.move_choice(false);
                        cx.notify();
                    }))
                    .on_action(cx.listener(|this, _: &Next, _, cx| {
                        this.move_choice(true);
                        cx.notify();
                    }))
                    .on_action(cx.listener(|this, _: &Submit, window, cx| {
                        // 変換を決める Enter では開かない
                        if let Some(search) = &this.search
                            && !search.input.read(cx).is_composing()
                        {
                            this.open_hit(search.chosen, window, cx);
                            cx.notify();
                        }
                    }))
                    .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                        this.close_search(window, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .px_3()
                            .py_2()
                            .border_b_1()
                            .border_color(rgb(theme.border))
                            .text_color(rgb(theme.strong))
                            .child(search.input.clone()),
                    )
                    .child(
                        div()
                            .id("search-results")
                            .max_h(rems(28.))
                            .overflow_y_scroll()
                            .track_scroll(&search.scroll)
                            .pb_2()
                            .children(rows),
                    ),
            )
    }
}

/// 候補1つ。1行目は名前とフォルダ、本文が合ったものは2行目に前後の文
fn hit_row(
    number: usize,
    hit: &Hit,
    is_chosen: bool,
    theme: &'static Theme,
) -> gpui::Stateful<Div> {
    let mark = HighlightStyle {
        color: Some(color(theme.accent)),
        font_weight: Some(FontWeight::BOLD),
        ..Default::default()
    };
    div()
        .id(("hit", number))
        .mx_1()
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .when(is_chosen, |d| d.bg(rgb(theme.selected_bg)))
        .hover(|s| s.bg(rgb(theme.hover_bg)))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap_3()
                .text_sm()
                .child(
                    div()
                        .flex_none()
                        .max_w(relative(0.6))
                        .truncate()
                        .text_color(rgb(theme.strong))
                        .child(hit.title.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(hit.folder.clone()),
                ),
        )
        .children(hit.found.as_ref().map(|found| {
            let marks = found.marks.iter().map(|range| (range.clone(), mark));
            div()
                .truncate()
                .text_xs()
                .text_color(rgb(theme.text))
                .child(StyledText::new(found.snippet.clone()).with_highlights(marks))
        }))
}
