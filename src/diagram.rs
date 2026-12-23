//! ```mermaid の中身を、図の画像にする。
//! 図の形を決めるのは mermaid-svg で、ここは色を合わせることと、画像に変えることだけ

use std::{panic, sync::Arc};

use gpui::{App, Image, ImageFormat, RenderImage};
use image::{Frame, RgbaImage};

use crate::theme::Theme;

/// 図の文字のフォント。前から順に、パソコンに入っているものが使われる
const FONT: &str = "Hiragino Sans, Yu Gothic UI, Meiryo, sans-serif";
/// にじまないように、画面に出す大きさの何倍で描くか
const SCALE: f32 = 2.;
/// 画像の1辺の上限（ピクセル）
const MAX_SIDE: f32 = 8192.;

/// 描き終わった図
#[derive(Clone)]
pub struct Picture {
    pub image: Arc<RenderImage>,
    /// 文字の大きさが標準のときの幅
    pub width: f32,
}

/// SVG を画像に変えるもの。GPUI の中の部品を使う
pub type Rasterize = Box<dyn Fn(String) -> Option<Arc<RenderImage>>>;

pub fn rasterizer(cx: &App) -> Rasterize {
    let renderer = cx.svg_renderer();
    Box::new(move |svg| {
        Image::from_bytes(ImageFormat::Svg, svg.into_bytes())
            .to_image_data(renderer.clone())
            .ok()
    })
}

/// 図にする。書き方が合わず図にできないものは None（画面には、書いてある文字のまま出す）
pub fn draw(source: &str, theme: &Theme, rasterize: &Rasterize) -> Option<Picture> {
    let (svg, width) = enlarge(&svg(source, theme)?)?;
    let drawn = rasterize(svg)?;
    let size = drawn.size(0);
    let bytes = drawn.as_bytes(0)?.to_vec();
    let mut image = RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, bytes)?;
    for pixel in image.pixels_mut() {
        // GPUI の画像は青・緑・赤の順で、色に透明度を掛けない形。SVG だけは変換されずに来るので、そろえる
        let [r, g, b, a] = pixel.0;
        let plain = |c: u8| match a {
            0 => 0,
            _ => (c as u16 * 255 / a as u16).min(255) as u8,
        };
        pixel.0 = [plain(b), plain(g), plain(r), a];
    }
    Some(Picture {
        image: Arc::new(RenderImage::new(vec![Frame::new(image)])),
        width,
    })
}

/// SVG の先頭に書いてある大きさを、SCALE 倍に書き換える。もとの幅も返す
fn enlarge(svg: &str) -> Option<(String, f32)> {
    let (head, body) = svg.split_at(svg.find('>')?);
    let view = head.split_once("viewBox=\"")?.1.split_once('"')?.0;
    let numbers: Vec<f32> = view.split(' ').filter_map(|n| n.parse().ok()).collect();
    let [_, _, width, height] = numbers[..] else {
        return None;
    };
    // 大きすぎる図は、画像にするとメモリを使いすぎるので、文字のまま出す
    if width.max(height) * SCALE > MAX_SIDE {
        return None;
    }
    let mut head = head.to_string();
    for (name, value) in [("width", width), ("height", height)] {
        let start = head.find(&format!(" {name}=\""))? + name.len() + 3;
        let end = start + head[start..].find('"')?;
        head.replace_range(start..end, &(value * SCALE).to_string());
    }
    Some((head + body, width))
}

fn svg(source: &str, theme: &Theme) -> Option<String> {
    let color = |value: u32| format!("#{value:06x}").into();
    // 円グラフなどの塗り分けは、部品が持っている配色を、背景の明るさに合わせて使う
    let is_dark = theme
        .bg
        .to_be_bytes()
        .iter()
        .map(|&c| c as u32)
        .sum::<u32>()
        < 0x80 * 3;
    let base = if is_dark {
        mermaid_svg::Theme::dark()
    } else {
        mermaid_svg::Theme::default_theme()
    };
    let colors = mermaid_svg::Theme {
        fg: color(theme.text),
        fg_muted: color(theme.muted),
        bg: color(theme.bg),
        actor_fill: color(theme.code_bg),
        actor_stroke: color(theme.accent),
        actor_text_color: Some(color(theme.text)),
        lifeline: color(theme.muted),
        arrow_stroke: color(theme.muted),
        signal_text_color: Some(color(theme.text)),
        note_fill: color(theme.selected_bg),
        note_stroke: color(theme.muted),
        activation_fill: color(theme.selected_bg),
        activation_stroke: color(theme.muted),
        frame_label_fill: color(theme.selected_bg),
        title_color: Some(color(theme.heading)),
        flow_node_fill: color(theme.code_bg),
        flow_node_stroke: color(theme.accent),
        flow_edge_stroke: color(theme.muted),
        flow_label_bg: color(theme.bg),
        flow_cluster_fill: color(theme.sidebar_bg),
        flow_cluster_stroke: color(theme.border),
        font_family: FONT.into(),
        responsive: false,
        ..base
    };
    // 描く部品の不具合で止まっても、アプリごと落とさない
    panic::catch_unwind(|| mermaid_svg::render_with(source, &colors))
        .ok()?
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::THEMES;

    #[test]
    fn 図にする() {
        let source = "flowchart LR\n  A[\"問い\"] -->|理由| B([\"答え\"])\n  \
            classDef now fill:#ffe9a8,color:#333333\n  class B now";
        let svg = svg(source, &THEMES[0]).unwrap();
        for part in ["問い", "理由", "答え", "#ffe9a8", "#d4d4d4"] {
            assert!(svg.contains(part), "{part}");
        }
        let (large, width) = enlarge(&svg).unwrap();
        assert!(width > 0.);
        assert!(large.contains(&format!(" width=\"{}\"", width * SCALE)));
    }

    #[test]
    fn 図にできないものは文字のまま出す() {
        assert!(svg("なにか", &THEMES[0]).is_none());
        assert!(svg("", &THEMES[0]).is_none());
    }
}
