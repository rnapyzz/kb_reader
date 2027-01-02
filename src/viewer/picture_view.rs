//! 図と画像の見せ方。ページでは全体が見えるように縮め、押すとウィンドウいっぱいに大きく出す

use super::*;

/// これより幅が広い図（rem）は、本文に合わせて縮むので「押すと大きく」と書き添える
const WIDE: f32 = 40.;

/// 大きく出したときの、上の帯の高さと、図のまわりの余白（rem）
const BAR: f32 = 2.5;
const MARGIN: f32 = 1.;
/// ボタンやキーで1回に変える倍率
const STEP: f32 = 1.25;
/// 倍率の下限・上限。ウィンドウに合わせた倍率がこの外になるときは、そこまで広げる
const SCALE_MIN: f32 = 0.1;
const SCALE_MAX: f32 = 8.;

/// 大きく出している図
pub(super) struct Zoomed {
    picture: Picture,
    look: Look,
    /// つかんで動かしているあいだの、直前のマウスの場所
    grab: Option<Point<Pixels>>,
}

/// 図の大きさと場所。長さはどれも、画面の上での大きさ（px）
#[derive(Clone, Copy, Default)]
struct Look {
    /// もとの大きさの何倍か。None なら、ウィンドウにちょうど収まる大きさ
    scale: Option<f32>,
    /// 図のまん中が、置き場所のまん中からどれだけずれているか
    shift: Point<f32>,
}

/// 図の置き場所（余白を除いた分）と、図のもとの大きさ
#[derive(Clone, Copy)]
struct Room {
    area: Size<f32>,
    picture: Size<f32>,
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
                            look: Look::default(),
                            grab: None,
                        });
                        cx.notify();
                    })
                    .ok();
            })
            .into_any_element()
    }

    /// 大きく出した図。はじめはウィンドウに収まる大きさで、そこから拡大・縮小できる
    pub(super) fn render_zoomed(
        &self,
        zoomed: &Zoomed,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        let room = zoomed.room(window);
        let look = zoomed.look.kept(room);
        let scale = look.scale(room);
        let shown = room.picture.map(|side| side * scale);
        let margin = f32::from(window.rem_size()) * MARGIN;
        let corner = |area: f32, shown: f32, shift: f32| px(margin + (area - shown) / 2. + shift);

        let fit = look.scale.is_none();
        let on = |button: gpui::Stateful<Div>, on: bool| {
            button.when(on, |d| {
                d.bg(rgb(theme.selected_bg)).text_color(rgb(theme.strong))
            })
        };
        let bar = div()
            .flex()
            .flex_none()
            .h(rems(BAR))
            .items_center()
            .gap_1()
            .px_4()
            .border_b_1()
            .border_color(rgb(theme.border))
            .text_color(rgb(theme.muted))
            .child(
                small_button("picture-smaller", "縮小", theme)
                    .on_click(cx.listener(|this, _, window, cx| this.step_picture(-1, window, cx))),
            )
            .child(
                div()
                    .w(rems(3.))
                    .flex_none()
                    .text_center()
                    .text_xs()
                    .child(format!("{:.0}%", scale * 100.)),
            )
            .child(
                small_button("picture-larger", "拡大", theme)
                    .on_click(cx.listener(|this, _, window, cx| this.step_picture(1, window, cx))),
            )
            .child(
                on(
                    small_button("picture-fit", "ウィンドウに合わせる", theme),
                    fit,
                )
                .on_click(cx.listener(|this, _, _, cx| this.fit_picture(cx))),
            )
            .child(
                on(
                    small_button("picture-real", "もとの大きさ", theme),
                    look.scale == Some(1.),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.scale_picture(|_| 1., None, window, cx);
                })),
            )
            .child(div().flex_1())
            .child(
                small_button("close-picture", "閉じる（Esc）", theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.zoomed = None;
                        cx.notify();
                    },
                )),
            );

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .flex()
            .flex_col()
            .bg(rgb(theme.bg))
            .child(bar)
            .child(
                div()
                    .id("zoomed-picture")
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .overflow_hidden()
                    .cursor(if look.moves(room) {
                        CursorStyle::OpenHand
                    } else {
                        CursorStyle::Arrow
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, _| {
                            if let Some(zoomed) = &mut this.zoomed {
                                zoomed.grab = Some(event.position);
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                        let Some(zoomed) = &mut this.zoomed else {
                            return;
                        };
                        if !event.dragging() {
                            zoomed.grab = None;
                        } else if let Some(last) = zoomed.grab.replace(event.position) {
                            zoomed.slide(event.position - last, window);
                            cx.notify();
                        }
                    }))
                    .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                        let by = event.delta.pixel_delta(window.line_height());
                        if event.modifiers.secondary() {
                            // マウスのあるところを中心に、回した分だけ変える
                            let times = (f32::from(by.y) * 0.004).clamp(-0.5, 0.5).exp();
                            this.scale_picture(|s| s * times, Some(event.position), window, cx);
                        } else if let Some(zoomed) = &mut this.zoomed {
                            zoomed.slide(by, window);
                            cx.notify();
                        }
                    }))
                    .child(
                        img(zoomed.picture.image.clone())
                            .absolute()
                            .left(corner(room.area.width, shown.width, look.shift.x))
                            .top(corner(room.area.height, shown.height, look.shift.y))
                            .w(px(shown.width))
                            .h(px(shown.height)),
                    ),
            )
    }

    /// 大きさを変えるキーを、文字ではなく図に効かせるか
    pub(super) fn picture_in_front(&self) -> bool {
        self.zoomed.is_some() && !self.settings_open
    }

    /// 図を1段階、拡大（1）か縮小（-1）する
    pub(super) fn step_picture(&mut self, by: i32, window: &Window, cx: &mut Context<Self>) {
        self.scale_picture(|scale| scale * STEP.powi(by), None, window, cx);
    }

    /// 図を、ウィンドウにちょうど収まる大きさに戻す
    pub(super) fn fit_picture(&mut self, cx: &mut Context<Self>) {
        if let Some(zoomed) = &mut self.zoomed {
            zoomed.look = Look::default();
            cx.notify();
        }
    }

    /// 図の倍率を変える。at（ウィンドウの中の場所）に見えているところは、動かさない
    fn scale_picture(
        &mut self,
        to: impl Fn(f32) -> f32,
        at: Option<Point<Pixels>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(zoomed) = &mut self.zoomed else {
            return;
        };
        let room = zoomed.room(window);
        let at = at.map_or(Point::default(), |at| {
            let bar = window.rem_size() * BAR;
            let view = window.viewport_size();
            point(
                f32::from(at.x - view.width / 2.),
                f32::from(at.y - bar - (view.height - bar) / 2.),
            )
        });
        zoomed.look = zoomed.look.scaled(to(zoomed.look.scale(room)), at, room);
        cx.notify();
    }
}

