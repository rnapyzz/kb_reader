//! 画面の色の組み合わせ（テーマ）。
//! 新しいテーマを足すときは、下の THEMES に1つ書き足すだけでよい

/// テーマ1つ分の色。数字は 0xRRGGBB
#[derive(Debug, PartialEq)]
pub struct Theme {
    /// 設定ファイルに書く名前。変えると、前に選んだテーマを思い出せなくなる
    pub id: &'static str,
    /// 画面に出す名前
    pub name: &'static str,
    /// 本文の背景
    pub bg: u32,
    /// 左の一覧の背景
    pub sidebar_bg: u32,
    /// 区切りの線
    pub border: u32,
    /// ふつうの文字
    pub text: u32,
    /// 太字や、選んでいるファイルの名前
    pub strong: u32,
    /// 見出し
    pub heading: u32,
    /// 目立たせない文字（引用、フォルダの名前、ラベル）
    pub muted: u32,
    /// リンクやボタン
    pub accent: u32,
    /// マウスを乗せたとき
    pub hover_bg: u32,
    /// 選んでいるファイル
    pub selected_bg: u32,
    /// コードの背景
    pub code_bg: u32,
    /// 行の中のコードの文字
    pub code_text: u32,
    /// カレンダーの種類の色。期限、約束、1on1、議事録、決定の順（calendar.rs の Kind::ALL）。
    /// テーマを変えても見分け方が変わらないように、赤、黄、緑、青、紫の順はそろえる
    pub kinds: [u32; 5],
}

impl Theme {
    /// 背景が暗いテーマか
    pub fn is_dark(&self) -> bool {
        let channels = self.bg.to_be_bytes();
        channels.iter().map(|&c| c as u32).sum::<u32>() < 0x80 * 3
    }
}

