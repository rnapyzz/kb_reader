//! ミニマップの位置の計算。画面の部品は viewer.rs にあり、ここは計算だけをする。
//!
//! ミニマップは「本文を縮めた絵」と、その上の「今見えている範囲の枠」でできている。
//! 縮めても枠に入りきらない長いページでは、本文のスクロールに合わせて絵のほうもずらす

/// 計算に使う長さ（どれもピクセル）
#[derive(Clone, Copy, Debug, Default)]
pub struct Geometry {
    /// 本文の枠の高さ（一度に見える分）
    pub page: f32,
    /// 本文をスクロールできる長さ。0 なら、全部が見えている
    pub max_scroll: f32,
    /// ミニマップの枠の高さ
    pub panel: f32,
    /// 縮めた絵の、全体の高さ
    pub mini: f32,
}

impl Geometry {
    /// どこまで読んだか。いちばん上が 0、いちばん下が 1
    fn progress(&self, scroll: f32) -> f32 {
        if self.max_scroll <= 0. {
            return 0.;
        }
        (scroll / self.max_scroll).clamp(0., 1.)
    }

    /// 縮めた絵が、本文の何倍の大きさか
    fn ratio(&self) -> f32 {
        let content = self.page + self.max_scroll;
        if content <= 0. {
            return 0.;
        }
        self.mini / content
    }

    /// 枠が動ける長さ。絵が短ければ絵の終わりまで、長ければミニマップの下まで
    fn track(&self) -> f32 {
        self.mini.min(self.panel)
    }

    /// 縮めた絵を、上にどれだけずらすか
    pub fn mini_scroll(&self, scroll: f32) -> f32 {
        self.progress(scroll) * (self.mini - self.track())
    }

    /// 枠の高さ。とても長いページでもつかめるように、小さくなりすぎないようにする
    pub fn slider_height(&self) -> f32 {
        (self.page * self.ratio()).max(12.).min(self.track())
    }

    /// 枠の上の端
    pub fn slider_top(&self, scroll: f32) -> f32 {
        self.progress(scroll) * (self.track() - self.slider_height())
    }

    /// ミニマップの y の高さを押したとき、本文をどこまでスクロールするか。
    /// 押した場所が、本文の枠のまん中に来るようにする
    pub fn scroll_for_click(&self, y: f32, scroll: f32) -> f32 {
        let ratio = self.ratio();
        if ratio <= 0. {
            return 0.;
        }
        let content_y = (y + self.mini_scroll(scroll)) / ratio;
        (content_y - self.page / 2.).clamp(0., self.max_scroll.max(0.))
    }

    /// 枠をつかんで動かしたとき、本文をどこまでスクロールするか。
    /// grab は、枠の上の端からつかんだ場所までの長さ
    pub fn scroll_for_drag(&self, y: f32, grab: f32) -> f32 {
        let room = self.track() - self.slider_height();
        if room <= 0. {
            return 0.;
        }
        ((y - grab) / room).clamp(0., 1.) * self.max_scroll.max(0.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 縮めた絵が、ミニマップに収まるページ
    const SHORT: Geometry = Geometry {
        page: 800.,
        max_scroll: 1200.,
        panel: 800.,
        mini: 200.,
    };
    /// 縮めても、ミニマップに収まらないページ
    const LONG: Geometry = Geometry {
        page: 800.,
        max_scroll: 19200.,
        panel: 800.,
        mini: 2000.,
    };

    #[test]
    fn 枠は上から下まで動く() {
        assert_eq!(SHORT.slider_height(), 80.);
        assert_eq!(SHORT.slider_top(0.), 0.);
        assert_eq!(SHORT.slider_top(1200.), 120.);
        assert_eq!(LONG.slider_top(19200.) + LONG.slider_height(), 800.);
    }

    #[test]
    fn 長いページは絵もずらす() {
        assert_eq!(SHORT.mini_scroll(1200.), 0.);
        assert_eq!(LONG.mini_scroll(0.), 0.);
        assert_eq!(LONG.mini_scroll(19200.), 1200.);
    }

    #[test]
    fn 押した場所がまん中に来る() {
        // 絵の 100 は、本文の 1000。まん中に置くので 1000 - 400
        assert_eq!(SHORT.scroll_for_click(100., 0.), 600.);
        // 端より先には行かない
        assert_eq!(SHORT.scroll_for_click(0., 0.), 0.);
        assert_eq!(SHORT.scroll_for_click(500., 0.), 1200.);
    }

    #[test]
    fn つかんだまま動かさなければ_スクロールも変わらない() {
        for g in [SHORT, LONG] {
            let scroll = g.max_scroll * 0.25;
            let y = g.slider_top(scroll) + 5.;
            assert!((g.scroll_for_drag(y, 5.) - scroll).abs() < 0.1);
        }
    }

    #[test]
    fn 全部見えているページでも壊れない() {
        let g = Geometry {
            page: 800.,
            max_scroll: 0.,
            panel: 800.,
            mini: 50.,
        };
        assert_eq!(g.slider_top(0.), 0.);
        assert_eq!(g.scroll_for_click(30., 0.), 0.);
        assert_eq!(g.scroll_for_drag(30., 0.), 0.);
        assert_eq!(Geometry::default().scroll_for_click(30., 0.), 0.);
    }
}
