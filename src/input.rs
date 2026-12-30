//! 1行の文字の入力欄。GPUIには出来合いの入力欄がないので、公式の見本（examples/input.rs）をもとに作った。
//! 文字の編集（Line）は画面から切り離して、テストできるようにしている
//!
//! もとの見本は Zed Industries の gpui 0.2.2（Apache License 2.0。LICENSES/Apache-2.0.txt）。このアプリに合わせて書き換えてある

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, FocusHandle, GlobalElementId,
    InteractiveElement, IntoElement, KeyBinding, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, PaintQuad, ParentElement, Pixels, Point, Render, ShapedLine, SharedString,
    Style, Styled, TextRun, UTF16Selection, UnderlineStyle, Window, actions, div, fill, point, px,
    relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::viewer::{Copy, SelectAll};

actions!(
    text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        Home,
        End,
        /// 上下キー。1行の欄では使わないので、受け取るのは、入力欄を置いた側
        Previous,
        Next,
        Paste,
        Cut,
        /// Enter。受け取るのは、入力欄を置いた側
        Submit,
        /// Esc。受け取るのは、入力欄を置いた側
        Cancel
    ]
);

const CONTEXT: &str = "TextInput";

/// 入力欄にいるあいだだけ効くキー。コピーと全部選ぶは、本文と同じキーをそのまま使う
pub fn bind_keys(cx: &mut App) {
    let context = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("left", Left, context),
        KeyBinding::new("right", Right, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new("up", Previous, context),
        KeyBinding::new("down", Next, context),
        KeyBinding::new("home", Home, context),
        KeyBinding::new("end", End, context),
        KeyBinding::new("cmd-left", Home, context),
        KeyBinding::new("cmd-right", End, context),
        KeyBinding::new("secondary-v", Paste, context),
        KeyBinding::new("secondary-x", Cut, context),
        KeyBinding::new("enter", Submit, context),
        KeyBinding::new("escape", Cancel, context),
    ]);
}

/// 編集中の1行。場所はすべてバイトの位置で持つ。
/// ただしOSの日本語入力とは、UTF-16で数えた位置でやり取りする
#[derive(Default)]
struct Line {
    text: String,
    /// 選んでいる範囲。空なら、そこがカーソル
    selected: Range<usize>,
    /// 後ろから前に選んだか（カーソルが前の端にある）
    reversed: bool,
    /// 変換中の範囲。まだ決まっていない文字
    marked: Option<Range<usize>>,
}

impl Line {
    fn cursor(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn move_to(&mut self, at: usize) {
        self.selected = at..at;
        self.reversed = false;
    }

    /// 選び始めた場所はそのままで、カーソルのほうの端だけを動かす
    fn select_to(&mut self, at: usize) {
        let anchor = if self.reversed {
            self.selected.end
        } else {
            self.selected.start
        };
        self.reversed = at < anchor;
        self.selected = anchor.min(at)..anchor.max(at);
    }

    /// 1文字前。濁点や絵文字のように、いくつかの文字で1つに見えるものは、まとめて1文字と数える
    fn previous(&self, at: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .rev()
            .find_map(|(i, _)| (i < at).then_some(i))
            .unwrap_or(0)
    }

    fn next(&self, at: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .find_map(|(i, _)| (i > at).then_some(i))
            .unwrap_or(self.text.len())
    }

    /// 書き換える範囲。言われた範囲がなければ、変換中の文字、それもなければ選んでいるところ
    fn target(&self, range_utf16: Option<Range<usize>>) -> Range<usize> {
        range_utf16
            .map(|r| from_utf16(&self.text, r.start)..from_utf16(&self.text, r.end))
            .or(self.marked.clone())
            .unwrap_or(self.selected.clone())
    }

    /// 文字を入れる（決まった文字）
    fn replace(&mut self, range_utf16: Option<Range<usize>>, new: &str) {
        let range = self.target(range_utf16);
        // 1行の欄なので、改行は空白にする
        let new = new.replace("\r\n", " ").replace(['\n', '\r'], " ");
        self.text.replace_range(range.clone(), &new);
        self.marked = None;
        self.move_to(range.start + new.len());
    }

    /// 変換中の文字を入れる。selected は、入れた文字の中でどこを選んでいるか
    fn replace_marked(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new: &str,
        selected: Option<Range<usize>>,
    ) {
        let range = self.target(range_utf16);
        self.text.replace_range(range.clone(), new);
        self.marked = (!new.is_empty()).then(|| range.start..range.start + new.len());
        self.reversed = false;
        self.selected = match selected {
            Some(s) => range.start + from_utf16(new, s.start)..range.start + from_utf16(new, s.end),
            None => range.start + new.len()..range.start + new.len(),
        };
    }

    fn to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let count = |at: usize| self.text[..at].encode_utf16().count();
        count(range.start)..count(range.end)
    }
}

