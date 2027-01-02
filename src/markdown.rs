//! Markdownを1行ずつ読んで、表示する部品（ブロック）に分ける。
//! クレートには頼らず、ナレッジベースで使っている書き方だけを読む。

use std::ops::Range;

/// 読んだ結果。frontmatter と本文のブロックに分かれる
#[derive(PartialEq)]
pub struct Document {
    pub frontmatter: Vec<(String, String)>,
    pub blocks: Vec<Block>,
}

impl Document {
    /// 本文を、画面に出す文字だけの1行ずつにする（記号は外す）。
    /// 並びは、画面に描く順（viewer.rs のかけら）と同じ。検索で見つけた場所まで飛ぶのに使う
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for block in &self.blocks {
            let mut push = |text: &String| out.push(inline(text).0);
            match block {
                Block::Heading { text, .. } | Block::ListItem { text, .. } => push(text),
                Block::Paragraph(lines) | Block::Quote(lines) => lines.iter().for_each(push),
                Block::Table(rows) => rows.iter().flatten().for_each(push),
                Block::Code { lines, .. } => out.extend(lines.iter().cloned()),
                Block::Rule => {}
            }
        }
        out
    }
}

/// 本文の1かたまり
#[derive(PartialEq)]
pub enum Block {
    /// 見出し。level は `#` の数
    Heading { level: usize, text: String },
    /// 段落。空行までの行をまとめたもの
    Paragraph(Vec<String>),
    /// リストの1項目。indent は字下げの段数
    ListItem {
        /// この行が、ファイルの何バイト目から始まるか。チェックを書き換えるときに使う
        at: usize,
        indent: usize,
        marker: Marker,
        text: String,
    },
    /// 引用（`>`）
    Quote(Vec<String>),
    /// 区切り線（`---`）
    Rule,
    /// コードブロック（```）
    Code { lang: String, lines: Vec<String> },
    /// 表。1行目が見出しの行
    Table(Vec<Vec<String>>),
}

/// リストの頭の印
#[derive(Debug, PartialEq)]
pub enum Marker {
    Bullet,
    Number(String),
    Task(bool),
}

pub fn parse(text: &str) -> Document {
    let mut lines = text.lines().peekable();

    // frontmatter：先頭が `---` なら、次の `---` までを「キー: 値」として読む
    let mut frontmatter: Vec<(String, String)> = Vec::new();
    if lines.peek() == Some(&"---") {
        lines.next();
        for line in lines.by_ref() {
            if line == "---" {
                break;
            }
            let trimmed = line.trim_start();
            if let Some(item) = trimmed.strip_prefix("- ") {
                // `tags:` の下に `  - a` と並ぶ形は、直前の値につなげる
                if let Some((_, value)) = frontmatter.last_mut() {
                    if !value.is_empty() {
                        value.push_str(", ");
                    }
                    value.push_str(item.trim());
                }
            } else if let Some((key, value)) = line.split_once(':') {
                frontmatter.push((key.trim().to_string(), value.trim().to_string()));
            }
        }
    }

    let mut blocks = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();

    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();

        // 段落以外のものが来たら、それまでの段落を閉じる
        let is_paragraph_line = !trimmed.is_empty()
            && !trimmed.starts_with("```")
            && !trimmed.starts_with("<!--")
            && heading(line).is_none()
            && !is_rule(trimmed)
            && !trimmed.starts_with('>')
            && !trimmed.starts_with('|')
            && list_item(line, 0).is_none();
        if !is_paragraph_line && !paragraph.is_empty() {
            blocks.push(Block::Paragraph(std::mem::take(&mut paragraph)));
        }

        if trimmed.is_empty() {
            continue;
        }

        // コードブロック：閉じの ``` までを、そのまま持つ
        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.trim().to_string();
            let mut code = Vec::new();
            for l in lines.by_ref() {
                if l.trim_start().starts_with("```") {
                    break;
                }
                code.push(l.to_string());
            }
            blocks.push(Block::Code { lang, lines: code });
            continue;
        }

        // HTMLのコメント（テンプレートの書き方の説明など）は出さない
        if trimmed.starts_with("<!--") {
            let mut current = trimmed;
            while !current.contains("-->") {
                match lines.next() {
                    Some(l) => current = l,
                    None => break,
                }
            }
            continue;
        }

        if let Some((level, text)) = heading(line) {
            blocks.push(Block::Heading {
                level,
                text: text.to_string(),
            });
            continue;
        }

        if is_rule(trimmed) {
            blocks.push(Block::Rule);
            continue;
        }

        // 引用：`>` で始まる行が続くあいだをまとめる
        if trimmed.starts_with('>') {
            let mut quote = vec![strip_quote(trimmed)];
            while let Some(next) = lines.peek() {
                let next = next.trim_start();
                if !next.starts_with('>') {
                    break;
                }
                quote.push(strip_quote(next));
                lines.next();
            }
            blocks.push(Block::Quote(quote));
            continue;
        }

        // 表：`|` で始まる行が続くあいだをまとめる。`|---|` の行は飛ばす
        if trimmed.starts_with('|') {
            let mut rows = vec![table_cells(trimmed)];
            while let Some(next) = lines.peek() {
                let next = next.trim_start();
                if !next.starts_with('|') {
                    break;
                }
                rows.push(table_cells(next));
                lines.next();
            }
            rows.retain(|row| !is_separator_row(row));
            blocks.push(Block::Table(rows));
            continue;
        }

        // line は text の一部なので、先頭どうしの差が、行の始まる場所になる
        let at = line.as_ptr() as usize - text.as_ptr() as usize;
        if let Some(item) = list_item(line, at) {
            blocks.push(item);
            continue;
        }

        paragraph.push(trimmed.trim_end().to_string());
    }

    if !paragraph.is_empty() {
        blocks.push(Block::Paragraph(paragraph));
    }

    Document {
        frontmatter,
        blocks,
    }
}

