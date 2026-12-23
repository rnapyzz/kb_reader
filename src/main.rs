// Windows でダブルクリックしたときに、黒いターミナルの窓を出さない。
// ただし debug ビルド（cargo run）では、println! が見えるように窓を残す
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod config;
mod input;
mod markdown;
mod minimap;
mod notes;
mod people;
mod projects;
mod search;
mod selection;
mod theme;
mod tree;
mod viewer;

use std::path::PathBuf;

use gpui::{
    App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

use config::Config;
use viewer::Viewer;

/// 開くフォルダを決める。
/// 1. 起動するときにパスを渡されたら、それを使う（`cargo run -- ~/vault/...`。設定には保存しない）
/// 2. なければ、設定ファイルに覚えているフォルダ
/// 3. どちらもなければ None。画面で選んでもらう
fn initial_root() -> Option<PathBuf> {
    let from_args = std::env::args().nth(1).map(PathBuf::from);
    from_args
        .filter(|root| root.is_dir())
        .or_else(|| Config::load().root.filter(|root| root.is_dir()))
}

fn main() {
    let root = initial_root();
    let config = Config::load();
    let zoom = config.zoom.unwrap_or(1.0);
    let minimap_open = config.minimap.unwrap_or(true);
    let theme = theme::find(config.theme.as_deref());

    Application::new().run(move |cx: &mut App| {
        // キーと操作を結びつける（文字の大きさ、戻る、読み直し、テーマ）
        viewer::bind_keys(cx);
        input::bind_keys(cx);

        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Markdownビューワー".into()),
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1100.), px(760.)),
                cx,
            ))),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| Viewer::new(root, zoom, theme, minimap_open, window, cx));
            // 開いたらすぐキー操作を受け取れるようにする
            view.read(cx).focus_handle.focus(window);
            view
        })
        .unwrap();
        cx.on_window_closed(|cx| cx.quit()).detach();
    });
}
