//! 設定の窓。文字の大きさ、メニュー、カラーテーマ、ショートカットの一覧をまとめて、左下に出す

use super::*;

/// 一覧に出すショートカット。キーを変えたら、bind_keys と README も一緒に直す。
/// `+` の前の Cmd は、Windows では Ctrl と読みかえて出す
const SHORTCUTS: &[(&str, &[(&str, &str)])] = &[
    (
        "開く",
        &[
            ("Cmd+P", "検索"),
            (Menu::Today.keys(), Menu::Today.name()),
            (Menu::Projects.keys(), Menu::Projects.name()),
            (Menu::People.keys(), Menu::People.name()),
            (Menu::Meetings.keys(), Menu::Meetings.name()),
            (Menu::Calendar.keys(), Menu::Calendar.name()),
            (NOTES_KEYS, "付箋"),
            ("Cmd+[", "戻る"),
            ("Cmd+R", "読み直す"),
        ],
    ),
    (
        "本文",
        &[
            ("Cmd+D", "ブックマークをつける・外す"),
            ("Cmd+N", "付箋を貼る"),
            (MEMO_KEYS, "メモを書く"),
            ("Cmd+C", "選んだ文字をコピー"),
            ("Cmd+A", "全部を選ぶ"),
        ],
    ),
    (
        "見た目",
        &[
            ("Cmd+=", "文字を大きく"),
            ("Cmd+-", "文字を小さく"),
            ("Cmd+0", "文字を標準の大きさに"),
            ("Cmd+B", "左の一覧を開く・閉じる"),
            ("Cmd+Shift+M", "ミニマップを開く・閉じる"),
            ("Cmd+,", "設定"),
            ("Esc", "窓や図を閉じる"),
        ],
    ),
];

/// パソコンに合わせたキーの書き方。Mac は `⇧⌘M`、Windows は `Ctrl+Shift+M`
pub(super) fn key_label(keys: &str) -> String {
    if !cfg!(target_os = "macos") {
        return keys.replace("Cmd", "Ctrl");
    }
    match keys.strip_prefix("Cmd+Shift+") {
        Some(key) => format!("⇧⌘{key}"),
        None => keys.replace("Cmd+", "⌘"),
    }
}