/// `## 見出し` なら (2, "見出し") を返す
fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.chars().take_while(|c| *c == '#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let rest = &line[level..];
    if rest.is_empty() {
        return Some((level, ""));
    }
    rest.strip_prefix(' ').map(|text| (level, text.trim()))
}

/// `---` `***` `___` のように、同じ記号が3つ以上だけの行
fn is_rule(trimmed: &str) -> bool {
    let chars: Vec<char> = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    chars.len() >= 3 && ['-', '*', '_'].iter().any(|m| chars.iter().all(|c| c == m))
}

fn strip_quote(trimmed: &str) -> String {
    let rest = trimmed.trim_start_matches('>');
    rest.strip_prefix(' ').unwrap_or(rest).to_string()
}

fn table_cells(trimmed: &str) -> Vec<String> {
    let inner = trimmed.trim().trim_start_matches('|').trim_end_matches('|');
    inner
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn is_separator_row(row: &[String]) -> bool {
    row.iter()
        .all(|cell| !cell.is_empty() && cell.chars().all(|c| matches!(c, '-' | ':' | ' ')))
}

/// `- [ ] やること` や `1. 手順` を読む。字下げは2文字で1段
pub fn list_item(line: &str, at: usize) -> Option<Block> {
    let spaces: usize = line
        .chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum();
    let indent = spaces / 2;
    let rest = line.trim_start();

    let body = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .or_else(|| rest.strip_prefix("+ "));
    if let Some(body) = body {
        let (marker, text) = if let Some(t) = body.strip_prefix("[ ]") {
            (Marker::Task(false), t)
        } else if let Some(t) = body
            .strip_prefix("[x]")
            .or_else(|| body.strip_prefix("[X]"))
        {
            (Marker::Task(true), t)
        } else {
            (Marker::Bullet, body)
        };
        return Some(Block::ListItem {
            at,
            indent,
            marker,
            text: text.trim().to_string(),
        });
    }

    // 番号つきのリスト：数字のあとに `. `
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() {
        if let Some(text) = rest[digits.len()..].strip_prefix(". ") {
            return Some(Block::ListItem {
                at,
                indent,
                marker: Marker::Number(digits),
                text: text.trim().to_string(),
            });
        }
    }
    None
}

/// 行の中の装飾の種類
#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Bold,
    Code,
    /// リンク。中身は飛び先（`[[ページ]]` のページ名や、`[文字](URL)` のURL）
    Link(String),
    /// 画像。文字のほうには、表示できないときに出すことばが入る
    Image(Embed),
}

/// ページに貼った画像。`![[画像.png]]` か `![説明](画像.png)`
#[derive(Clone, Debug, PartialEq)]
pub struct Embed {
    /// 書いてあるままの文字
    pub src: String,
    pub target: String,
    /// `![[ ]]` の書き方か。こちらは、どのフォルダにあっても名前で探す
    pub wiki: bool,
    /// `|300` と書いてある幅
    pub width: Option<f32>,
}

/// `![[ ]]` のうち、画像とみなす名前の終わり。ほかはページの埋め込みなので、リンクとして出す
const IMAGES: [&str; 8] = [
    ".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".bmp", ".avif",
];

