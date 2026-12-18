//! ビューワーの画面。左にツリー、右に選んだファイルの本文を出す

use std::{
    cell::Cell,
    collections::HashSet,
    fs::read_to_string,
    path::{Path, PathBuf},
};

use gpui::{
    AnyElement, App, Context, FocusHandle, FontWeight, HighlightStyle, InteractiveElement,
    InteractiveText, IntoElement, KeyBinding, MouseButton, ParentElement, PathPromptOptions,
    Render, Rgba, StatefulInteractiveElement, Styled, StyledText, WeakEntity, Window, actions, div,
    prelude::FluentBuilder, px, relative, rems, rgb,
};

use crate::config::Config;

use crate::markdown::{self, Block, Document, Inline, Marker};
use crate::tree::{self, Node};

// 色はここにまとめておく（M4 の「色を決める」）
const BG: u32 = 0x1e1e1e;
const SIDEBAR_BG: u32 = 0x181818;
const BORDER: u32 = 0x333333;
const TEXT: u32 = 0xd4d4d4;
const STRONG: u32 = 0xf5f5f5;
const MUTED: u32 = 0x8a8a8a;
const ACCENT: u32 = 0x7aa2f7;
const HOVER_BG: u32 = 0x262626;
const SELECTED_BG: u32 = 0x2f3440;
const CODE_BG: u32 = 0x262626;
const CODE_TEXT: u32 = 0xe6c07b;

// コードブロックの文字の形（等幅のフォント）。OSごとに入っているものが違うので分ける
#[cfg(target_os = "windows")]
const CODE_FONT: &str = "Consolas";
#[cfg(not(target_os = "windows"))]
const CODE_FONT: &str = "Menlo";

/// 文字の大きさの倍率の下限・上限
const ZOOM_MIN: f32 = 0.7;
const ZOOM_MAX: f32 = 2.0;

// キーで呼べる操作（アクション）。どのキーで呼ぶかは bind_keys で決める
actions!(viewer, [ZoomIn, ZoomOut, ZoomReset, GoBack, Reload]);

/// キーと操作を結びつける。secondary は Mac なら cmd、Windows なら ctrl
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("secondary-=", ZoomIn, None),
        KeyBinding::new("secondary-+", ZoomIn, None),
        KeyBinding::new("secondary--", ZoomOut, None),
        KeyBinding::new("secondary-0", ZoomReset, None),
        KeyBinding::new("secondary-[", GoBack, None),
        KeyBinding::new("secondary-r", Reload, None),
    ]);
}

pub struct Viewer {
    /// 開いているフォルダ。まだ選んでいなければ None
    root: Option<PathBuf>,
    tree: Vec<Node>,
    /// ツリーの中の全部のファイル。リンクの飛び先を探すときに使う
    files: Vec<PathBuf>,
    /// 開いているフォルダ
    expanded: HashSet<PathBuf>,
    selected: Option<PathBuf>,
    /// 選んだファイルを読んだ結果。読めなかったときは Err にメッセージ
    document: Option<Result<Document, String>>,
    /// ファイルを開いた回数。右の枠の名札に使って、開くたびにスクロールを先頭に戻す
    open_count: usize,
    /// これまでに開いたファイル。「戻る」で1つずつ戻る
    history: Vec<PathBuf>,
    /// 文字の大きさの倍率。1.0 がふつう
    zoom: f32,
    /// キー操作を受け取るための印。これが当たっている要素にキーが届く
    pub focus_handle: FocusHandle,
}