impl Viewer {
    pub(super) fn toggle_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_open {
            self.close_settings(window, cx);
            return;
        }
        self.search = None;
        self.memo_open = false;
        self.settings_open = true;
        // Esc で閉じられるように、入力欄にあったキーの行き先を画面に戻す
        self.focus_handle.focus(window);
    }

    pub(super) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = false;
        self.focus_back(window, cx);
    }

    /// 左の一覧のいちばん下に置く、設定を開くところ
    pub(super) fn render_settings_link(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        div()
            .id("settings")
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(rgb(theme.border))
            .text_sm()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(theme.hover_bg)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_settings(window, cx);
                cx.notify();
            }))
            .child("設定")
            .child(div().text_color(rgb(theme.muted)).child(key_label("Cmd+,")))
    }

    /// 設定の窓。テーマを選びながら本文の見え方を確かめられるように、後ろは暗くしない
    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        // 隠しているメニューのキーは効かないので、一覧にも出さない
        let shown = |what: &str| {
            let menu = Menu::ALL.into_iter().find(|menu| menu.name() == what);
            menu.is_none_or(|menu| self.shows(menu))
        };
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_end()
            .p_2()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_settings(window, cx);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w(rems(26.))
                    .max_w_full()
                    .max_h_full()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(theme.border))
                    .bg(rgb(theme.sidebar_bg))
                    .shadow_lg()
                    .text_sm()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme.strong))
                                    .child("設定"),
                            )
                            .child(
                                small_button("close-settings", "閉じる（Esc）", theme).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.close_settings(window, cx);
                                        cx.notify();
                                    }),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .id("settings-body")
                            .flex_1()
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .px_4()
                            .pb_4()
                            .child(self.title("文字の大きさ"))
                            .child(self.render_zoom(cx))
                            .child(self.title("メニュー"))
                            .child(self.render_menus(cx))
                            .child(self.title("カラーテーマ"))
                            .child(self.render_themes("明るい", false, cx))
                            .child(self.render_themes("暗い", true, cx))
                            .child(self.title("ショートカット"))
                            .children(SHORTCUTS.iter().map(|(group, keys)| {
                                div().pb_2().child(self.group(group)).children(
                                    keys.iter().filter(|(_, what)| shown(what)).map(
                                        |(keys, what)| {
                                            div()
                                                .flex()
                                                .justify_between()
                                                .py(rems(0.1))
                                                .child(*what)
                                                .child(
                                                    div()
                                                        .text_color(rgb(theme.muted))
                                                        .child(key_label(keys)),
                                                )
                                        },
                                    ),
                                )
                            })),
                    ),
            )
    }

    fn title(&self, text: &'static str) -> Div {
        div()
            .pt_4()
            .pb_1()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(self.theme.heading))
            .child(text)
    }

    fn group(&self, text: &'static str) -> Div {
        div()
            .py_1()
            .text_xs()
            .text_color(rgb(self.theme.muted))
            .child(text)
    }

    fn render_zoom(&self, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let button = |id, label, to: f32| {
            small_button(id, label, theme)
                .py_1()
                .text_sm()
                .border_1()
                .border_color(rgb(theme.border))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_zoom(to);
                    cx.notify();
                }))
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(button("zoom-out", "小さく", self.zoom - 0.1))
            .child(
                div()
                    .w(rems(3.5))
                    .flex()
                    .justify_center()
                    .text_color(rgb(theme.strong))
                    .child(format!("{:.0}%", self.zoom * 100.)),
            )
            .child(button("zoom-in", "大きく", self.zoom + 0.1))
            .when(self.zoom != 1., |d| {
                d.child(button("zoom-reset", "標準に戻す", 1.))
            })
    }

    /// 左の一覧に出すメニュー。押すと、出す・隠すが変わる
    fn render_menus(&self, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let row = |menu: Menu| {
            let is_shown = self.shows(menu);
            div()
                .id(("menu-switch", menu as usize))
                .flex_none()
                .w(rems(11.8))
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py(rems(0.2))
                .rounded_md()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme.hover_bg)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_menu(menu);
                    cx.notify();
                }))
                .child(
                    div()
                        .text_color(rgb(if is_shown { theme.accent } else { theme.muted }))
                        .child(if is_shown { "☑" } else { "☐" }),
                )
                .child(
                    div()
                        .when(!is_shown, |d| d.text_color(rgb(theme.muted)))
                        .child(menu.name()),
                )
        };
        div()
            .child(div().flex().flex_wrap().children(Menu::ALL.map(row)))
            .child(self.group("外すと、「今日」とカレンダーにも出ません。ファイルは消えません"))
    }

    /// テーマの一覧の、明るいほうか暗いほう。押すとすぐに変わる
    fn render_themes(&self, name: &'static str, dark: bool, cx: &mut Context<Self>) -> Div {
        let now = self.theme;
        let list = THEMES.iter().filter(|theme| theme.is_dark() == dark);
        div()
            .child(self.group(name))
            .child(div().flex().flex_wrap().children(list.map(|theme| {
                div()
                    .id(theme.id)
                    .flex_none()
                    .w(rems(11.8))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py(rems(0.2))
                    .rounded_md()
                    .cursor_pointer()
                    .when(theme.id == now.id, |d| {
                        d.bg(rgb(now.selected_bg)).text_color(rgb(now.strong))
                    })
                    .hover(|s| s.bg(rgb(now.hover_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_theme(theme);
                        cx.notify();
                    }))
                    .child(swatch(theme))
                    .child(theme.name)
            })))
    }
}
