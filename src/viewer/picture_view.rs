//! 図と画像の見せ方。ページでは全体が見えるように縮め、押すとウィンドウいっぱいに大きく出す

use super::*;

/// これより幅が広い図（rem）は、本文に合わせて縮むので「押すと大きく」と書き添える
const WIDE: f32 = 40.;

/// 大きく出している図
pub(super) struct Zoomed {
    picture: Picture,
    scroll: ScrollHandle,
    /// つかんで動かしているあいだの、直前のマウスの場所
    grab: Option<Point<Pixels>>,
}

impl Viewer {
    /// ページの中の図や画像。いつも全体が見えるように、本文の幅まで縮める。
    /// width は、書いてある幅（なければ、もとの大きさ）
    pub(super) fn render_picture(
        &self,
        picture: Picture,
        width: Option<f32>,
        ctx: &RenderCtx,
    ) -> AnyElement {
        let width = width.unwrap_or(picture.width) / 16.;
        let image = img(picture.image.clone()).w(rems(width)).max_w_full();
        let hint = (width > WIDE).then(|| {
            div()
                .text_xs()
                .text_color(rgb(self.theme.muted))
                .child("押すと大きく見られます")
        });
        let frame = div().my_3().child(image).children(hint);
        if ctx.mini {
            return frame.into_any_element();
        }
        let viewer = ctx.viewer.clone();
        frame
            .id(("picture", ctx.next_id()))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                viewer
                    .update(cx, |this, cx| {
                        this.zoomed = Some(Zoomed {
                            picture: picture.clone(),
                            scroll: ScrollHandle::new(),
                            grab: None,
                        });
                        cx.notify();
                    })
                    .ok();
            })
            .into_any_element()
    }

    /// 大きく出した図。ウィンドウより大きいときは、つかむかスクロールで動かす
    pub(super) fn render_zoomed(
        &self,
        zoomed: &Zoomed,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        let width = rems(zoomed.picture.width / 16.);
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .flex()
            .flex_col()
            .bg(rgb(theme.bg))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(rgb(theme.border))
                    .text_sm()
                    .text_color(rgb(theme.muted))
                    .child("はみ出している分は、つかむと動かせます")
                    .child(
                        small_button("close-picture", "閉じる（Esc）", theme).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.zoomed = None;
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .id("zoomed-picture")
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .overflow_scroll()
                    .track_scroll(&zoomed.scroll)
                    .cursor(CursorStyle::OpenHand)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, _| {
                            if let Some(zoomed) = &mut this.zoomed {
                                zoomed.grab = Some(event.position);
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        let Some(zoomed) = &mut this.zoomed else {
                            return;
                        };
                        if !event.dragging() {
                            zoomed.grab = None;
                        } else if let Some(last) = zoomed.grab.replace(event.position) {
                            zoomed.drag(event.position - last);
                            cx.notify();
                        }
                    }))
                    .child(
                        // 枠の幅を図に合わせて決めておく。決めないとウィンドウの幅になり、
                        // はみ出しがないことになって動かせない
                        div()
                            .w(rems(zoomed.picture.width / 16. + 2.))
                            .p_4()
                            .child(img(zoomed.picture.image.clone()).w(width)),
                    ),
            )
    }
}

impl Zoomed {
    /// 端より先には動かさない
    fn drag(&self, by: Point<Pixels>) {
        let max = self.scroll.max_offset();
        let to = self.scroll.offset() + by;
        self.scroll.set_offset(point(
            to.x.clamp(-max.width, px(0.)),
            to.y.clamp(-max.height, px(0.)),
        ));
    }
}
