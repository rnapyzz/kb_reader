//! 見出しのリスト。本文の右が空いているときに出し、押すとその見出しまでスクロールする

use super::*;

/// リストの幅（rem）
const WIDTH: f32 = 14.;
/// 本文にこれだけの幅（rem）が残らないときは、リストを出さない
const PAGE_MIN: f32 = 40.;
/// 見出しがこれより少ないページでは出さない
const LEAST: usize = 2;
/// 押したときに、見出しの上にあけるすきま（rem）
const MARGIN: f32 = 1.5;

/// 本文に出ている見出し
pub(super) struct Heading {
    pub(super) level: usize,
    pub(super) text: String,
    /// 何番目の文字のかけらか
    pub(super) piece: usize,
}

/// 見出しのリストを出すための控え
#[derive(Default)]
pub(super) struct Outline {
    /// 画面に、リストを出せる幅があるか
    has_room: bool,
    /// 上から順の見出し。本文を描くたびに作り直す
    pub(super) headings: RefCell<Vec<Heading>>,
    /// 本文のいちばん上から、それぞれの見出しまでの長さ。描いたあとに測る
    tops: Rc<RefCell<Vec<f32>>>,
    /// 最後に押した見出しと、そのときのスクロールの位置。
    /// ページの終わり近くの見出しは画面の上まで来ないので、押したものを覚えておく
    pressed: Option<(usize, f32)>,
    /// リストのスクロールの位置
    scroll: ScrollHandle,
    /// 前に描いたときの、今読んでいる見出し
    seen: Cell<Option<usize>>,
}

/// 今読んでいる見出し。line は、本文のいちばん上から、読んでいる場所までの長さ
fn reading(tops: &[f32], line: f32) -> Option<usize> {
    let above = tops.iter().rposition(|top| *top <= line);
    // 最初の見出しより上にいるときは、これから読む最初の見出し
    above.or((!tops.is_empty()).then_some(0))
}

impl Viewer {
    /// 窓の幅から、リストを出せるかを決める。描き始めに呼ぶ
    pub(super) fn measure_room(&mut self, window: &Window) {
        let all = window.viewport_size().width / window.rem_size();
        let sidebar = if self.sidebar_open {
            self.sidebar_width
        } else {
            0.
        };
        let minimap = if self.minimap_open { MINIMAP_WIDTH } else { 0. };
        self.outline.has_room = all - sidebar - minimap >= PAGE_MIN + WIDTH;
    }

    /// 見出しのリストを出すか。見出しを数えるので、本文を描いたあとに呼ぶ
    pub(super) fn has_outline(&self) -> bool {
        self.outline.has_room
            && matches!(self.document, Some(Ok(_)))
            && self.outline.headings.borrow().len() >= LEAST
    }

    /// 見出しの場所を測る。本文のあとに置くと、文字の場所が決まったあとに呼ばれる
    pub(super) fn measure_headings(&self, cx: &mut Context<Self>) -> AnyElement {
        let pieces = self.pieces.borrow();
        let headings = self.outline.headings.borrow();
        let layouts: Vec<TextLayout> = headings
            .iter()
            .filter_map(|heading| Some(pieces.get(heading.piece)?.1.clone()))
            .collect();
        let tops = self.outline.tops.clone();
        let scroll = self.scroll.clone();
        let viewer = cx.entity().downgrade();
        canvas(
            move |_, window, _| {
                let start = scroll.bounds().top() + scroll.offset().y;
                let now: Vec<f32> = layouts
                    .iter()
                    .map(|layout| (layout.bounds().top() - start).round().into())
                    .collect();
                if *tops.borrow() == now {
                    return;
                }
                tops.replace(now);
                // 測った場所で、今読んでいる見出しの印をつけ直す
                window.on_next_frame(move |_, cx| {
                    viewer.update(cx, |_, cx| cx.notify()).ok();
                });
            },
            |_, _, _, _| {},
        )
        .into_any_element()
    }

    /// 押した見出しまでスクロールする
    fn go_to_heading(&mut self, index: usize, window: &Window) {
        let Some(top) = self.outline.tops.borrow().get(index).copied() else {
            return;
        };
        let max = self.scroll.max_offset().height;
        let y = (px(top) - window.rem_size() * MARGIN).clamp(px(0.), max);
        self.scroll.set_offset(point(px(0.), -y));
        self.outline.pressed = Some((index, y.into()));
    }

    /// 今読んでいる見出し
    fn current_heading(&self, window: &Window) -> Option<usize> {
        let y: f32 = (-self.scroll.offset().y).into();
        match self.outline.pressed {
            // 押してから、まだ動かしていない
            Some((index, at)) if (at - y).abs() < 1. => Some(index),
            _ => {
                let line = y + f32::from(window.rem_size() * (MARGIN * 3.));
                reading(&self.outline.tops.borrow(), line)
            }
        }
    }

    pub(super) fn render_outline(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let headings = self.outline.headings.borrow();
        let current = self.current_heading(window);
        // 読んでいる見出しが変わったら、リストの中でも見えるところに出す
        if self.outline.seen.replace(current) != current
            && let Some(index) = current
        {
            self.outline.scroll.scroll_to_item(index);
        }
        let top_level = headings.iter().map(|h| h.level).min().unwrap_or(1);
        let rows = headings.iter().enumerate().map(|(i, heading)| {
            let depth = (heading.level - top_level).min(3);
            let is_current = current == Some(i);
            div()
                .id(("heading", i))
                .flex_none()
                .pl(rems(0.75 + depth as f32 * 0.75))
                .pr_2()
                .py(rems(0.2))
                .border_l_2()
                .border_color(rgb(if is_current {
                    theme.accent
                } else {
                    theme.border
                }))
                .text_color(rgb(if is_current {
                    theme.strong
                } else {
                    theme.muted
                }))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme.hover_bg)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.go_to_heading(i, window);
                    cx.notify();
                }))
                .child(heading.text.clone())
        });
        div()
            .w(rems(WIDTH))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            // 上は、ミニマップを開くボタンの分をあける
            .pt(rems(2.5))
            .pb_3()
            .px_2()
            .text_xs()
            .child(
                div()
                    .flex_none()
                    .pb_2()
                    .text_color(rgb(theme.muted))
                    .child("見出し"),
            )
            .child(
                div()
                    // ページごとに、いちばん上から出す
                    .id(("outline", self.open_count))
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.outline.scroll)
                    .children(rows),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::reading;

    #[test]
    fn 読んでいる場所より上で_いちばん近い見出しを選ぶ() {
        let tops = [100., 300., 900.];
        assert_eq!(reading(&tops, 50.), Some(0));
        assert_eq!(reading(&tops, 100.), Some(0));
        assert_eq!(reading(&tops, 899.), Some(1));
        assert_eq!(reading(&tops, 5000.), Some(2));
        assert_eq!(reading(&[], 100.), None);
    }
}