/// rest が画像の書き方で始まっていれば、画像と、表示できないときに出すことばを返す
fn image(rest: &str) -> Option<(Embed, String)> {
    // `300` か `300x200` なら幅
    let size = |text: &str| -> Option<f32> {
        let width = text.split('x').next()?.trim().parse::<u32>().ok()?;
        (width > 0).then_some(width as f32)
    };
    if let Some(r) = rest.strip_prefix("![[") {
        let inner = &r[..r.find("]]")?];
        let (target, option) = inner.split_once('|').unwrap_or((inner, ""));
        let target = target.trim();
        let name = target.to_lowercase();
        if !IMAGES.iter().any(|end| name.ends_with(end)) {
            return None;
        }
        let embed = Embed {
            src: rest[..inner.len() + 5].to_string(),
            target: target.to_string(),
            wiki: true,
            width: size(option.rsplit('|').next()?),
        };
        return Some((embed, format!("画像：{}", short(target))));
    }

    let r = rest.strip_prefix("![")?;
    let (alt, r) = r.split_once("](")?;
    let (target, end) = destination(r)?;
    let (alt, width) = match alt.rsplit_once('|') {
        Some((text, option)) if size(option).is_some() => (text, size(option)),
        _ => (alt, None),
    };
    let embed = Embed {
        src: rest[..rest.len() - r.len() + end + 1].to_string(),
        target: target.to_string(),
        wiki: false,
        width,
    };
    let shown = match alt.trim() {
        "" => format!("画像：{}", short(target)),
        alt => format!("画像：{alt}（{}）", short(target)),
    };
    Some((embed, shown))
}

/// `[文字](` の続きから、飛び先と、閉じるかっこの場所を読む
fn destination(r: &str) -> Option<(&str, usize)> {
    // `資料 (1).pdf` のように、名前にかっこが入っていることがある
    let mut depth = 0;
    let end = r.find(|c| {
        depth += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        depth < 0
    })?;
    let inner = r[..end].trim();
    let target = match inner.strip_prefix('<').and_then(|t| t.split_once('>')) {
        Some((target, _)) => target,
        // 後ろの `"題"` は外す
        None => inner.split(" \"").next()?.trim(),
    };
    Some((target, end))
}

/// 長すぎる名前（画像の中身をそのまま書いたものなど）は、途中で切る
fn short(target: &str) -> String {
    match target.char_indices().nth(100) {
        Some((end, _)) => format!("{}…", &target[..end]),
        None => target.to_string(),
    }
}

/// index 番目の装飾を、文字ごと取りのぞく。後ろの装飾の場所もずらす
pub fn cut(text: &mut String, spans: &mut Vec<(Range<usize>, Inline)>, index: usize) {
    let (range, _) = spans.remove(index);
    for (later, _) in &mut spans[index..] {
        *later = later.start - range.len()..later.end - range.len();
    }
    text.replace_range(range, "");
}

