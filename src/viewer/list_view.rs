//! 一覧で使う小さな部品。AIに伝えるときのコピーのボタンと、つかんで並び替える動き

use gpui::{ElementId, Stateful};

use super::*;
use crate::order;

/// 「コピーしました」の印を出しておく時間
const COPIED_SHOWN: Duration = Duration::from_millis(1500);

/// 並び替えられる一覧
#[derive(Clone, Copy, PartialEq)]
pub(super) enum List {
    Projects,
    People,
}

/// つかんでいる1つ
#[derive(Clone)]
struct Dragged {
    key: String,
    name: String,
    /// 何番目のまとまりか。進行中のものと、そうでないもののあいだでは動かせない
    group: usize,
    index: usize,
    theme: &'static Theme,
    /// つかんだ場所（つかんだものの左上から）
    grab: Point<Pixels>,
}

/// マウスについてくる名札
impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().pl(self.grab.x + px(12.)).pt(self.grab.y).child(
            div()
                .px_3()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(rgb(self.theme.accent))
                .bg(rgb(self.theme.selected_bg))
                .text_color(rgb(self.theme.strong))
                .text_sm()
                .shadow_lg()
                .child(self.name.clone()),
        )
    }
}

impl Viewer {
    /// 押すと text をコピーするボタン。押したあと少しのあいだ、できたことを出す
    pub(super) fn copy_button(
        &self,
        id: impl Into<ElementId>,
        text: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = self.theme;
        let is_copied = self.copied.as_ref().is_some_and(|(last, _)| *last == text);
        div()
            .id(id)
            .flex_none()
            // 文字が変わっても、となりのものが動かないように幅を決めておく
            .w(rems(3.5))
            .flex()
            .justify_center()
            .rounded_md()
            .text_xs()
            .text_color(rgb(if is_copied { theme.accent } else { theme.muted }))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(theme.selected_bg)).text_color(rgb(theme.strong)))
            .on_click(cx.listener(move |this, _, _, cx| {
                // カードの中にあるとき、カードを押したことにしない
                cx.stop_propagation();
                this.copy_text(text.clone(), cx);
                cx.notify();
            }))
            .child(if is_copied { "✓ 済み" } else { "コピー" })
    }

    fn copy_text(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        let hide = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_SHOWN).await;
            this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            })
            .ok();
        });
        self.copied = Some((text, hide));
    }

    /// フォルダから見たファイルの場所
    pub(super) fn key(&self, path: &Path) -> String {
        match &self.root {
            Some(root) => order::key(path, root),
            None => path.to_string_lossy().into_owned(),
        }
    }

    /// 一覧の1つを、つかんで動かせるようにする。
    /// 離すと、動かしたものと離した場所にあるものの key を、moved に渡す
    pub(super) fn sortable(
        &self,
        item: Stateful<Div>,
        (group, index): (usize, usize),
        key: String,
        name: &str,
        moved: impl Fn(&mut Self, &str, &str) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = self.theme;
        let dragged = Dragged {
            key: key.clone(),
            name: name.to_string(),
            group,
            index,
            theme,
            grab: Point::default(),
        };
        item.on_drag(dragged, |dragged, grab, _, cx| {
            let dragged = Dragged {
                grab,
                ..dragged.clone()
            };
            cx.new(|_| dragged)
        })
        .can_drop(move |value, _, _| {
            value
                .downcast_ref::<Dragged>()
                .is_some_and(|d| d.group == group && d.index != index)
        })
        // 入る側（下に動かすなら下、上なら上）に線を出す
        .drag_over::<Dragged>(move |style, dragged, _, _| {
            let style = style.border_color(rgb(theme.accent));
            if dragged.index < index {
                style.border_b(px(3.))
            } else {
                style.border_t(px(3.))
            }
        })
        .on_drop(cx.listener(move |this, dragged: &Dragged, _, cx| {
            moved(this, &dragged.key, &key);
            cx.notify();
        }))
    }

    pub(super) fn move_item(&mut self, list: List, from: &str, to: &str) {
        let shown: Vec<String> = match list {
            List::Projects => {
                let all = self.projects.iter().flatten();
                all.map(|project| self.key(&project.path)).collect()
            }
            List::People => {
                let all = self.people.iter().flat_map(|people| &people.list);
                all.map(|person| self.key(&person.path)).collect()
            }
        };
        let order = order::moved(&shown, self.order(list), from, to);
        self.set_order(list, order);
    }

    pub(super) fn order(&self, list: List) -> &[String] {
        match list {
            List::Projects => &self.project_order,
            List::People => &self.people_order,
        }
    }

    fn set_order(&mut self, list: List, order: Vec<String>) {
        let saved = (!order.is_empty()).then(|| order.clone());
        match list {
            List::Projects => {
                self.project_order = order;
                Config::update(|config| config.project_order = saved);
            }
            List::People => {
                self.people_order = order;
                Config::update(|config| config.people_order = saved);
            }
        }
        self.reload();
    }

    /// 一覧の見出しの横に置く説明。並び替えてあれば、もとに戻すボタンも出す
    pub(super) fn order_hint(
        &self,
        list: List,
        usual: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        // ほかのフォルダの順番だけが残っているときは、並び替えていないのと同じ
        let order = self.order(list);
        let is_sorted = self
            .files
            .iter()
            .any(|file| order.contains(&self.key(file)));
        div()
            .flex()
            .items_baseline()
            .gap_1()
            .text_xs()
            .text_color(rgb(self.theme.muted))
            .child("ドラッグで並び替え")
            .when(is_sorted, |d| {
                d.child(
                    small_button("usual-order", usual, self.theme)
                        .text_color(rgb(self.theme.accent))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let here: Vec<String> =
                                this.files.iter().map(|file| this.key(file)).collect();
                            let mut order = this.order(list).to_vec();
                            order.retain(|one| !here.contains(one));
                            this.set_order(list, order);
                            cx.notify();
                        })),
                )
            })
    }
}
