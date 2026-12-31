//! ひとことメモの窓。どの画面からでも開いて、書いて、Enter で足す

use gpui::hsla;

use super::*;
use crate::memo;

impl Viewer {
    /// 窓を開く。開いていれば閉じる。書きかけの文字は、足すまで残しておく
    pub(super) fn toggle_memo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.memo_open {
            self.close_memo(window, cx);
            return;
        }
        // まだフォルダを選んでいなければ、書く先がない
        if self.root.is_none() {
            return;
        }
        self.search = None;
        self.settings_open = false;
        self.memo_open = true;
        self.memo_error = None;
        self.memo_input.read(cx).focus_handle.focus(window);
    }

    pub(super) fn close_memo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.memo_open = false;
        self.focus_back(window, cx);
    }

    fn save_memo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = &self.root else {
            return;
        };
        let input = self.memo_input.read(cx);
        // 変換を決める Enter では足さない。空のままでも足さない
        if input.is_composing() || input.text().trim().is_empty() {
            return;
        }
        let time = Local::now().format("%Y-%m-%d %H:%M").to_string();
        match memo::add(root, input.text(), &time) {
            Ok(()) => {
                self.memo_input.update(cx, |input, cx| input.clear(cx));
                self.close_memo(window, cx);
                self.reload();
            }
            // 書いた文字をなくさないように、窓は開いたままにする
            Err(e) => self.memo_error = Some(format!("書き込めませんでした：{e}")),
        }
    }

    /// 左の一覧の、メモを書くところ
    pub(super) fn render_memo_link(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        link_row("memo", 0, false, self.theme)
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_memo(window, cx);
                cx.notify();
            }))
            .child("メモを書く")
            .child(key_hint(MEMO_KEYS, self.theme))
    }

    pub(super) fn render_memo(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let place = self.root.as_ref().map(|root| self.key(&memo::file(root)));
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
                    this.close_memo(window, cx);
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
                    .on_action(cx.listener(|this, _: &Submit, window, cx| {
                        this.save_memo(window, cx);
                        cx.notify();
                    }))
                    .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                        this.close_memo(window, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .px_3()
                            .py_2()
                            .border_b_1()
                            .border_color(rgb(theme.border))
                            .text_color(rgb(theme.strong))
                            .child(self.memo_input.clone()),
                    )
                    .children(self.memo_error.clone().map(|error| {
                        div()
                            .px_3()
                            .pt_2()
                            .text_sm()
                            .text_color(rgb(theme.heading))
                            .child(error)
                    }))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap_3()
                            .px_3()
                            .py_2()
                            .text_xs()
                            .text_color(rgb(theme.muted))
                            .child(format!("{} に足します", place.unwrap_or_default()))
                            .child(div().flex_none().child("Enter で足す　Esc で閉じる")),
                    ),
            )
    }
}
