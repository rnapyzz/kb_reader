//! ビューワーの画面。左にツリー、右に選んだファイルの本文を出す

mod bookmarks_view;
mod calendar_view;
mod list_view;
mod meetings_view;
mod memo_box;
mod menu_view;
mod outline_view;
mod people_view;
mod picture_view;
mod search_box;
mod settings_view;
mod today_view;

use std::{
    cell::{Cell, RefCell},
    cmp::Ordering,
    collections::{HashMap, HashSet},
    fs::read_to_string,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use chrono::{Datelike, Local, NaiveDate};
use gpui::{
    AnyElement, App, AppContext, AvailableSpace, Bounds, ClipboardItem, ContentMask, Context,
    CursorStyle, Div, Entity, FocusHandle, FontWeight, HighlightStyle, InteractiveElement,
    InteractiveText, IntoElement, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, PathPromptOptions, Pixels, Point, Render, Rgba, ScrollHandle, ScrollWheelEvent,
    Size, StatefulInteractiveElement, Styled, StyledText, Task, TextLayout, WeakEntity, Window,
    actions, canvas, combine_highlights, div, fill, img, point, prelude::FluentBuilder, px,
    relative, rems, rgb, size,
};

use crate::bookmarks::Bookmark;
use crate::checkbox;
use crate::config::Config;
use crate::diagram::{self, Picture, Rasterize};

use crate::input::{Cancel, Submit, TextInput};
use crate::markdown::{self, Block, Document, Embed, Inline, Marker};
use crate::memo;
use crate::menu::Menu;
use crate::minimap::Geometry;
use crate::notes::{self, NoteFile};
use crate::order;
use crate::papers;
use crate::photo::{self, Photos};
use crate::projects::{self, Deadline, Project, days_ago, days_left};
use crate::search::Found;
use crate::selection::{Piece, Position, Selection, word_at};
use crate::theme::{self, THEMES, Theme};
use crate::today::Today;
use crate::tree::{self, Node};
use calendar_view::{Calendar, Span};
use list_view::List;
use meetings_view::Meetings;
use people_view::{Current, People};
use picture_view::Zoomed;
use search_box::SearchBox;

// コードブロックの文字の形（等幅のフォント）。OSごとに入っているものが違うので分ける
#[cfg(target_os = "windows")]
const CODE_FONT: &str = "Consolas";
#[cfg(not(target_os = "windows"))]
const CODE_FONT: &str = "Menlo";

/// 文字の大きさの倍率の下限・上限
const ZOOM_MIN: f32 = 0.7;
const ZOOM_MAX: f32 = 2.0;

/// 左の一覧の幅（rem）。はじめの幅と、下限・上限
const SIDEBAR_WIDTH: f32 = 16.;
const SIDEBAR_MIN: f32 = 11.;
const SIDEBAR_MAX: f32 = 40.;

/// 本文の列の幅の上限（rem）
const COLUMN_WIDTH: f32 = 48.;
/// ミニマップの幅（rem）
const MINIMAP_WIDTH: f32 = 7.5;

/// 付箋のファイルを開くキー
const NOTES_KEYS: &str = "Cmd+6";
/// ひとことメモの窓を開くキー
const MEMO_KEYS: &str = "Cmd+Shift+N";

/// プロジェクトの一覧の幅の上限（rem）
const PROJECTS_WIDTH: f32 = 56.;

// キーで呼べる操作（アクション）。どのキーで呼ぶかは bind_keys で決める
use outline_view::{Heading, Outline};

actions!(
    viewer,
    [
        ZoomIn,
        ZoomOut,
        ZoomReset,
        GoBack,
        ShowProjects,
        ShowPeople,
        ShowToday,
        ShowMeetings,
        ShowNotes,
        ShowCalendar,
        WriteMemo,
        ClosePicture,
        NewNote,
        Search,
        Reload,
        ToggleSettings,
        ToggleBookmark,
        ToggleMinimap,
        ToggleSidebar,
        Copy,
        SelectAll
    ]
);

/// キーと操作を結びつける。secondary は Mac なら cmd、Windows なら ctrl
pub fn bind_keys(cx: &mut App) {
    let of = |keys: &str| {
        let keys = keys.replace("Cmd+", "secondary-");
        keys.replace("Shift+", "shift-").to_lowercase()
    };
    cx.bind_keys([
        KeyBinding::new("secondary-=", ZoomIn, None),
        KeyBinding::new("secondary-+", ZoomIn, None),
        KeyBinding::new("secondary--", ZoomOut, None),
        KeyBinding::new("secondary-0", ZoomReset, None),
        KeyBinding::new("secondary-[", GoBack, None),
        KeyBinding::new(&of(Menu::Projects.keys()), ShowProjects, None),
        KeyBinding::new(&of(Menu::People.keys()), ShowPeople, None),
        KeyBinding::new(&of(Menu::Today.keys()), ShowToday, None),
        KeyBinding::new(&of(Menu::Meetings.keys()), ShowMeetings, None),
        KeyBinding::new(&of(Menu::Calendar.keys()), ShowCalendar, None),
        KeyBinding::new(&of(NOTES_KEYS), ShowNotes, None),
        KeyBinding::new(&of(MEMO_KEYS), WriteMemo, None),
        KeyBinding::new("escape", ClosePicture, None),
        KeyBinding::new("secondary-n", NewNote, None),
        KeyBinding::new("secondary-p", Search, None),
        KeyBinding::new("secondary-r", Reload, None),
        KeyBinding::new("secondary-d", ToggleBookmark, None),
        KeyBinding::new("secondary-,", ToggleSettings, None),
        // 前からのキー。テーマも設定の中にあるので、同じところを開く
        KeyBinding::new("secondary-t", ToggleSettings, None),
        KeyBinding::new("secondary-b", ToggleSidebar, None),
        KeyBinding::new("secondary-c", Copy, None),
        KeyBinding::new("secondary-a", SelectAll, None),
        // cmd-m は Mac の「しまう」なので、shift をつける
        KeyBinding::new("secondary-shift-m", ToggleMinimap, None),
    ]);
}

/// 右側に出すもの。「戻る」のために覚えておく
enum Page {
    Projects,
    People(Option<Current>),
    Today,
    Meetings(Option<PathBuf>),
    /// 出していた月と、選んでいた日
    Calendar(Span),
    File(PathBuf),
}

/// 書きかけの付箋。書いているあいだにほかのページに移っても、貼る先は変わらない
struct Draft {
    page: PathBuf,
    /// 選んでいた文。何も選んでいなければ空（ページ全体への付箋）
    quote: String,
    input: Entity<TextInput>,
    /// 書き込めなかったときのメッセージ
    error: Option<String>,
}

/// プロジェクト1つにつき、「次にやること」などを何個まで出すか
const ITEMS_SHOWN: usize = 3;

pub struct Viewer {
    /// 開いているフォルダ。まだ選んでいなければ None
    root: Option<PathBuf>,
    tree: Vec<Node>,
    /// ツリーの中の全部のファイル。リンクの飛び先を探すときに使う
    files: Vec<PathBuf>,
    /// 資料（PDF など）。押すと、いつものアプリで開く
    papers: Vec<PathBuf>,
    /// 開いているフォルダ
    expanded: HashSet<PathBuf>,
    selected: Option<PathBuf>,
    /// 選んだファイルを読んだ結果。読めなかったときは Err にメッセージ
    document: Option<Result<Document, String>>,
    /// ファイルを開いた回数。右の枠の名札に使って、開くたびにスクロールを先頭に戻す
    open_count: usize,
    /// プロジェクトの一覧。出しているあいだだけ入っている（そのとき selected は None）
    projects: Option<Vec<Project>>,
    /// メンバーの画面。出しているあいだだけ入っている（そのとき selected は None）
    people: Option<People>,
    /// 今日の画面。出しているあいだだけ入っている（そのとき selected は None）
    today: Option<Today>,
    /// 議事録の画面。出しているあいだだけ入っている（そのとき selected は None）
    meetings: Option<Meetings>,
    /// カレンダーの画面。出しているあいだだけ入っている（そのとき selected は None）
    calendar: Option<Calendar>,
    /// カレンダーに出さない種類
    hidden_kinds: Vec<String>,
    /// 左の一覧の、ブックマークを開いているか
    bookmarks_open: bool,
    /// ひとことメモの窓を開いているか
    memo_open: bool,
    /// ひとことメモの入力欄。閉じても、書きかけの文字が残るようにここで持つ
    memo_input: Entity<TextInput>,
    memo_error: Option<String>,
    /// メモを入れるフォルダ。まだ決まっていなければ None
    memo_place: Option<PathBuf>,
    /// 入れるフォルダを選んでいるあいだの、候補
    memo_choices: Option<Vec<memo::Choice>>,
    /// 議事録の一覧の絞り込み。議事録を開いて戻っても、文字が残るようにここで持つ
    meeting_filter: Entity<TextInput>,
    /// 付箋のファイル（あれば）。左の一覧の上に出す
    note_files: Vec<NoteFile>,
    /// 書きかけの付箋。入力欄を出しているあいだだけ入っている
    draft: Option<Draft>,
    /// 検索の窓。開いているあいだだけ入っている
    search: Option<SearchBox>,
    /// 検索で見つけた場所。ページを描いたあとに、そこまでスクロールする
    jump: Option<Found>,
    /// これまでに開いたもの。「戻る」で1つずつ戻る
    history: Vec<Page>,
    /// 文字の大きさの倍率。1.0 がふつう
    zoom: f32,
    /// 左の一覧を開いているか
    sidebar_open: bool,
    /// 左の一覧の幅（rem）。文字の大きさを変えると、幅も一緒に変わる
    sidebar_width: f32,
    /// 左の一覧の境目をつかんでいるか
    sidebar_grab: bool,
    /// 今のページを開いてからチェックをつけた行。終わったものを隠す画面（1on1、付箋）でも、
    /// 押し間違えたときに戻せるように、開き直すまでは出しておく
    checked: Vec<(PathBuf, usize)>,
    /// 付箋のファイルで、外したものも出すか
    show_done_notes: bool,
    /// うまくいかなかったときのお知らせ。次に何かを開くと消える
    notice: Option<String>,
    /// 画面の色の組み合わせ
    theme: &'static Theme,
    /// 本文のスクロールの位置。ミニマップから読んだり動かしたりする
    scroll: ScrollHandle,
    /// 見出しのリスト
    outline: Outline,
    /// ミニマップを開いているか
    minimap_open: bool,
    /// ミニマップの場所と大きさ。描くたびに更新して、押したときの計算に使う
    minimap: Rc<Cell<(Bounds<Pixels>, Geometry)>>,
    /// ミニマップの枠をつかんでいるとき、枠の上の端からつかんだ場所までの長さ
    minimap_grab: Option<f32>,
    /// 本文の文字のかけらと、その場所の控え。上から順。描くたびに作り直す
    pieces: RefCell<Vec<(Piece, TextLayout)>>,
    /// 選んでいる範囲
    selection: Option<Selection>,
    /// ドラッグで選んでいるあいだだけ入っている。中身は、はみ出したときにスクロールする処理
    selecting: Option<Task<()>>,
    /// ドラッグ中の、最後のマウスの場所
    mouse: Point<Pixels>,
    /// 今のフォルダのブックマーク。上から順
    bookmarks: Vec<Bookmark>,
    /// 自分で決めた並び順。決めていなければ空
    project_order: Vec<String>,
    people_order: Vec<String>,
    /// 左の一覧に出さないメニュー
    hidden_menus: Vec<String>,
    /// コピーのボタンで、最後にコピーした文字。印を消すまでのあいだだけ入っている
    copied: Option<(String, Task<()>)>,
    /// 設定の窓を開いているか
    settings_open: bool,
    /// 描き終わった図。中身とテーマごとに覚えておき、画面を描くたびに作り直さない
    pictures: RefCell<HashMap<(String, &'static str), Option<Picture>>>,
    rasterize: Rasterize,
    /// 今のページに貼ってある画像
    photos: RefCell<Photos>,
    /// 大きく出している図
    zoomed: Option<Zoomed>,
    /// キー操作を受け取るための印。これが当たっている要素にキーが届く
    pub focus_handle: FocusHandle,
}

impl Viewer {
    pub fn new(
        root: Option<PathBuf>,
        config: &Config,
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

        let meeting_filter =
            cx.new(|cx| TextInput::new("会議の名前、人、日付、決まったことで絞り込む", cx));
        cx.observe(&meeting_filter, |_, _, cx| cx.notify()).detach();

        let mut viewer = Viewer {
            root: None,
            tree: Vec::new(),
            files: Vec::new(),
            papers: Vec::new(),
            expanded: HashSet::new(),
            selected: None,
            document: None,
            projects: None,
            people: None,
            today: None,
            meetings: None,
            calendar: None,
            hidden_kinds: config.hidden_kinds.clone().unwrap_or_default(),
            bookmarks_open: config.bookmarks_open.unwrap_or(true),
            memo_open: false,
            memo_input: cx.new(|cx| TextInput::new("思いついたこと、気づいたこと", cx)),
            memo_error: None,
            memo_place: None,
            memo_choices: None,
            meeting_filter,
            note_files: Vec::new(),
            draft: None,
            search: None,
            jump: None,
            open_count: 0,
            history: Vec::new(),
            zoom: config.zoom.unwrap_or(1.0).clamp(ZOOM_MIN, ZOOM_MAX),
            sidebar_open: config.sidebar.unwrap_or(true),
            sidebar_width: config
                .sidebar_width
                .unwrap_or(SIDEBAR_WIDTH)
                .clamp(SIDEBAR_MIN, SIDEBAR_MAX),
            sidebar_grab: false,
            checked: Vec::new(),
            show_done_notes: false,
            notice: None,
            theme: theme::find(config.theme.as_deref()),
            scroll: ScrollHandle::new(),
            outline: Outline::default(),
            minimap_open: config.minimap.unwrap_or(true),
            minimap: Rc::default(),
            minimap_grab: None,
            pieces: RefCell::default(),
            selection: None,
            selecting: None,
            mouse: Point::default(),
            bookmarks: Vec::new(),
            project_order: config.project_order.clone().unwrap_or_default(),
            people_order: config.people_order.clone().unwrap_or_default(),
            hidden_menus: config.hidden_menus.clone().unwrap_or_default(),
            copied: None,
            settings_open: false,
            pictures: RefCell::default(),
            rasterize: diagram::rasterizer(cx),
            photos: RefCell::default(),
            zoomed: None,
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
        (self.files, self.papers) = tree::all_files(&self.tree);
        self.note_files = notes::load(&self.files);
        self.expanded.clear();
        self.selected = None;
        self.document = None;
        self.history.clear();
        self.projects = None;
        self.people = None;
        self.today = None;
        self.meetings = None;
        self.calendar = None;
        self.draft = None;
        self.search = None;
        self.jump = None;
        self.root = Some(root);
        self.load_bookmarks();
        self.show_first();
    }

    /// 最初に出すもの。ホームがあれば開く。なければ、プロジェクトの一覧（あれば）
    fn show_first(&mut self) {
        self.clear_page();
        let home = self.root.as_ref().map(|root| root.join("ホーム.md"));
        if let Some(home) = home.filter(|home| home.exists()) {
            self.select(home);
        } else if self.shows(Menu::Projects) && !projects::load(&self.files).is_empty() {
            self.show_projects();
        }
    }

    /// ツリーと、開いているファイルを読み直す。
    /// 開いているフォルダとスクロールの位置はそのまま残す（open_count を増やさないので、スクロールは戻らない）
    fn reload(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        self.photos.get_mut().refresh();
        self.tree = tree::load(&root);
        (self.files, self.papers) = tree::all_files(&self.tree);
        self.note_files = notes::load(&self.files);
        self.relink_bookmarks();
        if self.projects.is_some() {
            self.projects = Some(self.load_projects());
        }
        if let Some(old) = self.people.take() {
            let people = self.load_people(old.current.clone());
            // 中身が変わっていたら、選んでいた場所がずれるので、選択をやめる
            if people != old {
                self.selection = None;
                self.selecting = None;
            }
            self.people = Some(people);
        }
        if self.today.is_some() {
            let today = Some(self.load_today());
            if today != self.today {
                self.selection = None;
                self.selecting = None;
            }
            self.today = today;
        }
        if let Some(old) = self.meetings.take() {
            let meetings = old.reload(&self.files);
            if meetings != old {
                self.selection = None;
                self.selecting = None;
            }
            self.meetings = Some(meetings);
        }
        if let Some(old) = &self.calendar {
            self.calendar = Some(self.load_calendar(old.span.clone()));
        }
        // 消えたフォルダは、開いている印も外す
        self.expanded.retain(|dir| dir.is_dir());
        if let Some(path) = &self.selected {
            let document = Some(
                read_to_string(path)
                    .map(|text| markdown::parse(&text))
                    .map_err(|e| {
                        format!("読めませんでした（消えたか、名前が変わったかもしれません）：{e}")
                    }),
            );
            // 中身が変わっていたら、選んでいた場所がずれるので、選択をやめる
            if document != self.document {
                self.selection = None;
                self.selecting = None;
            }
            self.document = document;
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
        self.clear_page();
        self.document = Some(
            read_to_string(&path)
                .map(|text| markdown::parse(&text))
                .map_err(|e| format!("読めませんでした：{e}")),
        );
        self.selected = Some(path);
    }

    /// 右側に出しているものを片づける。次のものを出す前に呼ぶ
    fn clear_page(&mut self) {
        self.selected = None;
        self.document = None;
        self.zoomed = None;
        self.photos.get_mut().clear();
        self.projects = None;
        self.people = None;
        self.today = None;
        self.meetings = None;
        self.calendar = None;
        self.notice = None;
        self.checked.clear();
        self.show_done_notes = false;
        self.open_count += 1;
        self.scroll = ScrollHandle::new();
        self.outline = Outline::default();
        self.selection = None;
        self.selecting = None;
    }

    /// ファイルを開く。今開いているものは「戻る」のために覚えておく
    fn open(&mut self, path: PathBuf) {
        if self.selected.as_ref() == Some(&path) {
            return;
        }
        self.remember();
        self.reveal(&path);
        self.select(path);
    }

    /// 一覧やリンクで押したものを開く。ページはこの画面に出し、資料はいつものアプリに任せる
    fn follow(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !papers::is_paper(&path) {
            self.open(path);
        } else if self
            .root
            .as_ref()
            .is_some_and(|r| papers::can_open(&path, r))
        {
            self.notice = None;
            cx.open_with_system(&path);
        } else {
            self.notice = Some(
                "この資料は開けません。ファイルがなくなったか、フォルダの外にあります".to_string(),
            );
        }
        cx.notify();
    }

    /// 今出しているものを、「戻る」のために覚えておく
    fn remember(&mut self) {
        if self.projects.is_some() {
            self.history.push(Page::Projects);
        } else if let Some(people) = &self.people {
            self.history.push(Page::People(people.current.clone()));
        } else if self.today.is_some() {
            self.history.push(Page::Today);
        } else if let Some(meetings) = &self.meetings {
            self.history.push(Page::Meetings(meetings.current.clone()));
        } else if let Some(calendar) = &self.calendar {
            let page = Page::Calendar(calendar.span.clone());
            self.history.push(page);
        } else if let Some(path) = self.selected.take() {
            self.history.push(Page::File(path));
        }
    }

    /// 1つ前に出していたものに戻る
    fn go_back(&mut self) {
        match self.history.pop() {
            Some(Page::File(path)) => {
                self.reveal(&path);
                self.select(path);
            }
            Some(Page::Projects) => self.show_projects(),
            Some(Page::People(current)) => self.show_people(current),
            Some(Page::Today) => self.show_today(),
            Some(Page::Meetings(current)) => self.show_meetings(current),
            Some(Page::Calendar(span)) => self.show_calendar(span),
            None => {}
        }
    }

    /// プロジェクトの一覧を開く
    fn open_projects(&mut self) {
        if self.projects.is_none() {
            self.remember();
            self.show_projects();
        }
    }

    /// 右側を、プロジェクトの一覧に切り替える
    fn show_projects(&mut self) {
        self.clear_page();
        self.projects = Some(self.load_projects());
    }

    /// プロジェクトを読んで、自分で決めた順に並べる。進行中のものが先なのは変えない
    fn load_projects(&self) -> Vec<Project> {
        let mut projects = projects::load(&self.files);
        order::arrange(&mut projects, &self.project_order, |p| self.key(&p.path));
        projects.sort_by_key(|project| !project.is_active());
        projects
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

    /// ミニマップを開く・閉じる。設定ファイルに覚えておく
    fn set_minimap_open(&mut self, open: bool) {
        self.minimap_open = open;
        self.minimap_grab = None;
        Config::update(|config| config.minimap = Some(open));
    }

    /// 左の一覧を開く・閉じる。設定ファイルに覚えておく
    fn set_sidebar_open(&mut self, open: bool) {
        self.sidebar_open = open;
        self.sidebar_grab = false;
        Config::update(|config| config.sidebar = Some(open));
    }

    /// 左の一覧の幅を変える。狭いウィンドウでも、本文が半分は見えるようにする
    fn set_sidebar_width(&mut self, width: Pixels, window: &Window) {
        let rem = window.rem_size();
        let max = (window.viewport_size().width / rem / 2.).clamp(SIDEBAR_MIN, SIDEBAR_MAX);
        self.sidebar_width = (width / rem).clamp(SIDEBAR_MIN, max);
    }

    /// そのファイルで、今のページを開いてからチェックをつけた行
    fn checked_in(&self, file: &Path) -> Vec<usize> {
        let lines = self.checked.iter().filter(|(path, _)| path == file);
        lines.map(|(_, at)| *at).collect()
    }

    /// チェックボックスを押した。ファイルのその1文字だけを書き換えて、読み直す
    fn toggle_task(&mut self, path: &Path, at: usize, text: &str, done: bool) {
        self.notice = checkbox::toggle(path, at, text, done)
            .err()
            .map(|e| format!("チェックを変えられませんでした：{e}"));
        if self.notice.is_none() && !done {
            self.checked.push((path.to_path_buf(), at));
        }
        self.reload();
    }

    /// テーマを変えて、設定ファイルに覚えておく
    fn set_theme(&mut self, theme: &'static Theme) {
        if theme.id != self.theme.id {
            self.theme = theme;
            Config::update(|config| config.theme = Some(theme.id.to_string()));
        }
    }

    /// リンクの飛び先を、ツリーの中のファイルから探す。見つからなければ None
    /// - `[[ページ名]]`：どのフォルダにあっても、名前が合えば見つける
    /// - `[[フォルダ/ページ名]]`：パスの後ろが合うものを見つける
    /// - `[文字](となりのファイル.md)`：今のファイルと同じフォルダから探す
    /// - `資料.pdf` のように書いてあれば、資料も同じように探す
    fn resolve(&self, target: &str) -> Option<PathBuf> {
        // `#見出し` は外す。URL（外のページ）は、このアプリでは開かない
        let target = target.split('#').next().unwrap_or("").trim();
        if target.is_empty() || target.contains("://") || target.starts_with("mailto:") {
            return None;
        }
        let root = self.root.as_ref()?;
        let page = self.selected.as_deref();
        let paper = |target: &str| papers::find(target, page, root, &self.papers);
        // `%20` のような書き方は、そのままで見つからないときだけ、もとの文字に戻す
        if let Some(path) = paper(target).or_else(|| paper(&photo::decode(target))) {
            return Some(path);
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
            .relative()
            .w(rems(self.sidebar_width))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(self.theme.sidebar_bg))
            .border_r_1()
            .border_color(rgb(self.theme.border))
            // 上：開いているフォルダの名前と、変えるボタンと、一覧を閉じるボタン
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(rgb(self.theme.border))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(self.theme.strong))
                            .child(folder_name),
                    )
                    .child(
                        small_button("change-folder", "変える", self.theme)
                            .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx))),
                    )
                    .child(
                        small_button("close-sidebar", "«", self.theme).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.set_sidebar_open(false);
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(self.render_search_link(cx))
            .child(self.render_memo_link(cx))
            .children(
                Menu::ALL
                    .into_iter()
                    .filter(|menu| self.shows(*menu))
                    .map(|menu| self.render_menu_link(menu, cx)),
            )
            .children(self.render_bookmarks(cx))
            .children(self.render_note_links(cx))
            // 下：ツリー
            .child(self.render_tree(cx))
            // いちばん下：設定
            .child(self.render_settings_link(cx))
            .child(self.render_sidebar_edge(cx))
    }

    /// 左の一覧の右端。つかんで動かすと幅が変わり、ダブルクリックするとはじめの幅に戻る
    fn render_sidebar_edge(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let accent = rgb(self.theme.accent);
        div()
            .id("sidebar-edge")
            .absolute()
            .top_0()
            .right_0()
            .w(px(5.))
            .h_full()
            .occlude()
            .cursor(CursorStyle::ResizeLeftRight)
            .when(self.sidebar_grab, |d| d.bg(accent))
            .hover(|s| s.bg(accent))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        this.sidebar_width = SIDEBAR_WIDTH;
                    }
                    this.sidebar_grab = true;
                    cx.notify();
                }),
            )
    }

    /// 検索の窓への入口
    fn render_search_link(&self, cx: &mut Context<Self>) -> impl IntoElement {
        link_row("search", 0, false, self.theme)
            .mt_2()
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_search(window, cx);
                cx.notify();
            }))
            .child("検索")
            .child(key_hint("Cmd+P", self.theme))
    }

    /// キーで開く付箋のファイル。2つあるときは、01-private でないほう
    fn main_notes(&self) -> Option<&NoteFile> {
        let files = &self.note_files;
        files.iter().find(|f| !f.is_private).or(files.first())
    }

    fn open_notes(&mut self, path: PathBuf) {
        self.open(path);
        // もう開いているときに押したら、外したばかりのものを片づける
        self.checked.clear();
    }

    /// 付箋のファイルへの入口。まだ拾われていない数をつける
    fn render_note_links(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let link = |(i, file): (usize, &NoteFile)| {
            let path = file.path.clone();
            let is_open = self.selected.as_ref() == Some(&file.path);
            link_row("notes", i, is_open, self.theme)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_notes(path.clone());
                    cx.notify();
                }))
                .child(if file.is_private {
                    "付箋（01-private）"
                } else {
                    "付箋"
                })
                .child(
                    div()
                        .text_color(rgb(self.theme.muted))
                        .child(file.open.to_string()),
                )
                .into_any_element()
        };
        self.note_files.iter().enumerate().map(link).collect()
    }

    /// 本文の下に出す、付箋の入力欄
    fn render_draft(&self, draft: &Draft, cx: &mut Context<Self>) -> impl IntoElement {
        let page = match &self.root {
            Some(root) => draft.page.strip_prefix(root).unwrap_or(&draft.page),
            None => &draft.page,
        };
        let quote = if draft.quote.is_empty() {
            "（ページ全体）".to_string()
        } else {
            draft.quote.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        let theme = self.theme;

        div()
            .flex_none()
            .w_full()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(rgb(theme.border))
            .bg(rgb(theme.sidebar_bg))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_action(cx.listener(|this, _: &Submit, window, cx| {
                this.save_note(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                this.close_note(window);
                cx.notify();
            }))
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(page.with_extension("").to_string_lossy().into_owned()),
            )
            .child(div().truncate().text_sm().child(quote))
            .child(
                div()
                    .mt_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(theme.accent))
                            .bg(rgb(theme.bg))
                            .text_color(rgb(theme.strong))
                            .child(draft.input.clone()),
                    )
                    .child(
                        small_button("save-note", "貼る", theme).on_click(cx.listener(
                            |this, _, window, cx| {
                                this.save_note(window, cx);
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        small_button("cancel-note", "やめる", theme).on_click(cx.listener(
                            |this, _, window, cx| {
                                this.close_note(window);
                                cx.notify();
                            },
                        )),
                    ),
            )
            .children(draft.error.clone().map(|error| {
                div()
                    .pt_1()
                    .text_xs()
                    .text_color(rgb(theme.heading))
                    .child(error)
            }))
    }

    /// 右側全体。本文かプロジェクトの一覧かメンバーと、その下の付箋の入力欄
    fn render_main(&self, cx: &mut Context<Self>) -> impl IntoElement {
        // 文を選び終わったら、付箋を貼るボタンを出す
        let can_add = self.draft.is_none()
            && self.selecting.is_none()
            && self.note_page().is_some()
            && self.selection.is_some_and(|s| !s.is_empty());

        div()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .w_full()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .child(self.render_content(cx))
                    .children(self.render_star(cx))
                    .when(self.has_outline(), |d| d.child(self.measure_headings(cx)))
                    // 検索で見つけた場所へ飛ぶ。本文のあとに置くと、文字の場所が決まったあとに呼ばれる
                    .when(self.jump.is_some(), |d| {
                        let viewer = cx.entity().downgrade();
                        d.child(canvas(
                            move |_, window, _| {
                                window.on_next_frame(move |_, cx| {
                                    let _ = viewer.update(cx, |this, cx| {
                                        this.finish_jump();
                                        cx.notify();
                                    });
                                })
                            },
                            |_, _, _, _| {},
                        ))
                    })
                    .when(can_add, |d| {
                        d.child(
                            div()
                                .absolute()
                                .bottom_3()
                                .right_4()
                                // 後ろの本文が押されて、選択が消えるのを防ぐ
                                .occlude()
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(self.theme.border))
                                .bg(rgb(self.theme.sidebar_bg))
                                .child(
                                    small_button("add-note", "付箋を貼る", self.theme)
                                        .text_sm()
                                        .text_color(rgb(self.theme.accent))
                                        .py_1()
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.new_note(window, cx);
                                            cx.notify();
                                        })),
                                ),
                        )
                    }),
            )
            .children(self.notice.clone().map(|notice| {
                div()
                    .flex_none()
                    .px_4()
                    .py_2()
                    .border_t_1()
                    .border_color(rgb(self.theme.border))
                    .bg(rgb(self.theme.sidebar_bg))
                    .text_sm()
                    .text_color(rgb(self.theme.heading))
                    .child(notice)
            }))
            .children(self.draft.as_ref().map(|d| self.render_draft(d, cx)))
    }

    /// プロジェクトの一覧。進行中のものは詳しく、ほかは1行ずつ出す
    fn render_projects(
        &self,
        projects: &[Project],
        back: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let move_project =
            |this: &mut Self, from: &str, to: &str| this.move_item(List::Projects, from, to);
        let today = Local::now().date_naive();
        let (active, others): (Vec<&Project>, Vec<&Project>) =
            projects.iter().partition(|p| p.is_active());
        let theme = self.theme;

        div()
            .id(("projects-page", self.open_count))
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .line_height(relative(1.6))
            .child(
                div()
                    .w_full()
                    .max_w(rems(PROJECTS_WIDTH))
                    .px_8()
                    .py_6()
                    // flex_col で縦に並べると、折り返した行のぶんの高さが足りなくなるので、ただ積む
                    .children(back.map(|back| div().flex().pb_2().child(back)))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_3()
                            .pb_1()
                            .child(
                                div()
                                    .text_2xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(theme.heading))
                                    .child("プロジェクト"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(theme.muted))
                                    .child(format!("進行中 {}", active.len())),
                            )
                            .when(!projects.is_empty(), |d| {
                                d.child(self.order_hint(List::Projects, "期限の順に戻す", cx))
                            }),
                    )
                    .when(projects.is_empty(), |d| {
                        d.child(
                            div().text_color(rgb(theme.muted)).child(
                                "「種類: プロジェクト」と書いた 概要.md が見つかりませんでした",
                            ),
                        )
                    })
                    .children(active.into_iter().enumerate().map(|(i, project)| {
                        let path = project.path.clone();
                        let copy = self.copy_button(("copy-project", i), project.name.clone(), cx);
                        let card = project_card(i, project, today, copy, theme).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.open(path.clone());
                                cx.notify();
                            }),
                        );
                        let (path, name) = (&project.path, &project.name);
                        self.sortable(card, (0, i), self.key(path), name, move_project, cx)
                    }))
                    .when(!others.is_empty(), |d| {
                        d.child(
                            div()
                                .pt_6()
                                .pb_1()
                                .text_sm()
                                .text_color(rgb(theme.muted))
                                .child("進行中ではないもの"),
                        )
                    })
                    .child(
                        div().children(others.into_iter().enumerate().map(|(i, project)| {
                            let path = project.path.clone();
                            let status = match project.status_note.as_str() {
                                "" => project.status.clone(),
                                note => format!("{}（{note}）", project.status),
                            };
                            let copy =
                                self.copy_button(("copy-other", i), project.name.clone(), cx);
                            let row = div()
                                .id(("other-project", i))
                                .flex()
                                .gap_3()
                                .px_3()
                                .py_1()
                                .rounded_md()
                                .text_sm()
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(theme.hover_bg)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open(path.clone());
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .truncate()
                                        .child(project.name.clone()),
                                )
                                .child(copy)
                                .child(
                                    div().flex_none().text_color(rgb(theme.muted)).child(status),
                                );
                            let (path, name) = (&project.path, &project.name);
                            self.sortable(row, (1, i), self.key(path), name, move_project, cx)
                        })),
                    ),
            )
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
                    .text_color(rgb(if is_folder {
                        self.theme.muted
                    } else {
                        self.theme.text
                    }))
                    .when(is_selected, |d| {
                        d.bg(rgb(self.theme.selected_bg))
                            .text_color(rgb(self.theme.strong))
                    })
                    .hover(|s| s.bg(rgb(self.theme.hover_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if is_folder {
                            this.toggle(path.clone());
                        } else {
                            this.follow(path.clone(), cx);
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
                    // 別のアプリで開くものの印
                    .when(papers::is_paper(&node.path), |d| {
                        d.child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(rgb(self.theme.muted))
                                .child("↗"),
                        )
                    })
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
                    .text_color(rgb(self.theme.strong))
                    .child("KB Reader"),
            )
            .child(
                div()
                    .text_color(rgb(self.theme.muted))
                    .child("読みたいMarkdownのフォルダを選んでください。次からは自動で開きます"),
            )
            .child(
                div()
                    .id("open-folder")
                    .px_4()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(self.theme.accent))
                    .text_color(rgb(self.theme.bg))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.85))
                    .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx)))
                    .child("フォルダを開く"),
            )
    }

    fn render_content(&self, cx: &mut Context<Self>) -> AnyElement {
        // リンクをクリックしたときに、この Viewer を呼び出すための控え
        let ctx = RenderCtx {
            viewer: cx.entity().downgrade(),
            next_id: Cell::new(0),
            mini: false,
            file: RefCell::new(self.selected.clone()),
        };
        // かけらの控えは、描くたびに作り直す
        self.pieces.borrow_mut().clear();
        self.outline.headings.borrow_mut().clear();

        // 「戻る」ボタン。戻れるファイルがあるときだけ出す
        let back = (!self.history.is_empty()).then(|| {
            small_button("back", "← 戻る", self.theme)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go_back();
                    cx.notify();
                }))
                .into_any_element()
        });

        if let Some(projects) = &self.projects {
            return self.render_projects(projects, back, cx).into_any_element();
        }
        if let Some(today) = &self.today {
            return self.render_today(today, back, &ctx, cx).into_any_element();
        }
        if let Some(people) = &self.people {
            return self
                .render_people(people, back, &ctx, cx)
                .into_any_element();
        }
        if let Some(meetings) = &self.meetings {
            return self
                .render_meetings(meetings, back, &ctx, cx)
                .into_any_element();
        }
        if let Some(calendar) = &self.calendar {
            return self.render_calendar(calendar, back, cx).into_any_element();
        }

        div()
            .id(("content", self.open_count))
            .flex_1()
            // 中身の幅に引っぱられて枠が広がらないようにする（これがないと長い行が折り返さない）
            .min_w(px(0.))
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.press_content(event, cx);
                    cx.notify();
                }),
            )
            .line_height(relative(1.6))
            .child(self.render_column(back, &ctx))
            .into_any_element()
    }

    /// 本文の列。ミニマップでも同じものを縮めて使う
    fn render_column(&self, back: Option<AnyElement>, ctx: &RenderCtx) -> Div {
        let title = self
            .selected
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned());

        // 幅に上限をつけて、広いウィンドウでも読みやすくする（M4）
        let column = div()
            .w_full()
            .max_w(rems(COLUMN_WIDTH))
            .px_8()
            .py_6()
            .children(back.map(|back| div().flex().pb_2().child(back)));

        // 付箋のファイルでは、外したものを隠す
        let is_notes = self
            .note_files
            .iter()
            .any(|file| self.selected.as_ref() == Some(&file.path));
        let (blocks, hidden) = match &self.document {
            Some(Ok(doc)) if is_notes && !self.show_done_notes => {
                let kept = self.selected.as_ref().map(|path| self.checked_in(path));
                notes::without_done(&doc.blocks, &kept.unwrap_or_default())
            }
            Some(Ok(doc)) => (doc.blocks.iter().collect(), 0),
            _ => (Vec::new(), 0),
        };

        match (&title, &self.document) {
            (Some(title), Some(Ok(doc))) => column
                // 本文の最初の見出しがファイル名と同じなら、名前は重ねて出さない
                .when(!starts_with_title(doc, title), |c| {
                    c.child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(self.theme.heading))
                            .pb_2()
                            .child(self.piece(title.clone(), vec![], ctx, "", String::new())),
                    )
                })
                .child(render_labels(
                    &doc.frontmatter,
                    count_tasks(doc),
                    self.theme,
                ))
                .children(blocks.iter().enumerate().map(|(i, block)| {
                    let prev = i.checked_sub(1).map(|i| blocks[i]);
                    self.render_block(block, prev, ctx)
                }))
                .when(is_notes, |c| {
                    c.when(blocks.is_empty(), |c| {
                        c.child(
                            div()
                                .text_color(rgb(self.theme.muted))
                                .child("貼ってある付箋はありません"),
                        )
                    })
                    .children(self.render_done_switch(hidden, ctx))
                })
                .child(
                    div()
                        .pt_8()
                        .text_xs()
                        .text_color(rgb(self.theme.muted))
                        .child(self.relative_path()),
                ),
            (_, Some(Err(message))) => column
                .text_color(rgb(self.theme.muted))
                .child(message.clone()),
            _ => column
                .text_color(rgb(self.theme.muted))
                .child("左の一覧からファイルを選んでください"),
        }
    }

    /// 付箋の一覧の下に置く、外したものを出す・隠すボタン。切り替えるものがなければ None
    fn render_done_switch(&self, hidden: usize, ctx: &RenderCtx) -> Option<AnyElement> {
        let label = match (self.show_done_notes, hidden) {
            (true, _) => "外した付箋を隠す".to_string(),
            (false, 0) => return None,
            (false, _) => format!("外した付箋も見る（{hidden}枚）"),
        };
        let button = div()
            .pt_4()
            .text_sm()
            .text_color(rgb(self.theme.accent))
            .child(label);
        if ctx.mini {
            return Some(button.into_any_element());
        }
        let viewer = ctx.viewer.clone();
        let button = button
            .id("done-notes")
            .cursor_pointer()
            .hover(|s| s.text_color(rgb(self.theme.strong)))
            .on_click(move |_, _, cx| {
                viewer
                    .update(cx, |this, cx| {
                        this.show_done_notes = !this.show_done_notes;
                        this.selection = None;
                        cx.notify();
                    })
                    .ok();
            });
        Some(button.into_any_element())
    }

    /// ```mermaid のコードなら、図にして返す。1度描いたものは覚えておく
    fn picture(&self, lang: &str, lines: &[String]) -> Option<Picture> {
        if !lang.eq_ignore_ascii_case("mermaid") {
            return None;
        }
        let source = lines.join("\n");
        let mut pictures = self.pictures.borrow_mut();
        pictures
            .entry((source, self.theme.id))
            .or_insert_with_key(|(source, _)| diagram::draw(source, self.theme, &self.rasterize))
            .clone()
    }

    /// 右端のミニマップ。本文をそのまま小さく描いて、今見えている範囲に枠をつける
    fn render_minimap(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ctx = RenderCtx {
            viewer: cx.entity().downgrade(),
            next_id: Cell::new(0),
            mini: true,
            file: RefCell::new(self.selected.clone()),
        };
        // 「戻る」ボタンの分の高さをそろえるために、押せない文字を置く
        let back =
            (!self.history.is_empty()).then(|| div().text_xs().child("← 戻る").into_any_element());
        let column = self.render_column(back, &ctx);

        let scroll = self.scroll.clone();
        let shared = self.minimap.clone();
        let slider_color = self.theme.accent;

        let picture = canvas(
            // 1. 縮めた本文の大きさを決めて、置く場所を計算する。
            //    本文の枠は先に場所が決まっているので、ここで大きさを聞ける
            move |bounds, window, cx| {
                let rem = window.rem_size();
                let page = scroll.bounds().size;
                let real_width = page.width.min(rem * COLUMN_WIDTH).max(px(1.));
                let small_rem = rem * (bounds.size.width / real_width);

                let mut element = div()
                    .w(bounds.size.width)
                    .line_height(relative(1.6))
                    .child(column)
                    .into_any_element();
                let space = size(
                    AvailableSpace::Definite(bounds.size.width),
                    AvailableSpace::MinContent,
                );

                let geometry = window.with_rem_size(Some(small_rem), |window| {
                    let mini = element.layout_as_root(space, window, cx);
                    let geometry = Geometry {
                        page: page.height.into(),
                        max_scroll: scroll.max_offset().height.into(),
                        panel: bounds.size.height.into(),
                        mini: mini.height.into(),
                    };
                    let shift = px(geometry.mini_scroll((-scroll.offset().y).into()));
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        element.prepaint_at(bounds.origin - point(px(0.), shift), window, cx);
                    });
                    geometry
                });
                // 押したときの計算で使うので、覚えておく
                shared.set((bounds, geometry));
                (element, small_rem, geometry, -scroll.offset().y)
            },
            // 2. 縮めた本文を描いて、その上に枠を描く
            move |bounds, (mut element, small_rem, geometry, offset), window, cx| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    window.with_rem_size(Some(small_rem), |window| element.paint(window, cx));
                    if geometry.max_scroll > 0. {
                        let top = px(geometry.slider_top(offset.into()));
                        let slider = Bounds::new(
                            bounds.origin + point(px(0.), top),
                            size(bounds.size.width, px(geometry.slider_height())),
                        );
                        window.paint_quad(fill(slider, color(slider_color).opacity(0.2)));
                    }
                });
            },
        )
        .size_full();

        div()
            .w(rems(MINIMAP_WIDTH))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(rgb(self.theme.border))
            .child(div().flex().justify_end().p_1().child(
                small_button("close-minimap", "閉じる ▸", self.theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.set_minimap_open(false);
                        cx.notify();
                    },
                )),
            ))
            .child(
                div()
                    .id("minimap")
                    .flex_1()
                    .min_h(px(0.))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.press_minimap(event.position.y);
                            cx.notify();
                        }),
                    )
                    // ミニマップの上でホイールを回しても、本文が動くようにする
                    .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                        let delta = event.delta.pixel_delta(window.line_height()).y;
                        let max = this.scroll.max_offset().height;
                        let y = (this.scroll.offset().y + delta).clamp(-max, px(0.));
                        this.scroll.set_offset(point(px(0.), y));
                        cx.notify();
                    }))
                    .child(picture),
            )
    }

    /// ミニマップを押した。枠の外なら、まずそこへ移る。そのまま動かせるように、つかんだ場所を覚える
    fn press_minimap(&mut self, y: Pixels) {
        let (bounds, geometry) = self.minimap.get();
        let y: f32 = (y - bounds.top()).into();
        let mut scroll: f32 = (-self.scroll.offset().y).into();
        let top = geometry.slider_top(scroll);
        if y < top || y > top + geometry.slider_height() {
            scroll = geometry.scroll_for_click(y, scroll);
            self.scroll.set_offset(point(px(0.), px(-scroll)));
        }
        self.minimap_grab = Some(y - geometry.slider_top(scroll));
    }

    /// マウスのボタンを離した
    fn end_drag(&mut self) {
        if self.sidebar_grab {
            self.sidebar_grab = false;
            let width = self.sidebar_width;
            Config::update(|config| config.sidebar_width = Some(width));
        }
        self.minimap_grab = None;
        self.selecting = None;
    }

    /// ミニマップの枠をつかんだまま動かした
    fn drag_minimap(&mut self, y: Pixels) {
        if let Some(grab) = self.minimap_grab {
            let (bounds, geometry) = self.minimap.get();
            let scroll = geometry.scroll_for_drag((y - bounds.top()).into(), grab);
            self.scroll.set_offset(point(px(0.), px(-scroll)));
        }
    }

    /// ブロック1つを、画面の部品にする（M3）
    fn render_block(&self, block: &Block, prev: Option<&Block>, ctx: &RenderCtx) -> AnyElement {
        // コピーしたときの、1つ前のブロックとのあいだ。箇条書きどうしは詰め、ほかは1行あける
        let gap = match (prev, block) {
            (Some(Block::ListItem { .. }), Block::ListItem { .. }) => "\n",
            _ => "\n\n",
        };
        // ブロックの中の i 行目の前に入れるもの
        let before = |i: usize| if i == 0 { gap } else { "\n" };
        match block {
            Block::Heading { level, text } => {
                if !ctx.mini {
                    let heading = Heading {
                        level: *level,
                        text: markdown::inline(text).0,
                        piece: self.pieces.borrow().len(),
                    };
                    self.outline.headings.borrow_mut().push(heading);
                }
                let d = div()
                    .text_color(rgb(self.theme.heading))
                    .child(self.rich_text(text, ctx, gap, String::new()));
                match level {
                    1 => d.text_2xl().font_weight(FontWeight::BOLD).pt_6().pb_2(),
                    2 => d
                        .text_xl()
                        .font_weight(FontWeight::BOLD)
                        .pt_6()
                        .pb_1()
                        .mb_2()
                        .when(!ctx.mini, |d| d.border_b_1())
                        .border_color(rgb(self.theme.border)),
                    _ => d.text_lg().font_weight(FontWeight::SEMIBOLD).pt_4().pb_1(),
                }
                .into_any_element()
            }
            Block::Paragraph(lines) => div()
                .pb_3()
                .children(lines.iter().enumerate().map(|(i, line)| {
                    div().child(self.rich_text(line, ctx, before(i), String::new()))
                }))
                .into_any_element(),
            Block::ListItem {
                at,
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
                // コピーしたときは、Markdown の書き方に戻す
                let copied_mark = match marker {
                    Marker::Bullet => "- ".to_string(),
                    Marker::Number(n) => format!("{n}. "),
                    Marker::Task(false) => "- [ ] ".to_string(),
                    Marker::Task(true) => "- [x] ".to_string(),
                };
                let prefix = "  ".repeat(*indent as usize) + &copied_mark;
                div()
                    .flex()
                    .gap_2()
                    .pl(rems(*indent as f32 * 1.25))
                    .pb_1()
                    .child(self.render_mark(mark, marker, *at, text, ctx))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .when(done, |d| d.text_color(rgb(self.theme.muted)).line_through())
                            .child(self.rich_text(text, ctx, gap, prefix)),
                    )
                    .into_any_element()
            }
            Block::Quote(lines) => div()
                .my_2()
                .pl_3()
                .border_l_2()
                .border_color(rgb(self.theme.muted))
                .text_color(rgb(self.theme.muted))
                .children(lines.iter().enumerate().map(|(i, line)| {
                    div().child(self.rich_text(line, ctx, before(i), String::new()))
                }))
                .into_any_element(),
            Block::Rule => div()
                .my_4()
                .h(px(1.))
                .bg(rgb(self.theme.border))
                .into_any_element(),
            Block::Code { lang, lines } => {
                if let Some(picture) = self.picture(lang, lines) {
                    return self.render_picture(picture, None, ctx);
                }
                div()
                    .my_2()
                    .p_3()
                    .rounded_md()
                    .bg(rgb(self.theme.code_bg))
                    .font_family(CODE_FONT)
                    .text_sm()
                    .line_height(relative(1.5))
                    .when(!lang.is_empty(), |d| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(rgb(self.theme.muted))
                                .child(lang.clone()),
                        )
                    })
                    .children(lines.iter().enumerate().map(|(i, line)| {
                        // 空行は高さが0になって詰まるので、空白を1つ入れて残す
                        let line = if line.is_empty() { " " } else { line };
                        div().child(self.piece(
                            line.to_string(),
                            vec![],
                            ctx,
                            before(i),
                            String::new(),
                        ))
                    }))
                    .into_any_element()
            }
            Block::Table(rows) => div()
                .my_2()
                .border_1()
                .border_color(rgb(self.theme.border))
                .rounded_md()
                .text_sm()
                .children(rows.iter().enumerate().map(|(i, row)| {
                    div()
                        .flex()
                        .when(i == 0, |d| {
                            d.bg(rgb(self.theme.code_bg))
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(i > 0 && !ctx.mini, |d| {
                            d.border_t_1().border_color(rgb(self.theme.border))
                        })
                        .children(row.iter().enumerate().map(|(j, cell)| {
                            // 表は、マスのあいだをタブにする。Excel に貼ると、そのまま表になる
                            let before = if j == 0 { before(i) } else { "\t" };
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .px_2()
                                .py_1()
                                .child(self.rich_text(cell, ctx, before, String::new()))
                        }))
                }))
                .into_any_element(),
        }
    }

    /// 箇条書きの頭の印。チェックボックスは、押すとつけたり外したりできる
    fn render_mark(
        &self,
        mark: String,
        marker: &Marker,
        at: usize,
        text: &str,
        ctx: &RenderCtx,
    ) -> AnyElement {
        let theme = self.theme;
        let done = *marker == Marker::Task(true);
        let mark = div()
            .flex_none()
            .min_w(rems(0.9))
            .text_color(rgb(if done { theme.accent } else { theme.muted }))
            .child(mark);
        let file = ctx.file.borrow().clone();
        let (Marker::Task(_), Some(file), false) = (marker, file, ctx.mini) else {
            return mark.into_any_element();
        };
        let viewer = ctx.viewer.clone();
        let text = text.to_string();
        mark.id(("check", ctx.next_id()))
            .cursor_pointer()
            .hover(|s| s.text_color(rgb(theme.strong)))
            .on_click(move |_, _, cx| {
                viewer
                    .update(cx, |this, cx| {
                        this.toggle_task(&file, at, &text, done);
                        cx.notify();
                    })
                    .ok();
            })
            .into_any_element()
    }

    /// 選択できる文字のかけらを1つ作る。選ばれている部分には色をつける。
    /// 場所を調べるための控え（layout）を、上から順に覚えておく
    fn piece(
        &self,
        text: String,
        highlights: Vec<(Range<usize>, HighlightStyle)>,
        ctx: &RenderCtx,
        before: &'static str,
        prefix: String,
    ) -> StyledText {
        if ctx.mini {
            return StyledText::new(text).with_highlights(highlights);
        }
        let mut pieces = self.pieces.borrow_mut();
        let selected = self
            .selection
            .and_then(|s| s.range_in(pieces.len(), text.len()))
            // ファイルが書き変わって、文字の途中になってしまったとき
            .filter(|r| text.is_char_boundary(r.start) && text.is_char_boundary(r.end));
        let mut highlights = highlights;
        if let Some(selected) = selected {
            let background_color = Some(color(self.theme.accent).opacity(0.35));
            let mark = HighlightStyle {
                background_color,
                ..Default::default()
            };
            // 太字などの範囲を、選択の端で切り分ける
            highlights = combine_highlights(highlights, [(selected.clone(), mark)]).collect();
            // コードはもともと背景に色があるので、選んだところは選択の色で上書きする
            for (range, style) in &mut highlights {
                if selected.start <= range.start && range.end <= selected.end {
                    style.background_color = background_color;
                }
            }
        }
        let styled = StyledText::new(text.clone()).with_highlights(highlights);
        // コードの空行は、画面では空白を1つ入れている。コピーするときは空にする
        let text = if text == " " { String::new() } else { text };
        pieces.push((
            Piece {
                before,
                prefix,
                text,
            },
            styled.layout().clone(),
        ));
        styled
    }

    /// 画面の場所から、いちばん近い文字の場所を探す
    fn position_at(&self, mouse: Point<Pixels>) -> Option<Position> {
        let pieces = self.pieces.borrow();
        // 上下に近いものを先に、同じなら左右に近いもの（表のマス）を選ぶ
        let away = |v: Pixels, from: Pixels, to: Pixels| (from - v).max(v - to).max(px(0.));
        let distance = |layout: &TextLayout| {
            let b = layout.bounds();
            (
                away(mouse.y, b.top(), b.bottom()),
                away(mouse.x, b.left(), b.right()),
            )
        };
        let (piece, (content, layout)) = pieces.iter().enumerate().min_by(|(_, a), (_, b)| {
            distance(&a.1)
                .partial_cmp(&distance(&b.1))
                .unwrap_or(Ordering::Equal)
        })?;

        let b = layout.bounds();
        if mouse.y < b.top() {
            return Some(Position { piece, byte: 0 });
        }
        let end = content.text.len();
        if mouse.y > b.bottom() {
            return Some(Position { piece, byte: end });
        }
        let mut byte = match layout.index_for_position(mouse) {
            Ok(byte) | Err(byte) => byte.min(end),
        };
        // 文字の右半分にいるなら、その文字の後ろにする
        if let Some(c) = content
            .text
            .get(byte..)
            .and_then(|rest| rest.chars().next())
        {
            let next = byte + c.len_utf8();
            if let (Some(left), Some(right)) = (
                layout.position_for_index(byte),
                layout.position_for_index(next),
            ) {
                if left.y == right.y && mouse.x > (left.x + right.x) / 2. {
                    byte = next;
                }
            }
        }
        Some(Position { piece, byte })
    }

    /// 本文でマウスを押した。1回なら選び始め、2回ならことば、3回ならひとかたまりを選ぶ
    fn press_content(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(at) = self.position_at(event.position) else {
            return;
        };
        let whole = |range: Range<usize>| Selection {
            anchor: Position {
                byte: range.start,
                ..at
            },
            head: Position {
                byte: range.end,
                ..at
            },
        };
        if event.click_count >= 2 {
            let pieces = self.pieces.borrow();
            let text = &pieces[at.piece].0.text;
            self.selection = Some(whole(if event.click_count == 2 {
                word_at(text, at.byte)
            } else {
                0..text.len()
            }));
            return;
        }
        // shift を押しながらなら、前に選び始めた場所から、ここまで
        let anchor = match self.selection {
            Some(selection) if event.modifiers.shift => selection.anchor,
            _ => at,
        };
        self.selection = Some(Selection { anchor, head: at });
        self.mouse = event.position;

        // ドラッグしているあいだ、本文の上下にはみ出したらスクロールする。
        // マウスを止めていても進むように、短い間隔で確かめる。離すと、この処理ごと捨てる
        self.selecting = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                if this.update(cx, |this, cx| this.auto_scroll(cx)).is_err() {
                    break;
                }
            }
        }));
    }

    /// ドラッグでマウスが動いた
    fn drag_selection(&mut self, mouse: Point<Pixels>) {
        self.mouse = mouse;
        if let (Some(head), Some(selection)) = (self.position_at(mouse), &mut self.selection) {
            selection.head = head;
        }
    }

    /// ドラッグ中に、本文の上下の端の近くか、その外にいたら、その方向へスクロールする。
    /// 端の内側から始めるのは、画面いっぱいに広げていると、外に出られないため
    fn auto_scroll(&mut self, cx: &mut Context<Self>) {
        // 押しただけで、まだ動かしていないとき
        if self.selection.is_none_or(|s| s.is_empty()) {
            return;
        }
        let bounds = self.scroll.bounds();
        let top = bounds.top() + px(24.);
        let bottom = bounds.bottom() - px(24.);
        let over = if self.mouse.y < top {
            self.mouse.y - top
        } else if self.mouse.y > bottom {
            self.mouse.y - bottom
        } else {
            return;
        };
        // 遠くまで引っぱるほど速く。ただし速すぎないようにする
        let step = (over * 0.3).clamp(px(-30.), px(30.));
        let max = self.scroll.max_offset().height;
        let y = (self.scroll.offset().y - step).clamp(-max, px(0.));
        self.scroll.set_offset(point(px(0.), y));
        self.drag_selection(self.mouse);
        cx.notify();
    }

    /// 選んでいる文字。何も選んでいなければ空
    fn selected_text(&self) -> String {
        let pieces: Vec<Piece> = self.pieces.borrow().iter().map(|p| p.0.clone()).collect();
        self.selection.map(|s| s.text(&pieces)).unwrap_or_default()
    }

    /// 付箋を貼る先のファイル
    fn note_page(&self) -> Option<&PathBuf> {
        let from_people = || self.people.as_ref().and_then(People::page);
        let from_meetings = || self.meetings.as_ref()?.current.as_ref();
        let page = self.selected.as_ref().or_else(from_people);
        page.or_else(from_meetings)
    }

    /// 付箋の入力欄を出す。書きかけがあれば、文字は残して、貼る先だけを今選んでいるところに変える
    fn new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let quote = self.selected_text();
        let page = self.note_page().cloned();
        match (&mut self.draft, page) {
            // 何も選んでいなければ、前の貼る先のまま続きを書く
            (Some(_), _) if quote.is_empty() => {}
            (Some(draft), Some(page)) => {
                draft.page = page;
                draft.quote = quote;
            }
            (None, Some(page)) => {
                self.draft = Some(Draft {
                    page,
                    quote,
                    input: cx.new(|cx| TextInput::new("ここ古い、調べて、など", cx)),
                    error: None,
                });
            }
            // プロジェクトの一覧など、ページを開いていないとき
            (_, None) => {}
        }
        if let Some(draft) = &self.draft {
            draft.input.read(cx).focus_handle.focus(window);
        }
    }

    /// 付箋をファイルに書いて、入力欄を閉じる
    fn save_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(draft), Some(root)) = (&mut self.draft, &self.root) else {
            return;
        };
        let input = draft.input.read(cx);
        // 変換を決める Enter では貼らない。空のままでも貼らない
        if input.is_composing() || input.text().trim().is_empty() {
            return;
        }
        let time = Local::now().format("%Y-%m-%d %H:%M").to_string();
        match notes::add(&draft.page, root, &draft.quote, input.text(), &time) {
            Ok(()) => {
                self.close_note(window);
                self.selection = None;
                self.reload();
            }
            // 書いた文字をなくさないように、入力欄は開いたままにする
            Err(e) => draft.error = Some(format!("書き込めませんでした：{e}")),
        }
    }

    fn close_note(&mut self, window: &mut Window) {
        self.draft = None;
        self.focus_handle.focus(window);
    }

    /// 選んでいる文字をコピーする。何も選んでいなければ、クリップボードはそのまま
    fn copy(&self, cx: &mut Context<Self>) {
        let text = self.selected_text();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// 本文を全部選ぶ
    fn select_all(&mut self) {
        let pieces = self.pieces.borrow();
        if let Some((last, (content, _))) = pieces.iter().enumerate().next_back() {
            self.selection = Some(Selection {
                anchor: Position { piece: 0, byte: 0 },
                head: Position {
                    piece: last,
                    byte: content.text.len(),
                },
            });
        }
    }

    /// 行の中の装飾（太字・コード・リンク）をつけた文字にする（M5）。
    /// 飛び先が見つかったリンクは、クリックするとそのページを開く
    fn rich_text(
        &self,
        src: &str,
        ctx: &RenderCtx,
        before: &'static str,
        prefix: String,
    ) -> AnyElement {
        let (mut text, mut spans) = markdown::inline(src);

        // 表示できる画像は、文字から外して、行の上か下に出す。
        // 表示できないものは、名前の文字のまま残る
        let mut above = Vec::new();
        let mut below = Vec::new();
        let mut copied = String::new();
        let mut i = 0;
        while i < spans.len() {
            let (range, kind) = &spans[i];
            let shown = match kind {
                Inline::Image(embed) => self.photo(embed, ctx).map(|p| (p, embed.clone())),
                _ => None,
            };
            let Some((picture, embed)) = shown else {
                i += 1;
                continue;
            };
            let first = text[..range.start].trim().is_empty();
            let side = if first { &mut above } else { &mut below };
            side.push(self.render_picture(picture, embed.width, ctx));
            // コピーしたときは、書いてあるままの文字にする
            copied += &embed.src;
            markdown::cut(&mut text, &mut spans, i);
        }
        if !copied.is_empty() {
            let only = text.trim().is_empty();
            if only {
                text.clear();
                spans.clear();
            }
            let words = self.styled_text(text, spans, ctx, before, prefix + &copied);
            return div()
                .children(above)
                // 画像だけの行では、文字の分の高さをとらない
                .child(div().when(only, |d| d.h(px(0.))).child(words))
                .children(below)
                .into_any_element();
        }
        self.styled_text(text, spans, ctx, before, prefix)
    }

    /// ページに貼ってある画像を読む。表示できないものは None
    fn photo(&self, embed: &Embed, ctx: &RenderCtx) -> Option<Picture> {
        let file = ctx.file.borrow();
        let (page, root) = (file.as_ref()?, self.root.as_ref()?);
        self.photos.borrow_mut().get(embed, page, root)
    }

    /// 装飾の範囲に、色や太さをつける
    fn styled_text(
        &self,
        text: String,
        spans: Vec<(Range<usize>, Inline)>,
        ctx: &RenderCtx,
        before: &'static str,
        prefix: String,
    ) -> AnyElement {
        let mut highlights = Vec::new();
        // クリックできる範囲と、その飛び先
        let mut link_ranges = Vec::new();
        let mut link_targets = Vec::new();

        for (range, kind) in spans {
            let style = match kind {
                Inline::Bold => HighlightStyle {
                    font_weight: Some(FontWeight::BOLD),
                    color: Some(color(self.theme.strong)),
                    ..Default::default()
                },
                Inline::Code => HighlightStyle {
                    color: Some(color(self.theme.code_text)),
                    background_color: Some(color(self.theme.code_bg)),
                    ..Default::default()
                },
                Inline::Image(_) => HighlightStyle {
                    color: Some(color(self.theme.muted)),
                    ..Default::default()
                },
                Inline::Link(target) => match self.resolve(&target) {
                    Some(path) => {
                        link_ranges.push(range.clone());
                        link_targets.push(path);
                        HighlightStyle {
                            color: Some(color(self.theme.accent)),
                            ..Default::default()
                        }
                    }
                    // 飛び先が見つからないリンク（URLを含む）は、色を薄くして区別する
                    None => HighlightStyle {
                        color: Some(color(self.theme.muted)),
                        ..Default::default()
                    },
                },
            };
            highlights.push((range, style));
        }

        let styled = self.piece(text, highlights, ctx, before, prefix);
        if link_ranges.is_empty() || ctx.mini {
            return styled.into_any_element();
        }

        // クリックできる文字。名札は、本文の中でかぶらないように番号を振る
        let viewer = ctx.viewer.clone();
        InteractiveText::new(("text", ctx.next_id()), styled)
            .on_click(link_ranges, move |index, _window, cx| {
                let path = link_targets[index].clone();
                viewer
                    .update(cx, |this, cx| {
                        // リンクの文字をドラッグで選んだだけのときは、移らない
                        if this.selection.is_some_and(|s| !s.is_empty()) {
                            return;
                        }
                        this.follow(path, cx);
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
        self.measure_room(window);
        // 前のページの画像を、画面の部品のメモリからも片づける
        for image in self.photos.get_mut().take_unused() {
            cx.drop_image(image, Some(window));
        }
        // 絞り込みの欄が画面から消えたのに、キーがそこに届いたままだと、どのキーも効かなくなる
        let shows_filter = self.meetings.as_ref().is_some_and(|m| m.current.is_none());
        if !shows_filter && self.meeting_filter.read(cx).focus_handle.is_focused(window) {
            self.focus_handle.focus(window);
        }

        let base = div()
            .size_full()
            .relative()
            .bg(rgb(self.theme.bg))
            .text_color(rgb(self.theme.text))
            // キー操作を受け取る
            .track_focus(&self.focus_handle)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, _| this.focus_handle.focus(window)),
            )
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| {
                if this.picture_in_front() {
                    this.step_picture(1, window, cx);
                } else {
                    this.set_zoom(this.zoom + 0.1);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                if this.picture_in_front() {
                    this.step_picture(-1, window, cx);
                } else {
                    this.set_zoom(this.zoom - 0.1);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| {
                if this.picture_in_front() {
                    this.fit_picture(cx);
                } else {
                    this.set_zoom(1.0);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Reload, _, cx| {
                this.reload();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleSettings, window, cx| {
                this.toggle_settings(window, cx);
                cx.notify();
            }))
            // ミニマップをつかんだときや文字を選んでいるとき、外にはみ出しても続けられるように、画面全体で受け取る
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.minimap_grab.is_none() && this.selecting.is_none() && !this.sidebar_grab {
                    return;
                }
                if !event.dragging() {
                    // ウィンドウの外でボタンを離したとき
                    this.end_drag();
                } else if this.sidebar_grab {
                    this.set_sidebar_width(event.position.x, window);
                } else if this.selecting.is_some() {
                    this.drag_selection(event.position);
                } else {
                    this.drag_minimap(event.position.y);
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.end_drag();
                    // 選び終わったので、付箋のボタンを出す
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.end_drag();
                    // 選び終わったので、付箋のボタンを出す
                    cx.notify();
                }),
            )
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| {
                this.select_all();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleMinimap, _, cx| {
                this.set_minimap_open(!this.minimap_open);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.set_sidebar_open(!this.sidebar_open);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ShowProjects, _, cx| {
                this.open_menu(Menu::Projects);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ShowPeople, _, cx| {
                this.open_menu(Menu::People);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ShowToday, _, cx| {
                this.open_menu(Menu::Today);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ShowMeetings, _, cx| {
                this.open_menu(Menu::Meetings);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ShowCalendar, _, cx| {
                this.open_menu(Menu::Calendar);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &WriteMemo, window, cx| {
                this.toggle_memo(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ShowNotes, _, cx| {
                if let Some(file) = this.main_notes() {
                    this.open_notes(file.path.clone());
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &ClosePicture, window, cx| {
                // 重なっているときは、手前の設定から閉じる
                if this.settings_open {
                    this.close_settings(window, cx);
                } else {
                    this.zoomed = None;
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NewNote, window, cx| {
                this.new_note(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Search, window, cx| {
                this.toggle_search(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleBookmark, _, cx| {
                this.toggle_bookmark();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &GoBack, _, cx| {
                this.go_back();
                cx.notify();
            }));

        if self.root.is_none() {
            return base.child(self.render_welcome(cx));
        }
        let has_page = matches!(self.document, Some(Ok(_)));
        base.flex()
            .when(self.sidebar_open, |d| d.child(self.render_sidebar(cx)))
            .child(self.render_main(cx))
            .when(self.has_outline(), |d| {
                d.child(self.render_outline(window, cx))
            })
            .when(has_page && self.minimap_open, |d| {
                d.child(self.render_minimap(cx))
            })
            // 閉じているときは、右上に開くボタンだけを出す
            .when(has_page && !self.minimap_open, |d| {
                d.child(div().absolute().top_1().right_1().child(
                    small_button("open-minimap", "◂ ミニマップ", self.theme).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.set_minimap_open(true);
                            cx.notify();
                        },
                    )),
                ))
            })
            .when(!self.sidebar_open, |d| {
                d.child(div().absolute().top_1().left_1().child(
                    small_button("open-sidebar", "» 一覧", self.theme).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.set_sidebar_open(true);
                            cx.notify();
                        },
                    )),
                ))
            })
            .children(
                self.zoomed
                    .as_ref()
                    .map(|z| self.render_zoomed(z, window, cx)),
            )
            .when(self.settings_open, |d| d.child(self.render_settings(cx)))
            .children(self.search.as_ref().map(|s| self.render_search(s, cx)))
            .when(self.memo_open, |d| d.child(self.render_memo(cx)))
    }
}

/// 本文を描くあいだだけ使う道具
struct RenderCtx {
    /// ミニマップ用か。リンクは押せなくし、細い線は省く（1pxの線は縮まず、位置がずれるため）
    mini: bool,
    /// リンクをクリックしたときに呼び出す Viewer
    viewer: WeakEntity<Viewer>,
    /// クリックできる文字の名札の番号
    next_id: Cell<usize>,
    /// 今描いているブロックが入っているファイル。チェックボックスを押したときに書き換える先
    file: RefCell<Option<PathBuf>>,
}

impl RenderCtx {
    /// 次に描くブロックが、どのファイルのものかを決める
    fn set_file(&self, file: Option<PathBuf>) {
        self.file.replace(file);
    }

    fn next_id(&self) -> usize {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }
}

/// テーマの見本。背景・見出し・リンク・コードの色を並べる
fn swatch(theme: &Theme) -> impl IntoElement + use<> {
    div()
        .flex_none()
        .flex()
        .gap(px(2.))
        .p(px(3.))
        .rounded_sm()
        .border_1()
        .border_color(rgb(theme.muted))
        .bg(rgb(theme.bg))
        .children(
            [theme.heading, theme.accent, theme.code_text]
                .map(|color| div().size(px(6.)).rounded_full().bg(rgb(color))),
        )
}

/// 進行中のプロジェクト1つ分の枠。押したときの動きは、呼ぶ側でつける
fn project_card(
    index: usize,
    project: &Project,
    today: NaiveDate,
    copy: gpui::Stateful<Div>,
    theme: &'static Theme,
) -> gpui::Stateful<Div> {
    let (deadline, is_near) = match &project.deadline {
        Deadline::Date(date) => {
            let (left, is_near) = days_left(*date, today);
            (format!("{}（{left}）", date.format("%-m/%-d")), is_near)
        }
        Deadline::Text(text) if text.is_empty() => ("未定".to_string(), false),
        Deadline::Text(text) => (text.clone(), false),
    };
    let (done, total) = project.milestones;

    div()
        .id(("project", index))
        .w_full()
        .mt_3()
        .px_4()
        .py_3()
        .rounded_lg()
        .border_1()
        .border_color(rgb(theme.border))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(theme.hover_bg)))
        // 1行目：名前と、最後に変えた日
        .child(
            div()
                .flex()
                .items_baseline()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme.strong))
                        .child(project.name.clone()),
                )
                .children(project.updated.map(|date| {
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(days_ago(date, today))
                }))
                .child(copy),
        )
        // 2行目：期限と、マイルストーンの進み
        .child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .pt_1()
                .text_xs()
                .text_color(rgb(theme.muted))
                .child(
                    div()
                        .when(is_near, |d| {
                            d.text_color(rgb(theme.heading))
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .child(format!("期限 {deadline}")),
                )
                .when(total > 0, |d| d.child(progress((done, total), theme))),
        )
        // 下：残っているマイルストーンと、まだ決めていないこと
        .child(
            div()
                .w_full()
                .flex()
                .justify_between()
                .pt_2()
                .child(project_items("残っていること", &project.next, theme))
                .child(project_items(
                    "まだ決めていないこと",
                    &project.undecided,
                    theme,
                )),
        )
}

/// 進みの棒と、(できた数, 全部の数)。全部の数が0のときは呼ばない
fn progress((done, total): (usize, usize), theme: &Theme) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .w(rems(6.))
                .h(px(4.))
                .rounded_full()
                .bg(rgb(theme.selected_bg))
                .child(
                    div()
                        .h_full()
                        .w(relative(done as f32 / total as f32))
                        .rounded_full()
                        .bg(rgb(theme.accent)),
                ),
        )
        .child(format!("{done}/{total}"))
}

/// 見出しと、その下の短い一覧。多いときは「ほか○件」にまとめる
fn project_items(title: &'static str, items: &[String], theme: &'static Theme) -> Div {
    let rest = items.len().saturating_sub(ITEMS_SHOWN);
    // 片方が空でも、左右の位置がそろうように、幅は半分ずつ取っておく
    let column = div().w(relative(0.48)).flex_none().text_sm();
    if items.is_empty() {
        return column;
    }
    column
        .child(div().text_xs().text_color(rgb(theme.muted)).child(title))
        .children(items.iter().take(ITEMS_SHOWN).map(|item| {
            div()
                .relative()
                .w_full()
                .pl_4()
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .text_color(rgb(theme.muted))
                        .child("・"),
                )
                .child(
                    div()
                        .w_full()
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(item.clone()),
                )
        }))
        .when(rest > 0, |d| {
            d.child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(format!("ほか{rest}件")),
            )
        })
}

/// 左の一覧の上に置く、入口の1行
fn link_row(
    name: &'static str,
    number: usize,
    is_open: bool,
    theme: &'static Theme,
) -> gpui::Stateful<Div> {
    div()
        .id((name, number))
        .flex()
        .justify_between()
        .mx_1()
        .px_2()
        .py(rems(0.2))
        .rounded_md()
        .text_sm()
        .cursor_pointer()
        .when(is_open, |d| {
            d.bg(rgb(theme.selected_bg)).text_color(rgb(theme.strong))
        })
        .hover(|s| s.bg(rgb(theme.hover_bg)))
}

/// 入口の右端に薄く出す、開くためのキー
fn key_hint(keys: &str, theme: &Theme) -> Div {
    div()
        .flex_none()
        .text_color(rgb(theme.muted))
        .child(settings_view::key_label(keys))
}

/// 曜日の1文字
fn weekday(date: NaiveDate) -> &'static str {
    ["月", "火", "水", "木", "金", "土", "日"][date.weekday().num_days_from_monday() as usize]
}

/// 小さな文字のボタン
fn small_button(id: &'static str, label: &'static str, theme: &Theme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .px_2()
        .rounded_md()
        .text_xs()
        .text_color(rgb(theme.muted))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(theme.hover_bg)).text_color(rgb(theme.strong)))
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
fn render_labels(
    items: &[(String, String)],
    (done, total): (usize, usize),
    theme: &Theme,
) -> impl IntoElement + use<> {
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
                .bg(rgb(theme.code_bg))
                .text_xs()
                .text_color(rgb(theme.muted))
                .child(label)
        }))
}

fn color(hex: u32) -> gpui::Hsla {
    let rgba: Rgba = rgb(hex);
    rgba.into()
}