impl Viewer {
    pub fn new(
        root: Option<PathBuf>,
        zoom: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // ほかのアプリからこのウィンドウに戻ってきたら、ファイルを読み直す。
        // ほかのアプリで書き足したり、ファイルを増やしたりしたのを、すぐ反映するため
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.reload();
                cx.notify();
            }
        })
        .detach();

        let mut viewer = Viewer {
            root: None,
            tree: Vec::new(),
            files: Vec::new(),
            expanded: HashSet::new(),
            selected: None,
            document: None,
            open_count: 0,
            history: Vec::new(),
            zoom: zoom.clamp(ZOOM_MIN, ZOOM_MAX),
            focus_handle: cx.focus_handle(),
        };
        if let Some(root) = root {
            viewer.set_root(root);
        }
        viewer
    }

    /// 開くフォルダを決めて、ツリーを読み直す
    fn set_root(&mut self, root: PathBuf) {
        self.tree = tree::load(&root);
        self.files = tree::all_files(&self.tree);
        self.expanded.clear();
        self.selected = None;
        self.document = None;
        self.history.clear();
        // まずホームを開いておく（あれば）
        let home = root.join("ホーム.md");
        self.root = Some(root);
        if home.exists() {
            self.select(home);
        }
    }

    /// ツリーと、開いているファイルを読み直す。
    /// 開いているフォルダとスクロールの位置はそのまま残す（open_count を増やさないので、スクロールは戻らない）
    fn reload(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        self.tree = tree::load(&root);
        self.files = tree::all_files(&self.tree);
        // 消えたフォルダは、開いている印も外す
        self.expanded.retain(|dir| dir.is_dir());
        if let Some(path) = &self.selected {
            self.document = Some(
                read_to_string(path)
                    .map(|text| markdown::parse(&text))
                    .map_err(|e| {
                        format!("読めませんでした（消えたか、名前が変わったかもしれません）：{e}")
                    }),
            );
        }
    }

    /// Mac の「開く」画面を出して、フォルダを選んでもらう。
    /// 選ぶのを待つあいだも画面が固まらないように、待つ処理は spawn で裏に回す
    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("このフォルダを開く".into()),
        });
        cx.spawn(async move |this, cx| {
            // キャンセルされたら Some(paths) にならないので、何もしない
            let Ok(Ok(Some(paths))) = answer.await else {
                return;
            };
            let Some(root) = paths.into_iter().next() else {
                return;
            };
            Config::update(|config| config.root = Some(root.clone()));
            this.update(cx, |this, cx| {
                this.set_root(root);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// ファイルを選ぶ。本文はここで1回だけ読む（render は何度も呼ばれるので、そこでは読まない）
    fn select(&mut self, path: PathBuf) {
        self.document = Some(
            read_to_string(&path)
                .map(|text| markdown::parse(&text))
                .map_err(|e| format!("読めませんでした：{e}")),
        );
        self.selected = Some(path);
        self.open_count += 1;
    }

    /// ファイルを開く。今開いているものは「戻る」のために覚えておく
    fn open(&mut self, path: PathBuf) {
        if self.selected.as_ref() == Some(&path) {
            return;
        }
        if let Some(current) = self.selected.take() {
            self.history.push(current);
        }
        self.reveal(&path);
        self.select(path);
    }

    /// 1つ前に開いていたファイルに戻る
    fn go_back(&mut self) {
        if let Some(path) = self.history.pop() {
            self.reveal(&path);
            self.select(path);
        }
    }

    /// ツリーで、そのファイルが見えるように、上のフォルダを全部開く
    fn reveal(&mut self, path: &Path) {
        let Some(root) = &self.root else {
            return;
        };
        for dir in path.ancestors().skip(1) {
            if dir == root.as_path() || !dir.starts_with(root) {
                break;
            }
            self.expanded.insert(dir.to_path_buf());
        }
    }

    /// フォルダを開く・閉じる
    fn toggle(&mut self, path: PathBuf) {
        if !self.expanded.remove(&path) {
            self.expanded.insert(path);
        }
    }

    /// 文字の大きさを変えて、設定ファイルに覚えておく
    fn set_zoom(&mut self, zoom: f32) {
        // 0.1 刻みにそろえる（0.1 を足し続けると 1.2000001 のようにずれるため）
        let zoom = ((zoom * 10.).round() / 10.).clamp(ZOOM_MIN, ZOOM_MAX);
        if zoom != self.zoom {
            self.zoom = zoom;
            Config::update(|config| config.zoom = Some(zoom));
        }
    }

    /// リンクの飛び先を、ツリーの中のファイルから探す。見つからなければ None
    /// - `[[ページ名]]`：どのフォルダにあっても、名前が合えば見つける
    /// - `[[フォルダ/ページ名]]`：パスの後ろが合うものを見つける
    /// - `[文字](となりのファイル.md)`：今のファイルと同じフォルダから探す
    fn resolve(&self, target: &str) -> Option<PathBuf> {
        // `#見出し` は外す。URL（外のページ）は、このアプリでは開かない
        let target = target.split('#').next().unwrap_or("").trim();
        if target.is_empty() || target.contains("://") || target.starts_with("mailto:") {
            return None;
        }
        let target = target.trim_end_matches(".md");

        // 今のファイルと同じフォルダから見た場所
        if let Some(dir) = self.selected.as_ref().and_then(|p| p.parent()) {
            let candidate = dir.join(format!("{target}.md"));
            if self.files.contains(&candidate) {
                return Some(candidate);
            }
        }

        // ナレッジベース全体から、パスの後ろが合うもの。いくつかあれば浅いほう
        let root = self.root.as_ref()?;
        let suffix = format!("/{target}");
        self.files
            .iter()
            .filter(|file| {
                let relative = file.strip_prefix(root).unwrap_or(file).with_extension("");
                let relative = relative.to_string_lossy().replace('\\', "/");
                relative == target || relative.ends_with(&suffix)
            })
            .min_by_key(|file| file.components().count())
            .cloned()
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let folder_name = self
            .root
            .as_ref()
            .and_then(|r| r.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();

        div()
            .w(rems(16.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(SIDEBAR_BG))
            .border_r_1()
            .border_color(rgb(BORDER))
            // 上：開いているフォルダの名前と、文字の大きさのボタンと、変えるボタン
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(STRONG))
                            .child(folder_name),
                    )
                    .child(small_button("zoom-out", "A−").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.set_zoom(this.zoom - 0.1);
                            cx.notify();
                        },
                    )))
                    .child(
                        small_button("zoom-in", "A+").on_click(cx.listener(|this, _, _, cx| {
                            this.set_zoom(this.zoom + 0.1);
                            cx.notify();
                        })),
                    )
                    .child(
                        small_button("change-folder", "変える")
                            .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx))),
                    ),
            )
            // 下：ツリー
            .child(self.render_tree(cx))
    }

    fn render_tree(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = tree::visible_rows(&self.tree, &self.expanded);

        div()
            .id("tree")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .py_2()
            .text_sm()
            .children(rows.into_iter().enumerate().map(|(i, row)| {
                let node = row.node;
                let path = node.path.clone();
                let is_folder = node.children.is_some();
                let is_selected = self.selected.as_ref() == Some(&node.path);
                let icon = match (is_folder, self.expanded.contains(&node.path)) {
                    (true, true) => "▾",
                    (true, false) => "▸",
                    (false, _) => "",
                };

                div()
                    .id(i)
                    .flex()
                    .items_center()
                    .gap_1()
                    .mx_1()
                    .pl(rems(0.5 + row.depth as f32 * 0.9))
                    .pr_2()
                    .py(rems(0.2))
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(rgb(if is_folder { MUTED } else { TEXT }))
                    .when(is_selected, |d| {
                        d.bg(rgb(SELECTED_BG)).text_color(rgb(STRONG))
                    })
                    .hover(|s| s.bg(rgb(HOVER_BG)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if is_folder {
                            this.toggle(path.clone());
                        } else {
                            this.open(path.clone());
                        }
                        cx.notify();
                    }))
                    .child(div().w(rems(0.65)).flex_none().child(icon))
                    // 長い名前は「…」で切る
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .child(node.name.clone()),
                    )
            }))
    }

    /// 選んでいるファイルの、ナレッジベースから見たパス
    fn relative_path(&self) -> String {
        match (&self.selected, &self.root) {
            (Some(p), Some(root)) => p
                .strip_prefix(root)
                .unwrap_or(p)
                .to_string_lossy()
                .into_owned(),
            _ => String::new(),
        }
    }

    /// まだフォルダを選んでいないときの画面
    fn render_welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(STRONG))
                    .child("Markdownビューワー"),
            )
            .child(
                div()
                    .text_color(rgb(MUTED))
                    .child("読みたいMarkdownのフォルダを選んでください。次からは自動で開きます"),
            )
            .child(
                div()
                    .id("open-folder")
                    .px_4()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(ACCENT))
                    .text_color(rgb(BG))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.85))
                    .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx)))
                    .child("フォルダを開く"),
            )
    }

    fn render_content(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self
            .selected
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned());

        // リンクをクリックしたときに、この Viewer を呼び出すための控え
        let ctx = RenderCtx {
            viewer: cx.entity().downgrade(),
            next_id: Cell::new(0),
        };

        // 本文の列。幅に上限をつけて、広いウィンドウでも読みやすくする（M4）
        let column = div()
            .w_full()
            .max_w(rems(48.))
            .px_8()
            .py_6()
            // 「戻る」ボタン。戻れるファイルがあるときだけ出す
            .when(!self.history.is_empty(), |c| {
                c.child(
                    div()
                        .flex()
                        .pb_2()
                        .child(small_button("back", "← 戻る").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.go_back();
                                cx.notify();
                            },
                        ))),
                )
            });

        let column = match (&title, &self.document) {
            (Some(title), Some(Ok(doc))) => column
                // 本文の最初の見出しがファイル名と同じなら、名前は重ねて出さない
                .when(!starts_with_title(doc, title), |c| {
                    c.child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(STRONG))
                            .pb_2()
                            .child(title.clone()),
                    )
                })
                .child(render_labels(&doc.frontmatter, count_tasks(doc)))
                .children(
                    doc.blocks
                        .iter()
                        .map(|block| self.render_block(block, &ctx)),
                )
                .child(
                    div()
                        .pt_8()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(self.relative_path()),
                ),
            (_, Some(Err(message))) => column.text_color(rgb(MUTED)).child(message.clone()),
            _ => column
                .text_color(rgb(MUTED))
                .child("左の一覧からファイルを選んでください"),
        };

        div()
            .id(("content", self.open_count))
            .flex_1()
            // 中身の幅に引っぱられて枠が広がらないようにする（これがないと長い行が折り返さない）
            .min_w(px(0.))
            .h_full()
            .overflow_y_scroll()
            .line_height(relative(1.6))
            .child(column)
    }

    /// ブロック1つを、画面の部品にする（M3）
    fn render_block(&self, block: &Block, ctx: &RenderCtx) -> AnyElement {
        match block {
            Block::Heading { level, text } => {
                let d = div()
                    .text_color(rgb(STRONG))
                    .child(self.rich_text(text, ctx));
                match level {
                    1 => d.text_2xl().font_weight(FontWeight::BOLD).pt_6().pb_2(),
                    2 => d
                        .text_xl()
                        .font_weight(FontWeight::BOLD)
                        .pt_6()
                        .pb_1()
                        .mb_2()
                        .border_b_1()
                        .border_color(rgb(BORDER)),
                    _ => d.text_lg().font_weight(FontWeight::SEMIBOLD).pt_4().pb_1(),
                }
                .into_any_element()
            }
            Block::Paragraph(lines) => div()
                .pb_3()
                .children(
                    lines
                        .iter()
                        .map(|line| div().child(self.rich_text(line, ctx))),
                )
                .into_any_element(),
            Block::ListItem {
                indent,
                marker,
                text,
            } => {
                let done = matches!(marker, Marker::Task(true));
                let mark = match marker {
                    Marker::Bullet => "•".to_string(),
                    Marker::Number(n) => format!("{n}."),
                    Marker::Task(false) => "☐".to_string(),
                    Marker::Task(true) => "☑".to_string(),
                };
                div()
                    .flex()
                    .gap_2()
                    .pl(rems(*indent as f32 * 1.25))
                    .pb_1()
                    .child(
                        div()
                            .flex_none()
                            .min_w(rems(0.9))
                            .text_color(rgb(if done { ACCENT } else { MUTED }))
                            .child(mark),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .when(done, |d| d.text_color(rgb(MUTED)).line_through())
                            .child(self.rich_text(text, ctx)),
                    )
                    .into_any_element()
            }
            Block::Quote(lines) => div()
                .my_2()
                .pl_3()
                .border_l_2()
                .border_color(rgb(MUTED))
                .text_color(rgb(MUTED))
                .children(
                    lines
                        .iter()
                        .map(|line| div().child(self.rich_text(line, ctx))),
                )
                .into_any_element(),
            Block::Rule => div().my_4().h(px(1.)).bg(rgb(BORDER)).into_any_element(),
            Block::Code { lang, lines } => div()
                .my_2()
                .p_3()
                .rounded_md()
                .bg(rgb(CODE_BG))
                .font_family(CODE_FONT)
                .text_sm()
                .line_height(relative(1.5))
                .when(!lang.is_empty(), |d| {
                    d.child(div().text_xs().text_color(rgb(MUTED)).child(lang.clone()))
                })
                .children(lines.iter().map(|line| {
                    // 空行は高さが0になって詰まるので、空白を1つ入れて残す
                    let line = if line.is_empty() { " " } else { line };
                    div().child(line.to_string())
                }))
                .into_any_element(),
            Block::Table(rows) => div()
                .my_2()
                .border_1()
                .border_color(rgb(BORDER))
                .rounded_md()
                .text_sm()
                .children(rows.iter().enumerate().map(|(i, row)| {
                    div()
                        .flex()
                        .when(i == 0, |d| {
                            d.bg(rgb(CODE_BG)).font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(i > 0, |d| d.border_t_1().border_color(rgb(BORDER)))
                        .children(row.iter().map(|cell| {
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .px_2()
                                .py_1()
                                .child(self.rich_text(cell, ctx))
                        }))
                }))
                .into_any_element(),
        }
    }

    /// 行の中の装飾（太字・コード・リンク）をつけた文字にする（M5）。
    /// 飛び先が見つかったリンクは、クリックするとそのページを開く
    fn rich_text(&self, src: &str, ctx: &RenderCtx) -> AnyElement {
        let (text, spans) = markdown::inline(src);

        let mut highlights = Vec::new();
        // クリックできる範囲と、その飛び先
        let mut link_ranges = Vec::new();
        let mut link_targets = Vec::new();

        for (range, kind) in spans {
            let style = match kind {
                Inline::Bold => HighlightStyle {
                    font_weight: Some(FontWeight::BOLD),
                    color: Some(color(STRONG)),
                    ..Default::default()
                },
                Inline::Code => HighlightStyle {
                    color: Some(color(CODE_TEXT)),
                    background_color: Some(color(CODE_BG)),
                    ..Default::default()
                },
                Inline::Link(target) => match self.resolve(&target) {
                    Some(path) => {
                        link_ranges.push(range.clone());
                        link_targets.push(path);
                        HighlightStyle {
                            color: Some(color(ACCENT)),
                            ..Default::default()
                        }
                    }
                    // 飛び先が見つからないリンク（URLを含む）は、色を薄くして区別する
                    None => HighlightStyle {
                        color: Some(color(MUTED)),
                        ..Default::default()
                    },
                },
            };
            highlights.push((range, style));
        }

        let styled = StyledText::new(text).with_highlights(highlights);
        if link_ranges.is_empty() {
            return styled.into_any_element();
        }

        // クリックできる文字。名札は、本文の中でかぶらないように番号を振る
        let viewer = ctx.viewer.clone();
        InteractiveText::new(("text", ctx.next_id()), styled)
            .on_click(link_ranges, move |index, _window, cx| {
                let path = link_targets[index].clone();
                viewer
                    .update(cx, |this, cx| {
                        this.open(path);
                        cx.notify();
                    })
                    .ok();
            })
            .into_any_element()
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 文字の大きさ。rem（文字の大きさの基準）を変えると、画面全体が一緒に大きくなる
        window.set_rem_size(px(16. * self.zoom));

        let base = div()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            // キー操作を受け取る
            .track_focus(&self.focus_handle)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, _| this.focus_handle.focus(window)),
            )
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.set_zoom(this.zoom + 0.1);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.set_zoom(this.zoom - 0.1);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| {
                this.set_zoom(1.0);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Reload, _, cx| {
                this.reload();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &GoBack, _, cx| {
                this.go_back();
                cx.notify();
            }));

        if self.root.is_none() {
            return base.child(self.render_welcome(cx));
        }
        base.flex()
            .child(self.render_sidebar(cx))
            .child(self.render_content(cx))
    }
}