/// 行の中の `**太字**`、`` `コード` ``、`[[リンク]]`、`[文字](URL)`、画像を読む。
/// 記号を取りのぞいた文字列と、「どこからどこまでが何の装飾か」の一覧を返す
pub fn inline(src: &str) -> (String, Vec<(Range<usize>, Inline)>) {
    let mut out = String::new();
    let mut spans = Vec::new();
    let mut rest = src;

    // 記号のあいだの文字を out に足して、その範囲を spans に記録する
    let mut push = |out: &mut String, text: &str, kind: Inline| {
        let start = out.len();
        out.push_str(text);
        if start < out.len() {
            spans.push((start..out.len(), kind));
        }
    };

    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("**") {
            if let Some(end) = r.find("**") {
                push(&mut out, &r[..end], Inline::Bold);
                rest = &r[end + 2..];
                continue;
            }
        }
        if let Some(r) = rest.strip_prefix('`') {
            if let Some(end) = r.find('`') {
                push(&mut out, &r[..end], Inline::Code);
                rest = &r[end + 1..];
                continue;
            }
        }
        if let Some((embed, shown)) = image(rest) {
            rest = &rest[embed.src.len()..];
            push(&mut out, &shown, Inline::Image(embed));
            continue;
        }
        if let Some(r) = rest.strip_prefix("[[") {
            if let Some(end) = r.find("]]") {
                // `[[ページ|表示名]]` は表示名を、`[[フォルダ/ページ]]` はそのまま出す
                let inner = &r[..end];
                let (target, shown) = inner.split_once('|').unwrap_or((inner, inner));
                push(&mut out, shown, Inline::Link(target.to_string()));
                rest = &r[end + 2..];
                continue;
            }
        }
        if let Some(r) = rest.strip_prefix('[') {
            if let Some(close) = r.find("](") {
                if let Some((target, paren)) = destination(&r[close + 2..]) {
                    push(&mut out, &r[..close], Inline::Link(target.to_string()));
                    rest = &r[close + 2 + paren + 1..];
                    continue;
                }
            }
        }
        // 装飾でなければ、1文字だけそのまま足して進む
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }

    (out, spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn リンクの飛び先にかっこや題があっても読む() {
        for (src, target) in [
            ("[発表](資料 (1).pdf)です", "資料 (1).pdf"),
            ("[発表](<資料 (1).pdf>)です", "資料 (1).pdf"),
            ("[発表](資料.pdf \"題\")です", "資料.pdf"),
            ("[発表](資料.pdf)です", "資料.pdf"),
        ] {
            let (text, spans) = inline(src);
            assert_eq!(text, "発表です", "{src}");
            assert_eq!(spans[0].1, Inline::Link(target.to_string()), "{src}");
        }
    }

    #[test]
    fn frontmatterを本文から外す() {
        let doc = parse("---\n状態: 進行中\ntags:\n  - a\n  - b\n---\n# 見出し");
        assert_eq!(
            doc.frontmatter,
            vec![
                ("状態".to_string(), "進行中".to_string()),
                ("tags".to_string(), "a, b".to_string()),
            ]
        );
        assert!(matches!(&doc.blocks[0], Block::Heading { level: 1, text } if text == "見出し"));
    }

    #[test]
    fn 空行で段落を分ける() {
        let doc = parse("1行目\n2行目\n\n次の段落");
        assert!(matches!(&doc.blocks[0], Block::Paragraph(l) if l.len() == 2));
        assert!(matches!(&doc.blocks[1], Block::Paragraph(l) if l.len() == 1));
    }

    #[test]
    fn チェックボックスと字下げ() {
        let doc = parse("- [ ] まだ\n  - [x] できた");
        assert!(matches!(
            &doc.blocks[0],
            Block::ListItem {
                indent: 0,
                marker: Marker::Task(false),
                ..
            }
        ));
        assert!(matches!(
            &doc.blocks[1],
            Block::ListItem { indent: 1, marker: Marker::Task(true), text, .. } if text == "できた"
        ));
    }

    #[test]
    fn 表の区切りの行を飛ばす() {
        let doc = parse("| a | b |\n|---|---|\n| 1 | 2 |");
        assert!(matches!(&doc.blocks[0], Block::Table(rows) if rows.len() == 2));
    }

    #[test]
    fn 行の中の装飾() {
        let (text, spans) = inline("**太字**と`code`と[[ページ|表示]]");
        assert_eq!(text, "太字とcodeと表示");
        let kinds: Vec<Inline> = spans.iter().map(|(_, k)| k.clone()).collect();
        assert_eq!(
            kinds,
            vec![
                Inline::Bold,
                Inline::Code,
                Inline::Link("ページ".to_string())
            ]
        );
        assert_eq!(&text[spans[0].0.clone()], "太字");
    }

    #[test]
    fn 行の中の画像() {
        let src = "前![[a/図.png|300]]と![説明|20x10](図 (1).png)と`![[b.png]]`";
        let (mut text, mut spans) = inline(src);
        assert_eq!(
            text,
            "前画像：a/図.pngと画像：説明（図 (1).png）と![[b.png]]"
        );
        let embeds: Vec<(String, String, Option<f32>)> = spans
            .iter()
            .filter_map(|(_, kind)| match kind {
                Inline::Image(e) => Some((e.src.clone(), e.target.clone(), e.width)),
                _ => None,
            })
            .collect();
        let expected = [
            ("![[a/図.png|300]]", "a/図.png", Some(300.)),
            ("![説明|20x10](図 (1).png)", "図 (1).png", Some(20.)),
        ]
        .map(|(src, target, width)| (src.to_string(), target.to_string(), width));
        assert_eq!(embeds, expected);

        // 表示できた画像を取りのぞいても、後ろの装飾の場所が合う
        cut(&mut text, &mut spans, 0);
        cut(&mut text, &mut spans, 0);
        assert_eq!(text, "前とと![[b.png]]");
        assert_eq!(&text[spans[0].0.clone()], "![[b.png]]");
    }

    #[test]
    fn 画像でないものは今までどおり() {
        let (text, spans) = inline("![[ページ]]");
        assert_eq!(text, "!ページ");
        assert_eq!(spans[0].1, Inline::Link("ページ".to_string()));
        assert_eq!(inline("やった![").0, "やった![");
        // 中身をそのまま書いた画像で、画面が埋まらないようにする
        let long = format!("![](data:image/png;base64,{})", "A".repeat(5000));
        assert!(inline(&long).0.chars().count() < 120);
    }
}