/// 選べるテーマ。先頭が、まだ何も選んでいないときのテーマ。
/// もとの配色をもとに、薄い文字だけは、読みやすいように少し濃淡を変えたものがある
pub static THEMES: &[Theme] = &[
    // ---- 暗いテーマ。この3つだけにする ----
    Theme {
        id: "vscode-dark",
        name: "VS Code Dark",
        bg: 0x1e1e1e,
        sidebar_bg: 0x181818,
        border: 0x333333,
        text: 0xd4d4d4,
        strong: 0xf5f5f5,
        heading: 0x569cd6,
        muted: 0x8f8f8f,
        accent: 0x4daafc,
        hover_bg: 0x2a2d2e,
        selected_bg: 0x37373d,
        code_bg: 0x2a2a2a,
        code_text: 0xce9178,
        kinds: [0xf0625d, 0xd9a441, 0x4ec28f, 0x4daafc, 0xc586e0],
    },
    Theme {
        id: "dracula",
        name: "Dracula",
        bg: 0x282a36,
        sidebar_bg: 0x21222c,
        border: 0x44475a,
        text: 0xf8f8f2,
        strong: 0xffffff,
        heading: 0xbd93f9,
        muted: 0x98a4cf,
        accent: 0x8be9fd,
        hover_bg: 0x343746,
        selected_bg: 0x44475a,
        code_bg: 0x343746,
        code_text: 0x50fa7b,
        kinds: [0xff6e6e, 0xffb86c, 0x50fa7b, 0x8be9fd, 0xbd93f9],
    },
    Theme {
        id: "solarized-dark",
        name: "Solarized Dark",
        bg: 0x002b36,
        sidebar_bg: 0x00252f,
        border: 0x0f4552,
        text: 0x9aa9a9,
        strong: 0xeee8d5,
        heading: 0xcb7b3a,
        muted: 0x839496,
        accent: 0x3a9fe0,
        hover_bg: 0x073642,
        selected_bg: 0x0d4654,
        code_bg: 0x073642,
        code_text: 0x2aa198,
        kinds: [0xea6a5e, 0xc99a1c, 0x3fb08a, 0x3a9fe0, 0xa68af0],
    },
    // ---- 明るいテーマ ----
    Theme {
        id: "vscode-light",
        name: "VS Code Light",
        bg: 0xffffff,
        sidebar_bg: 0xf3f3f3,
        border: 0xd9d9d9,
        text: 0x333333,
        strong: 0x000000,
        heading: 0x0451a5,
        muted: 0x6a6a6a,
        accent: 0x006ab1,
        hover_bg: 0xe8e8e8,
        selected_bg: 0xd6e4f2,
        code_bg: 0xf0f0f0,
        code_text: 0xa31515,
        kinds: [0xcd3131, 0xa86f00, 0x14804a, 0x0066bf, 0x8a2fb0],
    },
    Theme {
        id: "dayfox",
        name: "Dayfox",
        bg: 0xf6f2ee,
        sidebar_bg: 0xe4dcd4,
        border: 0xd3c7bb,
        text: 0x3d2b5a,
        strong: 0x302b5d,
        heading: 0x6e33ce,
        muted: 0x695c57,
        accent: 0x2848a9,
        hover_bg: 0xdbd1dd,
        selected_bg: 0xd0c3d8,
        code_bg: 0xe7e0dc,
        code_text: 0xa5222f,
        kinds: [0xb3202f, 0xa86200, 0x2f7048, 0x2848a9, 0x8a3fd0],
    },
    Theme {
        id: "solarized-light",
        name: "Solarized Light",
        bg: 0xfdf6e3,
        sidebar_bg: 0xeee8d5,
        border: 0xdcd5c0,
        text: 0x586e75,
        strong: 0x073642,
        heading: 0xb8460f,
        muted: 0x5f747b,
        accent: 0x1a6fa8,
        hover_bg: 0xe4ddc8,
        selected_bg: 0xdad2bb,
        code_bg: 0xeee8d5,
        code_text: 0x1a756e,
        kinds: [0xcf3a2f, 0x966f00, 0x1f7f62, 0x1a6fa8, 0x7a4fb8],
    },
    Theme {
        id: "github-light",
        name: "GitHub Light",
        bg: 0xffffff,
        sidebar_bg: 0xf6f8fa,
        border: 0xd0d7de,
        text: 0x1f2328,
        strong: 0x000000,
        heading: 0x1f2328,
        muted: 0x59636e,
        accent: 0x0969da,
        hover_bg: 0xeaeef2,
        selected_bg: 0xddf4ff,
        code_bg: 0xeff1f3,
        code_text: 0x0a3069,
        kinds: [0xcf222e, 0x9a6700, 0x1a7f37, 0x0969da, 0x8250df],
    },
    // ---- 落ち着いた明るいテーマ。真っ白と真っ黒を避け、長く読んでも疲れにくくする ----
    Theme {
        id: "paper",
        name: "Paper",
        bg: 0xfafaf7,
        sidebar_bg: 0xf0f0eb,
        border: 0xdcdcd4,
        text: 0x33353a,
        strong: 0x17181b,
        heading: 0x2f4a6b,
        muted: 0x62656b,
        accent: 0x2d6293,
        hover_bg: 0xe6e6df,
        selected_bg: 0xd6dee6,
        code_bg: 0xefefe9,
        code_text: 0x8a4b2a,
        kinds: [0xb3413a, 0xa06c14, 0x47794a, 0x2d6293, 0x7f4f9c],
    },
    Theme {
        id: "linen",
        name: "Linen",
        bg: 0xfaf6ec,
        sidebar_bg: 0xf1ebdc,
        border: 0xded5c0,
        text: 0x3b3a36,
        strong: 0x1f1e1b,
        heading: 0x34506b,
        muted: 0x68635a,
        accent: 0x2f6680,
        hover_bg: 0xe8e0cd,
        selected_bg: 0xdcd8c4,
        code_bg: 0xf1ebdd,
        code_text: 0x8a4a32,
        kinds: [0xad4638, 0x9c6c14, 0x507a40, 0x2f6680, 0x80508c],
    },
    Theme {
        id: "sage",
        name: "Sage",
        bg: 0xf6f8f4,
        sidebar_bg: 0xe8ede4,
        border: 0xd0d9ca,
        text: 0x323b34,
        strong: 0x18201a,
        heading: 0x3a6149,
        muted: 0x5b675d,
        accent: 0x2c6a62,
        hover_bg: 0xdee6d9,
        selected_bg: 0xcbdac8,
        code_bg: 0xeaefe6,
        code_text: 0x7a5128,
        kinds: [0xb0483c, 0x966a10, 0x3f7d4a, 0x2b6791, 0x7f5196],
    },
    Theme {
        id: "fog",
        name: "Fog",
        bg: 0xf5f7f9,
        sidebar_bg: 0xe8ecf0,
        border: 0xd0d7de,
        text: 0x2f3842,
        strong: 0x151b22,
        heading: 0x3a5676,
        muted: 0x5a6672,
        accent: 0x33658a,
        hover_bg: 0xdde3e9,
        selected_bg: 0xcbd8e4,
        code_bg: 0xe9edf1,
        code_text: 0x6b4f7d,
        kinds: [0xb0444a, 0x996a18, 0x35795a, 0x2f66a3, 0x7f519f],
    },
    // ---- やわらかい色のテーマ ----
    Theme {
        id: "strawberry-milk",
        name: "Strawberry Milk",
        bg: 0xfff7f9,
        sidebar_bg: 0xffe9ef,
        border: 0xf7ccd8,
        text: 0x5a3a45,
        strong: 0x3d1f2b,
        heading: 0xc92c66,
        muted: 0x87606e,
        accent: 0xb8357f,
        hover_bg: 0xffdce6,
        selected_bg: 0xffc9d9,
        code_bg: 0xffebf1,
        code_text: 0xa8324a,
        kinds: [0xcf2f4a, 0xa9660a, 0x2f8058, 0x3a6cb8, 0x9340b0],
    },
    Theme {
        id: "lavender",
        name: "Lavender",
        bg: 0xfbf8ff,
        sidebar_bg: 0xf1eafc,
        border: 0xdccff2,
        text: 0x46395c,
        strong: 0x2c1f44,
        heading: 0x8a45c4,
        muted: 0x6f6188,
        accent: 0xb03a86,
        hover_bg: 0xe8ddf8,
        selected_bg: 0xdccbf5,
        code_bg: 0xf2ebfc,
        code_text: 0x7a3fa8,
        kinds: [0xc8324f, 0xa0680a, 0x2a7d5a, 0x2f66c4, 0x9440c4],
    },
    Theme {
        id: "greige",
        name: "Greige",
        bg: 0xf7f4f0,
        sidebar_bg: 0xeae4dc,
        border: 0xd6cdc2,
        text: 0x4a443e,
        strong: 0x2b2622,
        heading: 0x7d5f4a,
        muted: 0x6e655c,
        accent: 0x8a5a5a,
        hover_bg: 0xdfd7cc,
        selected_bg: 0xd3c8ba,
        code_bg: 0xede8e1,
        code_text: 0x7a5238,
        kinds: [0xa8463a, 0x966a18, 0x567642, 0x3f668c, 0x80507c],
    },
    Theme {
        id: "sky-blue",
        name: "Sky Blue",
        bg: 0xf5fbff,
        sidebar_bg: 0xe0f2fd,
        border: 0xbfe0f5,
        text: 0x23415a,
        strong: 0x0d2940,
        heading: 0x0672b0,
        muted: 0x4f6d84,
        accent: 0x00778a,
        hover_bg: 0xcfe9fa,
        selected_bg: 0xb5ddf6,
        code_bg: 0xe6f4fd,
        code_text: 0x1d5fa8,
        kinds: [0xc63642, 0x9c6a08, 0x1a7d58, 0x0a68b0, 0x804cc0],
    },
];

