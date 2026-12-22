//! 文字の選択とコピーの計算。画面の部品は viewer.rs にあり、ここは計算だけをする。
//!
//! 本文は、段落の1行、箇条書きの1つ、表の1マスなど、細かい「かけら」に分かれて画面に並んでいる。
//! 選択は「何番目のかけらの、何バイト目から、何番目のかけらの、何バイト目まで」で表す

use std::ops::Range;

/// 本文の中の1か所
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    /// 何番目のかけらか（上から順）
    pub piece: usize,
    /// かけらの中の、何バイト目か
    pub byte: usize,
}

/// 選んでいる範囲
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    /// 選び始めた場所
    pub anchor: Position,
    /// 今マウスがある場所。上に向かって選ぶと、anchor より前になる
    pub head: Position,
}

/// 本文のかけら1つ。コピーするときの文字を作るのに使う
#[derive(Clone, Debug, Default)]
pub struct Piece {
    /// 1つ前のかけらとのあいだに入れる文字（改行や、表のタブ）
    pub before: &'static str,
    /// 箇条書きの「- 」など、頭につける文字
    pub prefix: String,
    pub text: String,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// 前から順に並べた、始まりと終わり
    fn ordered(&self) -> (Position, Position) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    /// piece 番目のかけらの中で、選ばれている範囲。len はそのかけらの長さ
    pub fn range_in(&self, piece: usize, len: usize) -> Option<Range<usize>> {
        let (start, end) = self.ordered();
        if piece < start.piece || piece > end.piece {
            return None;
        }
        let from = if piece == start.piece { start.byte } else { 0 };
        let to = if piece == end.piece { end.byte } else { len };
        let (from, to) = (from.min(len), to.min(len));
        (from < to).then_some(from..to)
    }

    /// 選んでいる範囲の文字。これをコピーする
    pub fn text(&self, pieces: &[Piece]) -> String {
        let (start, end) = self.ordered();
        let mut out = String::new();
        for (i, piece) in pieces.iter().enumerate() {
            if i < start.piece || i > end.piece {
                continue;
            }
            // 終わりがかけらの先頭なら、そのかけらは選ばれていない
            if i == end.piece && end.byte == 0 {
                break;
            }
            if i > start.piece {
                out.push_str(piece.before);
            }
            // 1つの項目の中だけを選んだときは、「- 」はつけない
            if start.piece != end.piece && (i > start.piece || start.byte == 0) {
                out.push_str(&piece.prefix);
            }
            if let Some(range) = self.range_in(i, piece.text.len()) {
                out.push_str(piece.text.get(range).unwrap_or_default());
            }
        }
        out
    }
}

/// 文字の種類。ダブルクリックで、同じ種類が続くところまでを選ぶ
#[derive(PartialEq)]
enum Kind {
    Word,
    Kanji,
    Hiragana,
    Katakana,
    Space,
    Other,
}

fn kind(c: char) -> Kind {
    match c {
        'ぁ'..='ゟ' => Kind::Hiragana,
        'ァ'..='ヿ' => Kind::Katakana,
        '一'..='鿿' | '㐀'..='䶿' | '々' => Kind::Kanji,
        c if c.is_whitespace() => Kind::Space,
        c if c.is_alphanumeric() || c == '_' => Kind::Word,
        _ => Kind::Other,
    }
}

/// byte 目の文字を含む、ひとまとまりのことばの範囲
pub fn word_at(text: &str, byte: usize) -> Range<usize> {
    // 行の終わりを押したときは、最後の文字にする
    let Some((at, c)) = text.char_indices().take_while(|(i, _)| *i <= byte).last() else {
        return 0..0;
    };
    let same = |other: &char| kind(*other) == kind(c);
    let before: usize = text[..at]
        .chars()
        .rev()
        .take_while(same)
        .map(char::len_utf8)
        .sum();
    let after: usize = text[at..]
        .chars()
        .take_while(same)
        .map(char::len_utf8)
        .sum();
    at - before..at + after
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(before: &'static str, prefix: &str, text: &str) -> Piece {
        Piece {
            before,
            prefix: prefix.to_string(),
            text: text.to_string(),
        }
    }

    fn page() -> Vec<Piece> {
        vec![
            piece("", "", "見出し"),
            piece("\n\n", "- ", "りんご"),
            piece("\n", "- [x] ", "みかん"),
            piece("\n\n", "", "名前"),
            piece("\t", "", "値"),
        ]
    }

    fn select(from: (usize, usize), to: (usize, usize)) -> Selection {
        let at = |(piece, byte)| Position { piece, byte };
        Selection {
            anchor: at(from),
            head: at(to),
        }
    }

    #[test]
    fn 一つのかけらの一部をコピーする() {
        // 日本語は1文字3バイト
        assert_eq!(select((1, 3), (1, 9)).text(&page()), "んご");
        assert_eq!(select((1, 0), (1, 9)).text(&page()), "りんご");
    }

    #[test]
    fn またいで選ぶと改行や記号が入る() {
        assert_eq!(
            select((0, 0), (4, 3)).text(&page()),
            "見出し\n\n- りんご\n- [x] みかん\n\n名前\t値"
        );
    }

    #[test]
    fn 途中から選ぶと最初の記号はつかない() {
        assert_eq!(select((1, 3), (2, 3)).text(&page()), "んご\n- [x] み");
    }

    #[test]
    fn 下から上に選んでも同じ() {
        let down = select((0, 3), (2, 6));
        let up = select((2, 6), (0, 3));
        assert_eq!(down.text(&page()), up.text(&page()));
        assert_eq!(up.range_in(0, 9), Some(3..9));
        assert_eq!(up.range_in(1, 9), Some(0..9));
        assert_eq!(up.range_in(2, 9), Some(0..6));
        assert_eq!(up.range_in(3, 6), None);
    }

    #[test]
    fn 終わりが次の先頭なら次は入らない() {
        assert_eq!(select((0, 0), (1, 0)).text(&page()), "見出し");
    }

    #[test]
    fn 文字の種類が変わるところでことばを区切る() {
        let text = "東京でRustを書く";
        assert_eq!(&text[word_at(text, 3)], "東京");
        assert_eq!(&text[word_at(text, 6)], "で");
        assert_eq!(&text[word_at(text, 10)], "Rust");
        assert_eq!(&text[word_at(text, text.len())], "く");
        assert_eq!(word_at("", 0), 0..0);
    }
}
