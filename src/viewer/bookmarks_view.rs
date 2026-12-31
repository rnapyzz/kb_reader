//! ブックマークの、つけ外しのボタンと左の一覧。覚え方は bookmarks.rs にある

use super::people_view::Tab;
use super::*;
use crate::bookmarks::{self, Bookmark, Screen};

/// つかんで動かすときの、まとまりの番号。プロジェクトの一覧（0と1）と混ざらないようにする
const GROUP: usize = 2;

impl Viewer {
    /// 今のフォルダのブックマークを、設定ファイルから読む。ほかのフォルダのものは読まない
    pub(super) fn load_bookmarks(&mut self) {
        let lines = self.root.as_ref().and_then(|root| {
            let all = Config::load().bookmarks?;
            all.get(&bookmarks::folder_key(root)).cloned()
        });
        let lines = lines.unwrap_or_default();
        self.bookmarks = lines
            .iter()
            .filter_map(|line| Bookmark::from_line(line))
            .collect();
        self.relink_bookmarks();
    }

    /// 移ったファイルを探して、つなぎ直す
    pub(super) fn relink_bookmarks(&mut self) {
        let files: Vec<String> = self.files.iter().map(|file| self.key(file)).collect();
        if bookmarks::relink(&mut self.bookmarks, &files) {
            self.save_bookmarks();
        }
    }

    /// 今のフォルダの分だけを書き換える
    fn save_bookmarks(&self) {
        let Some(root) = &self.root else {
            return;
        };
        let lines: Vec<String> = self.bookmarks.iter().map(Bookmark::to_line).collect();
        let key = bookmarks::folder_key(root);
        Config::update(|config| {
            let all = config.bookmarks.get_or_insert_default();
            if lines.is_empty() {
                all.remove(&key);
            } else {
                all.insert(key, lines);
            }
        });
    }

    /// 今出しているものを、ブックマークの形にする。一覧や「今日」は、いつも左にあるのでつけない
    fn current_bookmark(&self) -> Option<Bookmark> {
        let person = || Some(&self.people.as_ref()?.current.as_ref()?.0);
        let meeting = || self.meetings.as_ref()?.current.as_ref();
        let (screen, path) = if let Some(path) = &self.selected {
            (Screen::Page, path)
        } else if let Some(path) = person() {
            (Screen::Person, path)
        } else {
            (Screen::Meeting, meeting()?)
        };
        let path = self.key(path);
        Some(Bookmark { screen, path })
    }

    pub(super) fn toggle_bookmark(&mut self) {
        let Some(current) = self.current_bookmark() else {
            return;
        };
        if self.bookmarks.contains(&current) {
            self.remove_bookmark(&current);
        } else {
            self.bookmarks.push(current);
            self.save_bookmarks();
        }
    }

    fn remove_bookmark(&mut self, bookmark: &Bookmark) {
        self.bookmarks.retain(|one| one != bookmark);
        self.save_bookmarks();
    }

    fn open_bookmark(&mut self, bookmark: &Bookmark) {
        // もう出しているときは、開いている面などをそのままにする
        if self.current_bookmark().as_ref() == Some(bookmark) {
            return;
        }
        let Some(path) = self.bookmarked_file(bookmark) else {
            return;
        };
        match bookmark.screen {
            Screen::Page => self.open(path),
            Screen::Person => self.open_people(Some((path, Tab::OneOnOne))),
            Screen::Meeting => self.open_meetings(Some(path)),
        }
    }

    /// ブックマークしたファイル。開いているフォルダの中に、今もあるものだけ
    fn bookmarked_file(&self, bookmark: &Bookmark) -> Option<PathBuf> {
        let mut files = self.files.iter();
        files.find(|file| self.key(file) == bookmark.path).cloned()
    }

    fn move_bookmark(&mut self, from: &str, to: &str) {
        let shown: Vec<String> = self.bookmarks.iter().map(Bookmark::to_line).collect();
        let order = order::moved(&shown, &[], from, to);
        self.bookmarks
            .sort_by_cached_key(|one| order.iter().position(|line| *line == one.to_line()));
        self.save_bookmarks();
    }