/// 設定ファイルに書いてある名前から、テーマを探す。
/// 書いていないとき・知らない名前のときは、先頭のテーマにする
pub fn find(id: Option<&str>) -> &'static Theme {
    THEMES
        .iter()
        .find(|theme| Some(theme.id) == id)
        .unwrap_or(&THEMES[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2つの色の明るさの差。1（同じ）〜21（白と黒）。文字は 4.5 以上が読みやすさの目安（WCAG）
    fn contrast(a: u32, b: u32) -> f64 {
        let luminance = |hex: u32| {
            let channel = |shift: u32| {
                let c = ((hex >> shift) & 0xff) as f64 / 255.;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn 名前からテーマを探せる() {
        for theme in THEMES {
            assert_eq!(
                find(Some(theme.id)),
                theme,
                "id が重なっている：{}",
                theme.id
            );
        }
        assert_eq!(find(None), &THEMES[0]);
        assert_eq!(find(Some("知らない名前")), &THEMES[0]);
    }

    #[test]
    fn どのテーマでも文字が読める() {
        let mut bad = Vec::new();
        for t in THEMES {
            for (what, fg, bg) in [
                ("本文", t.text, t.bg),
                ("太字", t.strong, t.bg),
                ("見出し", t.heading, t.bg),
                ("薄い文字", t.muted, t.bg),
                ("リンク", t.accent, t.bg),
                ("コード", t.code_text, t.code_bg),
                ("コードブロック", t.text, t.code_bg),
                ("ラベル", t.muted, t.code_bg),
                ("期限の色", t.kinds[0], t.bg),
                ("約束の色", t.kinds[1], t.bg),
                ("1on1の色", t.kinds[2], t.bg),
                ("議事録の色", t.kinds[3], t.bg),
                ("決定の色", t.kinds[4], t.bg),
                ("一覧のファイル", t.text, t.sidebar_bg),
                ("一覧のフォルダ", t.muted, t.sidebar_bg),
                ("一覧の選択中", t.strong, t.selected_bg),
            ] {
                let ratio = contrast(fg, bg);
                // ラベルなどの小さな差は許して、4.0 を下限にする
                if ratio < 4.0 {
                    bad.push(format!("{} の{what}：{ratio:.2}", t.name));
                }
            }
        }
        assert!(bad.is_empty(), "読みにくい組み合わせ：{bad:#?}");
    }
}