/// 本文を描くあいだだけ使う道具
struct RenderCtx {
    /// リンクをクリックしたときに呼び出す Viewer
    viewer: WeakEntity<Viewer>,
    /// クリックできる文字の名札の番号
    next_id: Cell<usize>,
}

impl RenderCtx {
    fn next_id(&self) -> usize {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }
}

/// 小さな文字のボタン
fn small_button(id: &'static str, label: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .px_2()
        .rounded_md()
        .text_xs()
        .text_color(rgb(MUTED))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(HOVER_BG)).text_color(rgb(STRONG)))
        .child(label)
}

fn starts_with_title(doc: &Document, title: &str) -> bool {
    matches!(doc.blocks.first(), Some(Block::Heading { level: 1, text }) if text == title)
}

/// チェックボックスの (できた数, 全部の数)
fn count_tasks(doc: &Document) -> (usize, usize) {
    let mut done = 0;
    let mut total = 0;
    for block in &doc.blocks {
        if let Block::ListItem {
            marker: Marker::Task(checked),
            ..
        } = block
        {
            total += 1;
            if *checked {
                done += 1;
            }
        }
    }
    (done, total)
}

/// frontmatter とタスクの数を、本文の上に小さなラベルで並べる（M4）
fn render_labels(items: &[(String, String)], (done, total): (usize, usize)) -> impl IntoElement {
    let mut labels: Vec<String> = items
        .iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect();
    if total > 0 {
        labels.push(format!("タスク: {done}/{total}"));
    }

    div()
        .flex()
        .flex_wrap()
        .gap_2()
        .when(!labels.is_empty(), |d| d.pb_4())
        .children(labels.into_iter().map(|label| {
            div()
                .px_2()
                .rounded_md()
                .bg(rgb(CODE_BG))
                .text_xs()
                .text_color(rgb(MUTED))
                .child(label)
        }))
}

fn color(hex: u32) -> gpui::Hsla {
    let rgba: Rgba = rgb(hex);
    rgba.into()
}