impl Zoomed {
    fn room(&self, window: &Window) -> Room {
        let rem = f32::from(window.rem_size());
        let view = window.viewport_size().map(f32::from);
        let pixels = self.picture.image.size(0).map(|side| side.0 as f32);
        let width = self.picture.width;
        Room {
            area: size(
                (view.width - 2. * MARGIN * rem).max(1.),
                (view.height - (BAR + 2. * MARGIN) * rem).max(1.),
            ),
            picture: size(width, width * pixels.height / pixels.width),
        }
    }

    fn slide(&mut self, by: Point<Pixels>, window: &Window) {
        let room = self.room(window);
        let mut look = self.look.kept(room);
        look.shift += by.map(f32::from);
        self.look = look.kept(room);
    }
}

impl Room {
    /// 全体がちょうど収まる倍率。小さい図は、もとより大きくなる
    fn fit(self) -> f32 {
        (self.area.width / self.picture.width).min(self.area.height / self.picture.height)
    }
}

impl Look {
    fn scale(self, room: Room) -> f32 {
        self.scale.unwrap_or_else(|| room.fit())
    }

    /// at は、置き場所のまん中から見た場所
    fn scaled(self, to: f32, at: Point<f32>, room: Room) -> Look {
        let old = self.kept(room);
        let to = to.clamp(SCALE_MIN.min(room.fit()), SCALE_MAX.max(room.fit()));
        let times = to / old.scale(room);
        Look {
            scale: Some(to),
            shift: point(
                at.x - (at.x - old.shift.x) * times,
                at.y - (at.y - old.shift.y) * times,
            ),
        }
        .kept(room)
    }

    /// 端が見えるところまでしか、まん中からずれない
    fn limit(self, room: Room) -> Size<f32> {
        let over = |shown: f32, area: f32| ((shown - area) / 2.).max(0.);
        let scale = self.scale(room);
        size(
            over(room.picture.width * scale, room.area.width),
            over(room.picture.height * scale, room.area.height),
        )
    }

    /// 端より先に行かないようにそろえる。ウィンドウの大きさが変わったときにも使う
    fn kept(self, room: Room) -> Look {
        let max = self.limit(room);
        Look {
            scale: self.scale,
            shift: point(
                self.shift.x.clamp(-max.width, max.width),
                self.shift.y.clamp(-max.height, max.height),
            ),
        }
    }

    /// はみ出していて、動かせるか
    fn moves(self, room: Room) -> bool {
        let max = self.limit(room);
        max.width > 0.5 || max.height > 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(width: f32, height: f32) -> Room {
        Room {
            area: size(1000., 500.),
            picture: size(width, height),
        }
    }

    #[test]
    fn はじめはちょうど収まる() {
        for (width, height, scale) in [
            (2000., 500., 0.5),
            (500., 1000., 0.5),
            (100., 100., 5.),
            (1000., 500., 1.),
        ] {
            let room = room(width, height);
            assert_eq!(Look::default().scale(room), scale);
            assert!(!Look::default().moves(room));
        }
    }

    #[test]
    fn マウスのところを中心に変わる() {
        let room = room(1000., 500.);
        let at = point(200., -100.);
        let look = Look::default().scaled(2., at, room);
        // マウスの下にあった場所は、2倍にしてもマウスの下のまま
        assert_eq!(look.shift, point(-200., 100.));
        assert!(look.moves(room));
        // まん中を中心に戻せば、収まるのでずれも消える
        let back = look.scaled(1., Point::default(), room);
        assert_eq!(back.shift, Point::default());
    }

    #[test]
    fn 端より先には動かない() {
        let room = room(1000., 500.);
        let look = Look {
            scale: Some(2.),
            shift: point(9999., -9999.),
        };
        assert_eq!(look.kept(room).shift, point(500., -250.));
    }

    #[test]
    fn 倍率には限りがある() {
        let at = Point::default();
        let scaled = |to, room| Look::default().scaled(to, at, room).scale.unwrap();
        assert_eq!(scaled(0.001, room(1000., 500.)), SCALE_MIN);
        assert_eq!(scaled(99., room(1000., 500.)), SCALE_MAX);
        // とても小さい図は、収まる大きさまでは広げられる
        assert_eq!(scaled(99., room(10., 10.)), 50.);
    }
}
