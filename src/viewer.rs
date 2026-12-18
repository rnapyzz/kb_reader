//! ビューワーの画面。左にツリー、右に選んだファイルの本文を出す

use std::{collections::HashSet, fs::read_to_string, path::PathBuf};

use gpui::{
    AnyElement, Context, FontWeight, HighlightStyle, InteractiveElement, IntoElement,
    ParentElement, PathPromptOptions, Render, Rgba, StatefulInteractiveElement, Styled, StyledText,
    Window, div, prelude::FluentBuilder, px, relative, rgb,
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

pub struct Viewer {
    /// 開いているフォルダ。まだ選んでいなければ None
    root: Option<PathBuf>,
    tree: Vec<Node>,
    /// 開いているフォルダ
    expanded: HashSet<PathBuf>,
    selected: Option<PathBuf>,
    /// 選んだファイルを読んだ結果。読めなかったときは Err にメッセージ
    document: Option<Result<Document, String>>,
    /// ファイルを開いた回数。右の枠の名札に使って、開くたびにスクロールを先頭に戻す
    open_count: usize,
}

impl Viewer {
    pub fn new(root: Option<PathBuf>) -> Self {
        let mut viewer = Viewer {
            root: None,
            tree: Vec::new(),
            expanded: HashSet::new(),
            selected: None,
            document: None,
            open_count: 0,
        };
        if let Some(root) = root {
            viewer.set_root(root);
        }
        viewer
    }

    /// 開くフォルダを決めて、ツリーを読み直す
    fn set_root(&mut self, root: PathBuf) {
        self.tree = tree::load(&root);
        self.expanded.clear();
        self.selected = None;
        self.document = None;
        // まずホームを開いておく（あれば）
        let home = root.join("ホーム.md");
        self.root = Some(root);
        if home.exists() {
            self.select(home);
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
            if let Err(e) = (Config {
                root: Some(root.clone()),
            })
            .save()
            {
                eprintln!("設定を保存できませんでした：{e}");
            }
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

    /// フォルダを開く・閉じる
    fn toggle(&mut self, path: PathBuf) {
        if !self.expanded.remove(&path) {
            self.expanded.insert(path);
        }
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let folder_name = self
            .root
            .as_ref()
            .and_then(|r| r.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();

        div()
            .w(px(260.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(SIDEBAR_BG))
            .border_r_1()
            .border_color(rgb(BORDER))
            // 上：開いているフォルダの名前と、変えるボタン
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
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
                    .child(
                        div()
                            .id("change-folder")
                            .flex_none()
                            .px_2()
                            .rounded_md()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(HOVER_BG)).text_color(rgb(STRONG)))
                            .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx)))
                            .child("変える"),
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
                    .pl(px(8. + row.depth as f32 * 14.))
                    .pr_2()
                    .py(px(3.))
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
                            this.select(path.clone());
                        }
                        cx.notify();
                    }))
                    .child(div().w(px(10.)).flex_none().child(icon))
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

    fn render_content(&self) -> impl IntoElement {
        let title = self
            .selected
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned());

        // 本文の列。幅に上限をつけて、広いウィンドウでも読みやすくする（M4）
        let column = div().w_full().max_w(px(760.)).px_8().py_6();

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
                .children(doc.blocks.iter().map(render_block))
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
}

impl Render for Viewer {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let base = div().size_full().bg(rgb(BG)).text_color(rgb(TEXT));
        if self.root.is_none() {
            return base.child(self.render_welcome(cx));
        }
        base.flex()
            .child(self.render_sidebar(cx))
            .child(self.render_content())
    }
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

/// ブロック1つを、画面の部品にする（M3）
fn render_block(block: &Block) -> AnyElement {
    match block {
        Block::Heading { level, text } => {
            let d = div().text_color(rgb(STRONG)).child(rich_text(text));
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
            .children(lines.iter().map(|line| div().child(rich_text(line))))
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
                .pl(px(*indent as f32 * 20.))
                .pb_1()
                .child(
                    div()
                        .flex_none()
                        .min_w(px(14.))
                        .text_color(rgb(if done { ACCENT } else { MUTED }))
                        .child(mark),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .when(done, |d| d.text_color(rgb(MUTED)).line_through())
                        .child(rich_text(text)),
                )
                .into_any_element()
        }
        Block::Quote(lines) => div()
            .my_2()
            .pl_3()
            .border_l_2()
            .border_color(rgb(MUTED))
            .text_color(rgb(MUTED))
            .children(lines.iter().map(|line| div().child(rich_text(line))))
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
                            .child(rich_text(cell))
                    }))
            }))
            .into_any_element(),
    }
}

/// 行の中の装飾（太字・コード・リンク）をつけた文字にする（M5）
fn rich_text(src: &str) -> StyledText {
    let (text, spans) = markdown::inline(src);
    let highlights = spans.into_iter().map(|(range, kind)| {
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
            Inline::Link => HighlightStyle {
                color: Some(color(ACCENT)),
                ..Default::default()
            },
        };
        (range, style)
    });
    StyledText::new(text).with_highlights(highlights)
}

fn color(hex: u32) -> gpui::Hsla {
    let rgba: Rgba = rgb(hex);
    rgba.into()
}