    /// 本文の右上に置く、つけ外しのボタン
    pub(super) fn render_star(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = self.theme;
        let is_on = self.bookmarks.contains(&self.current_bookmark()?);
        // ミニマップを閉じているときは、右上に開くボタンがあるので、その左に置く
        // （見出しのリストが出ていれば、ボタンはその上にあるので、重ならない）
        let has_button =
            matches!(self.document, Some(Ok(_))) && !self.minimap_open && !self.has_outline();
        let star = small_button("bookmark", if is_on { "★" } else { "☆" }, theme)
            .text_lg()
            .when(is_on, |d| d.text_color(rgb(theme.accent)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_bookmark();
                cx.notify();
            }));
        Some(
            div()
                .absolute()
                .top_1()
                .right(rems(if has_button { 6.5 } else { 0.25 }))
                // 後ろの本文が押されて、選択が消えるのを防ぐ
                .occlude()
                .rounded_md()
                .bg(rgb(theme.bg))
                .child(star)
                .into_any_element(),
        )
    }

    /// 左の一覧のブックマークを、折り畳むか開く。設定ファイルに覚えておく
    fn toggle_bookmark_list(&mut self) {
        self.bookmarks_open = !self.bookmarks_open;
        let is_open = self.bookmarks_open;
        Config::update(|config| config.bookmarks_open = Some(is_open));
    }

    /// 左の一覧に出すブックマーク。1つもなければ何も出さない
    pub(super) fn render_bookmarks(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.bookmarks.is_empty() {
            return None;
        }
        let theme = self.theme;
        let current = self.current_bookmark();
        let rows: Vec<AnyElement> = self
            .bookmarks
            .iter()
            .enumerate()
            .map(|(i, bookmark)| {
                let is_missing = self.bookmarked_file(bookmark).is_none();
                let name = bookmark.name();
                let (opened, removed) = (bookmark.clone(), bookmark.clone());
                let row = link_row("bookmark", i, current.as_ref() == Some(bookmark), theme)
                    .gap_2()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_bookmark(&opened);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_none()
                            .text_color(rgb(if is_missing {
                                theme.muted
                            } else {
                                theme.accent
                            }))
                            .child("★"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .truncate()
                                    .when(is_missing, |d| d.text_color(rgb(theme.muted)))
                                    .child(name.clone()),
                            )
                            .when(is_missing, |d| {
                                let remove = div()
                                    .id(("remove-bookmark", i))
                                    .text_color(rgb(theme.accent))
                                    .hover(|s| s.text_color(rgb(theme.strong)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.remove_bookmark(&removed);
                                        cx.notify();
                                    }))
                                    .child("外す");
                                d.child(
                                    div()
                                        .flex()
                                        .gap_2()
                                        .text_xs()
                                        .text_color(rgb(theme.muted))
                                        .child("見つかりません")
                                        .child(remove),
                                )
                            }),
                    );
                let place = (GROUP, i);
                self.sortable(
                    row,
                    place,
                    bookmark.to_line(),
                    &name,
                    Self::move_bookmark,
                    cx,
                )
                .into_any_element()
            })
            .collect();
        Some(
            div()
                .flex_none()
                .pt_2()
                .child(
                    div()
                        .id("bookmark-list")
                        .mx_1()
                        .px_2()
                        .flex()
                        .gap_1()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(theme.hover_bg)))
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_bookmark_list();
                            cx.notify();
                        }))
                        .child(if self.bookmarks_open { "▾" } else { "▸" })
                        .child(div().flex_1().child("ブックマーク"))
                        // 畳んでいるあいだも、いくつあるかは分かるようにする
                        .when(!self.bookmarks_open, |d| {
                            d.child(self.bookmarks.len().to_string())
                        }),
                )
                .when(self.bookmarks_open, |d| {
                    d.child(
                        div()
                            .id("bookmarks")
                            // たくさんあっても、下のツリーを隠さない
                            .max_h(rems(12.))
                            .overflow_y_scroll()
                            .children(rows),
                    )
                })
                .into_any_element(),
        )
    }
}
