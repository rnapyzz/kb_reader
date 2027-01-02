//! ひとことメモの窓。どの画面からでも開いて、書いて、Enter で足す

use gpui::hsla;

use super::*;
use crate::bookmarks::folder_key;

impl Viewer {
    /// 窓を開く。開いていれば閉じる。書きかけの文字は、足すまで残しておく
    pub(super) fn toggle_memo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.memo_open {
            self.close_memo(window, cx);
            return;
        }
        // まだフォルダを開いていなければ、書く先がない
        let Some(root) = &self.root else {
            return;
        };
        let chosen = Config::load().memo_places.unwrap_or_default();
        let chosen = chosen.get(&folder_key(root)).map(String::as_str);
        self.memo_place = memo::place(root, chosen);
        self.memo_choices = self.memo_place.is_none().then(|| memo::choices(root));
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
        let input = self.memo_input.read(cx);
        // 変換を決める Enter では足さない。空のままでも足さない
        if input.is_composing() || input.text().trim().is_empty() {
            return;
        }
        let Some(dir) = self
            .memo_place
            .as_ref()
            .filter(|_| self.memo_choices.is_none())
        else {
            self.memo_error = Some("先に、メモを入れるフォルダを選んでください".to_string());
            return;
        };
        let time = Local::now().format("%Y-%m-%d %H:%M").to_string();
        match memo::add(dir, input.text(), &time) {
            Ok(()) => {
                self.memo_input.update(cx, |input, cx| input.clear(cx));
                self.close_memo(window, cx);
                self.reload();
            }
            // 書いた文字をなくさないように、窓は開いたままにする
            Err(e) => self.memo_error = Some(format!("書き込めませんでした：{e}")),
        }
    }

    /// 入れるフォルダを決めて、覚えておく。メモ置き場は、最初のメモを足すときに作る
    fn choose_memo_place(&mut self, dir: PathBuf) {
        if let Some(root) = &self.root {
            let (key, inside) = (folder_key(root), self.key(&dir));
            Config::update(|config| {
                let places = config.memo_places.get_or_insert_default();
                places.insert(key, inside);
            });
        }
        self.memo_place = Some(dir);
        self.memo_choices = None;
        self.memo_error = None;
    }

    /// 入れるフォルダの候補。押すと決まる
    fn render_memo_choices(&self, choices: &[memo::Choice], cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let root = self.root.as_deref();
        div()
            .px_3()
            .pt_3()
            .text_sm()
            .child(
                div()
                    .text_color(rgb(theme.heading))
                    .child("メモを、どのフォルダの 00_inbox に入れますか？"),
            )
            .child(
                div()
                    .id("memo-choices")
                    .mt_2()
                    .max_h(rems(18.))
                    .overflow_y_scroll()
                    .children(choices.iter().enumerate().map(|(i, choice)| {
                        let dir = choice.dir.clone();
                        let name = if Some(dir.as_path()) == root {
                            let name = dir.file_name().unwrap_or_default().to_string_lossy();
                            format!("{name}（今開いているフォルダ）")
                        } else {
                            self.key(&dir)
                        };
                        let state = if choice.has_inbox {
                            "00_inbox があります"
                        } else {
                            "00_inbox を作ります"
                        };
                        div()
                            .id(i)
                            .flex()
                            .justify_between()
                            .gap_3()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(theme.hover_bg)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.choose_memo_place(dir.clone());
                                cx.notify();
                            }))
                            .child(div().min_w(px(0.)).truncate().child(name))
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(rgb(theme.muted))
                                    .child(state),
                            )
                    })),
            )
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
        let choices = self.memo_choices.as_deref();
        let place = self.memo_place.as_ref().filter(|_| choices.is_none());
        let place = place.map(|dir| {
            div()
                .flex()
                .items_center()
                .min_w(px(0.))
                .child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .child(format!("{} に足します", self.key(&memo::file(dir)))),
                )
                .child(
                    small_button("memo-place", "変える", theme).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.memo_choices = this.root.as_deref().map(memo::choices);
                            cx.notify();
                        },
                    )),
                )
        });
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
                    .children(choices.map(|choices| self.render_memo_choices(choices, cx)))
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
                            .child(div().min_w(px(0.)).children(place))
                            .child(div().flex_none().child("Enter で足す　Esc で閉じる")),
                    ),
            )
    }
}