/// UTF-16で数えた位置を、バイトの位置に直す
fn from_utf16(text: &str, at: usize) -> usize {
    let mut count = 0;
    for (i, c) in text.char_indices() {
        if count >= at {
            return i;
        }
        count += c.len_utf16();
    }
    text.len()
}

pub struct TextInput {
    pub focus_handle: FocusHandle,
    placeholder: SharedString,
    line: Line,
    /// 描いたときの文字の並び。マウスの場所から、何文字目かを探すのに使う
    layout: Option<ShapedLine>,
    /// 描いたときの、文字の左上の場所。長くて左にずらしているときは、枠より左になる
    origin: Point<Pixels>,
    is_selecting: bool,
}

impl TextInput {
    pub fn new(placeholder: &'static str, cx: &mut Context<Self>) -> Self {
        TextInput {
            focus_handle: cx.focus_handle(),
            placeholder: placeholder.into(),
            line: Line::default(),
            layout: None,
            origin: Point::default(),
            is_selecting: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.line.text
    }

    /// 書いた文字を全部消す
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.line = Line::default();
        cx.notify();
    }

    /// 日本語などを変換している途中か
    pub fn is_composing(&self) -> bool {
        self.line.marked.is_some()
    }

    fn index_at(&self, mouse: Point<Pixels>) -> usize {
        match &self.layout {
            Some(layout) if !self.line.text.is_empty() => layout
                .closest_index_for_x(mouse.x - self.origin.x)
                .min(self.line.text.len()),
            _ => 0,
        }
    }

    fn copy(&self, cx: &mut Context<Self>) {
        let text = &self.line.text[self.line.selected.clone()];
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        }
    }
}

// OSの日本語入力とのやり取り。ここを通るので、変換中の文字も、候補の窓の場所も合う
impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let text = &self.line.text;
        let range = from_utf16(text, range.start)..from_utf16(text, range.end);
        actual.replace(self.line.to_utf16(&range));
        Some(text.get(range)?.to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.line.to_utf16(&self.line.selected),
            reversed: self.line.reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.line.marked.as_ref().map(|r| self.line.to_utf16(r))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.line.marked = None;
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.line.replace(range, text);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.line.replace_marked(range, text, selected);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let x = |at| self.origin.x + layout.x_for_index(from_utf16(&self.line.text, at));
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        mouse: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let at = self.index_at(mouse);
        Some(self.line.to_utf16(&(at..at)).start)
    }
}

impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .key_context(CONTEXT)
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(|this, _: &Backspace, _, cx| {
                if this.line.selected.is_empty() {
                    let at = this.line.previous(this.line.cursor());
                    this.line.select_to(at);
                }
                this.line.replace(None, "");
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Delete, _, cx| {
                if this.line.selected.is_empty() {
                    let at = this.line.next(this.line.cursor());
                    this.line.select_to(at);
                }
                this.line.replace(None, "");
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Left, _, cx| {
                let line = &mut this.line;
                line.move_to(if line.selected.is_empty() {
                    line.previous(line.cursor())
                } else {
                    line.selected.start
                });
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Right, _, cx| {
                let line = &mut this.line;
                line.move_to(if line.selected.is_empty() {
                    line.next(line.cursor())
                } else {
                    line.selected.end
                });
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectLeft, _, cx| {
                this.line.select_to(this.line.previous(this.line.cursor()));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectRight, _, cx| {
                this.line.select_to(this.line.next(this.line.cursor()));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Home, _, cx| {
                this.line.move_to(0);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &End, _, cx| {
                this.line.move_to(this.line.text.len());
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| {
                this.line.move_to(0);
                this.line.select_to(this.line.text.len());
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &Cut, _, cx| {
                this.copy(cx);
                this.line.replace(None, "");
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Paste, _, cx| {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    this.line.replace(None, &text);
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    // 後ろの画面にも届くと、入力欄からキーの行き先が外れてしまう
                    cx.stop_propagation();
                    this.focus_handle.focus(window);
                    let at = this.index_at(event.position);
                    if event.modifiers.shift {
                        this.line.select_to(at);
                    } else {
                        this.line.move_to(at);
                    }
                    this.is_selecting = true;
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.is_selecting && event.dragging() {
                    this.line.select_to(this.index_at(event.position));
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.is_selecting = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.is_selecting = false),
            )
            .child(LineElement { input: cx.entity() })
    }
}

/// 入力欄の文字とカーソルを描く部品。
/// カーソルの場所を文字の幅から計算するのと、OSに入力の受け口を渡すために、自分で描く
struct LineElement {
    input: Entity<TextInput>,
}

struct Prepared {
    layout: ShapedLine,
    origin: Point<Pixels>,
    /// カーソルか、選んでいる範囲
    mark: PaintQuad,
    is_cursor: bool,
}

impl IntoElement for LineElement {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for LineElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepared;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepared {
        let input = self.input.read(cx);
        let line = &input.line;
        let style = window.text_style();
        let (text, color): (SharedString, _) = if line.text.is_empty() {
            (input.placeholder.clone(), style.color.opacity(0.45))
        } else {
            (line.text.clone().into(), style.color)
        };

        // 変換中の文字には下線を引く
        let run = |len: usize, underline: bool| TextRun {
            len,
            font: style.font(),
            color,
            background_color: None,
            underline: underline.then_some(UnderlineStyle {
                color: Some(color),
                thickness: px(1.),
                wavy: false,
            }),
            strikethrough: None,
        };
        let marked = line.marked.clone().unwrap_or(0..0);
        let runs: Vec<TextRun> = [
            run(marked.start, false),
            run(marked.len(), true),
            run(text.len() - marked.end, false),
        ]
        .into_iter()
        .filter(|run| run.len > 0)
        .collect();

        let font_size = style.font_size.to_pixels(window.rem_size());
        let layout = window
            .text_system()
            .shape_line(text, font_size, &runs, None);

        // 枠より長いときは、カーソルが見えるところまで左にずらす
        let cursor = layout.x_for_index(line.cursor());
        let shift = (cursor + px(2.) - bounds.size.width).max(px(0.));
        let origin = point(bounds.left() - shift, bounds.top());

        let is_cursor = line.selected.is_empty();
        let mark = if is_cursor {
            fill(
                Bounds::new(
                    point(origin.x + cursor, bounds.top()),
                    size(px(1.5), bounds.size.height),
                ),
                style.color,
            )
        } else {
            fill(
                Bounds::from_corners(
                    point(
                        origin.x + layout.x_for_index(line.selected.start),
                        bounds.top(),
                    ),
                    point(
                        origin.x + layout.x_for_index(line.selected.end),
                        bounds.bottom(),
                    ),
                ),
                style.color.opacity(0.25),
            )
        };
        Prepared {
            layout,
            origin,
            mark,
            is_cursor,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepared: &mut Prepared,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if !prepared.is_cursor || focus_handle.is_focused(window) {
                window.paint_quad(prepared.mark.clone());
            }
            let line_height = window.line_height();
            prepared
                .layout
                .paint(prepared.origin, line_height, window, cx)
                .ok();
        });
        self.input.update(cx, |input, _| {
            input.layout = Some(prepared.layout.clone());
            input.origin = prepared.origin;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 日本語を変換して決める() {
        let mut line = Line::default();
        line.replace(None, "ここ");
        // 「ふるい」と打って、変換して、決めるまで。入れ直すたびに、変換中の文字が置きかわる
        line.replace_marked(None, "ふ", Some(1..1));
        line.replace_marked(None, "ふるい", Some(3..3));
        assert_eq!(line.text, "ここふるい");
        assert_eq!(line.marked, Some(6..15));
        assert_eq!(line.selected, 15..15);
        line.replace_marked(None, "古い", Some(0..2));
        assert_eq!(line.text, "ここ古い");
        assert_eq!(line.selected, 6..12);
        line.replace(None, "古い");
        assert_eq!((line.text.as_str(), line.cursor()), ("ここ古い", 12));
        assert_eq!(line.marked, None);
    }

    #[test]
    fn 変換をやめると_もとに戻る() {
        let mut line = Line::default();
        line.replace(None, "あ");
        line.replace_marked(None, "い", Some(1..1));
        line.replace_marked(None, "", Some(0..0));
        assert_eq!((line.text.as_str(), line.cursor()), ("あ", 3));
        assert_eq!(line.marked, None);
    }

    #[test]
    fn 途中に入れる() {
        let mut line = Line::default();
        line.replace(None, "前後");
        line.move_to(3);
        line.replace_marked(None, "中", Some(1..1));
        assert_eq!((line.text.as_str(), line.cursor()), ("前中後", 6));
    }

    #[test]
    fn 絵文字も1文字として動く() {
        let mut line = Line::default();
        // 👨‍👩‍👧 は、いくつかの絵文字をつないだもの
        line.replace(None, "a👨‍👩‍👧b");
        let end = line.text.len();
        let before_b = line.previous(end);
        assert_eq!(line.previous(before_b), 1);
        assert_eq!(line.next(1), before_b);
        // UTF-16では、絵文字1つが2と数えられる
        assert_eq!(from_utf16("👍x", 2), 4);
        assert_eq!(line.to_utf16(&(0..1)), 0..1);
    }

    #[test]
    fn 後ろから前にも選べる() {
        let mut line = Line::default();
        line.replace(None, "abcd");
        line.move_to(2);
        line.select_to(1);
        assert_eq!((line.selected.clone(), line.cursor()), (1..2, 1));
        line.select_to(4);
        assert_eq!((line.selected.clone(), line.cursor()), (2..4, 4));
    }

    #[test]
    fn 改行は空白にする() {
        let mut line = Line::default();
        line.replace(None, "a\r\nb\nc");
        assert_eq!(line.text, "a b c");
    }
}
