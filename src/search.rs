//! ページの名前と本文から探す。画面は viewer/search_box.rs にあり、ここは探すところだけ。
//! 量が少ない（数百ページ）ので、索引は作らず、開いたときに全部読んで、打つたびに頭から探す

use std::{
    cmp::Reverse,
    fs::{metadata, read_to_string},
    ops::Range,
    path::{Path, PathBuf},
    time::SystemTime,
};

use crate::markdown;

/// 名前が合うページを、いくつまで出すか
const TITLES_MAX: usize = 6;
/// 本文が合うページを、いくつまで出すか
const BODIES_MAX: usize = 30;
/// 何も打っていないときに、最近変えたページをいくつ出すか
const RECENT_MAX: usize = 8;
/// 合ったところの前に、何文字まで出すか
const LEAD: usize = 16;

/// 探す相手のページ
struct Page {
    path: PathBuf,
    title: String,
    /// 上のフォルダ。「10_projects/〇〇」
    folder: String,
    /// 探しやすくそろえた「フォルダ/名前」
    key: String,
    /// 本文の1行ずつ。画面に出る文字と同じで、記号は外してある
    lines: Vec<String>,
    /// 探しやすくそろえた lines
    keys: Vec<String>,
    modified: SystemTime,
}

/// 見つかったもの1つ
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub path: PathBuf,
    pub title: String,
    pub folder: String,
    /// 本文が合ったときの、その場所。名前が合っただけなら None
    pub found: Option<Found>,
}

/// 本文の中の、合ったところ
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// 本文の何行目か（markdown::Document::lines の番号）
    pub line: usize,
    /// その行の、何バイト目から何バイト目か
    pub range: Range<usize>,
    /// 一覧に出す、前後の文
    pub snippet: String,
    /// snippet の中の、合ったところ
    pub marks: Vec<Range<usize>>,
}

#[derive(Default)]
pub struct Results {
    /// 名前が合ったものが先、本文が合ったものがあと
    pub hits: Vec<Hit>,
    /// hits のうち、名前が合ったものの数
    pub titles: usize,
    /// 多すぎて出さなかった数
    pub hidden: usize,
}

pub struct Index {
    pages: Vec<Page>,
}

impl Index {
    pub fn load(files: &[PathBuf]) -> Self {
        // どのページにも共通の上のフォルダは、探すときも出すときも邪魔になるので外す
        let base = common_folder(files);
        let pages = files
            .iter()
            .filter_map(|path| {
                let lines = markdown::parse(&read_to_string(path).ok()?).lines();
                let modified = metadata(path)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                Some(Page::new(path, &base, lines, modified))
            })
            .collect();
        Index { pages }
    }

    /// 空白で区切ったことばを、全部ふくむページを探す
    pub fn search(&self, query: &str) -> Results {
        let query = normalize(query);
        let terms: Vec<&str> = query.split_whitespace().collect();
        if terms.is_empty() {
            return self.recent();
        }

        let mut titles: Vec<(_, &Page)> = self
            .pages
            .iter()
            .filter_map(|page| Some((page.title_rank(&terms)?, page)))
            .collect();
        titles.sort_by_key(|(rank, page)| (*rank, page.key.len(), &page.key));

        let mut bodies: Vec<(usize, &Page, usize)> = self
            .pages
            .iter()
            .filter_map(|page| {
                let (missing, line) = page.best_line(&terms)?;
                Some((missing, page, line))
            })
            .collect();
        // 1行に全部のことばがあるものが先。その中では、最近変えたものが先
        bodies.sort_by_key(|(missing, page, _)| (*missing, Reverse(page.modified), &page.key));

        let hidden =
            titles.len().saturating_sub(TITLES_MAX) + bodies.len().saturating_sub(BODIES_MAX);
        titles.truncate(TITLES_MAX);
        bodies.truncate(BODIES_MAX);

        let mut hits: Vec<Hit> = titles.iter().map(|(_, page)| page.hit(None)).collect();
        hits.extend(
            bodies
                .iter()
                .map(|(_, page, line)| page.hit(found(&page.lines[*line], *line, &terms))),
        );
        Results {
            hits,
            titles: titles.len(),
            hidden,
        }
    }

    fn recent(&self) -> Results {
        let mut pages: Vec<&Page> = self.pages.iter().collect();
        pages.sort_by_key(|page| Reverse(page.modified));
        pages.truncate(RECENT_MAX);
        Results {
            titles: pages.len(),
            hits: pages.iter().map(|page| page.hit(None)).collect(),
            hidden: 0,
        }
    }
}

impl Page {
    fn new(path: &Path, base: &Path, lines: Vec<String>, modified: SystemTime) -> Self {
        let relative = path.strip_prefix(base).unwrap_or(path).with_extension("");
        let text = |p: &Path| p.to_string_lossy().replace('\\', "/");
        let whole = text(&relative);
        // 「概要」などはあちこちにあるので、フォルダの名前もつけて「〇〇/概要」と出す
        let is_common = ["/概要", "/プロフィール", "/1on1"]
            .iter()
            .any(|name| whole.ends_with(name));
        let depth = if is_common { 2 } else { 1 };
        let cut = whole.rmatch_indices('/').nth(depth - 1).map(|(i, _)| i);
        let (folder, title) = cut.map_or(("", whole.as_str()), |i| (&whole[..i], &whole[i + 1..]));
        Page {
            path: path.to_path_buf(),
            title: title.to_string(),
            folder: folder.to_string(),
            key: normalize(&whole),
            keys: lines.iter().map(|line| normalize(line)).collect(),
            lines,
            modified,
        }
    }

    fn hit(&self, found: Option<Found>) -> Hit {
        Hit {
            path: self.path.clone(),
            title: self.title.clone(),
            folder: self.folder.clone(),
            found,
        }
    }

    /// 名前の合い方。小さいほどよく合っている。合わなければ None
    fn title_rank(&self, terms: &[&str]) -> Option<u8> {
        let title = self.key.rsplit('/').next().unwrap_or(&self.key);
        if terms == [title] {
            Some(0)
        } else if title.starts_with(terms[0]) && terms.iter().all(|t| title.contains(t)) {
            Some(1)
        } else if terms.iter().all(|t| title.contains(t)) {
            Some(2)
        } else if terms.iter().all(|t| self.key.contains(t)) {
            // 「キャリア」で「キャリア/概要」を見つける
            Some(3)
        } else {
            None
        }
    }

    /// いちばん多くのことばをふくむ行と、そこに足りないことばの数。
    /// ことばは、同じ行になくても、ページのどこか（名前でもよい）に全部あればよい
    fn best_line(&self, terms: &[&str]) -> Option<(usize, usize)> {
        let everywhere = terms
            .iter()
            .all(|t| self.key.contains(t) || self.keys.iter().any(|line| line.contains(t)));
        if !everywhere {
            return None;
        }
        self.keys
            .iter()
            .enumerate()
            .map(|(i, line)| (terms.iter().filter(|t| !line.contains(**t)).count(), i))
            .filter(|(missing, _)| *missing < terms.len())
            .min()
    }
}

/// 合ったところの前後を切り出して、一覧に出す形にする
fn found(line: &str, number: usize, terms: &[&str]) -> Option<Found> {
    let mut ranges: Vec<Range<usize>> = terms.iter().filter_map(|t| find(line, t)).collect();
    ranges.sort_by_key(|r| (r.start, Reverse(r.end)));
    let range = ranges.first()?.clone();

    // 合ったところが行の後ろのほうにあるときは、前を省く
    let start = line[..range.start]
        .char_indices()
        .rev()
        .nth(LEAD)
        .map_or(0, |(i, _)| i);
    let head = if start > 0 { "…" } else { "" };
    let mut marks: Vec<Range<usize>> = Vec::new();
    for r in &ranges {
        let mark = r.start - start + head.len()..r.end - start + head.len();
        // 重なっているところは、1つにまとめる
        match marks.last_mut() {
            Some(last) if mark.start <= last.end => last.end = last.end.max(mark.end),
            _ => marks.push(mark),
        }
    }
    Some(Found {
        line: number,
        range,
        snippet: format!("{head}{}", &line[start..]),
        marks,
    })
}

/// そろえたことばが、もとの文の何バイト目から何バイト目にあるか
fn find(text: &str, term: &str) -> Option<Range<usize>> {
    let chars: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, fold(c))).collect();
    let term: Vec<char> = term.chars().collect();
    let at = chars
        .windows(term.len().max(1))
        .position(|w| w.iter().map(|(_, c)| c).eq(term.iter()))?;
    let end = chars.get(at + term.len()).map_or(text.len(), |(i, _)| *i);
    Some(chars[at].0..end)
}

pub fn normalize(text: &str) -> String {
    text.chars().map(fold).collect()
}

/// 1文字を、探しやすくそろえる。大文字は小文字に、全角の英数字は半角に、カタカナはひらがなにする。
/// ひらがなにそろえるので、変換する前の「びゅーわー」でも「ビューワー」が見つかる
fn fold(c: char) -> char {
    let c = match c {
        '\u{3000}' => ' ',
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        'ァ'..='ヶ' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
        _ => c,
    };
    // 小文字にすると2文字に増えるもの（ごく一部）は、場所がずれないように、そのままにする
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// 全部のファイルに共通の、いちばん深いフォルダ
fn common_folder(files: &[PathBuf]) -> PathBuf {
    let mut folders = files.iter().filter_map(|f| f.parent());
    let Some(first) = folders.next() else {
        return PathBuf::new();
    };
    folders.fold(first.to_path_buf(), |common, folder| {
        common
            .ancestors()
            .find(|a| folder.starts_with(a))
            .unwrap_or(Path::new(""))
            .to_path_buf()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// (パス, 本文)。後ろのものほど、新しく変えたことにする
    fn index(pages: &[(&str, &str)]) -> Index {
        Index {
            pages: pages
                .iter()
                .enumerate()
                .map(|(i, (path, text))| {
                    let time = SystemTime::UNIX_EPOCH + Duration::from_secs(i as u64);
                    let lines = markdown::parse(text).lines();
                    Page::new(Path::new(path), Path::new("kb"), lines, time)
                })
                .collect(),
        }
    }

    fn names(results: &Results) -> Vec<String> {
        let name = |h: &Hit| format!("{}/{}", h.folder, h.title);
        results.hits.iter().map(name).collect()
    }

    #[test]
    fn 名前がよく合うものから並べる() {
        let index = index(&[
            ("kb/a/筋トレの記録.md", ""),
            ("kb/b/週の筋トレ.md", ""),
            ("kb/筋トレ/概要.md", ""),
            ("kb/c/筋トレ.md", ""),
        ]);
        assert_eq!(
            names(&index.search("筋トレ")),
            ["c/筋トレ", "a/筋トレの記録", "b/週の筋トレ", "/筋トレ/概要"]
        );
    }

    #[test]
    fn 文字の種類がちがっても見つける() {
        let index = index(&[("kb/a/x.md", "**Markdown**のビューワーを作る")]);
        for query in ["びゅーわー", "ＭＡＲＫ", "ビューワー　markdown"] {
            assert_eq!(index.search(query).hits.len(), 1, "{query}");
        }
        let hit = &index.search("びゅーわー").hits[0];
        let found = hit.found.as_ref().unwrap();
        // 記号を外した文の中の場所
        assert_eq!(
            &"Markdownのビューワーを作る"[found.range.clone()],
            "ビューワー"
        );
    }

    #[test]
    fn 全部のことばがあるページだけ_同じ行にあるものを先に() {
        let index = index(&[
            ("kb/同じ行.md", "一行目\n\n朝に付せんを貼る"),
            ("kb/別の行.md", "朝\n\n付せん"),
            ("kb/片方.md", "朝だけ"),
        ]);
        let results = index.search("付せん 朝");
        assert_eq!(names(&results), ["/同じ行", "/別の行"]);
        assert_eq!(results.hits[0].found.as_ref().unwrap().line, 1);
    }

    #[test]
    fn 名前と本文に分かれていてもよい() {
        let index = index(&[("kb/ビューワー/概要.md", "付せんを作る")]);
        assert_eq!(index.search("ビューワー 付せん").hits.len(), 1);
    }

    #[test]
    fn 長い行は前を省いて_合ったところに印をつける() {
        let line = format!("{}ここが答え", "あ".repeat(50));
        let f = found(&line, 0, &["答え", "ここ"]).unwrap();
        assert!(f.snippet.starts_with("…あ"));
        let marked: Vec<&str> = f.marks.iter().map(|m| &f.snippet[m.clone()]).collect();
        assert_eq!(marked, ["ここ", "答え"]);
        // 重なることばは、1つの印にまとめる
        let f = found("筋トレメニュー", 0, &["筋とれ", "とれめ"]).unwrap();
        assert_eq!(f.marks.len(), 1);
        assert_eq!(&f.snippet[f.marks[0].clone()], "筋トレメ");
    }

    #[test]
    fn 何も打っていなければ_最近変えたもの() {
        let index = index(&[("kb/古い.md", ""), ("kb/新しい.md", "")]);
        assert_eq!(names(&index.search(" 　")), ["/新しい", "/古い"]);
        assert!(index.search("ない言葉").hits.is_empty());
    }

    #[test]
    fn 共通のフォルダ() {
        let files = ["/v/kb/a/1.md", "/v/kb/b/2.md"].map(PathBuf::from);
        assert_eq!(common_folder(&files), Path::new("/v/kb"));
        assert_eq!(common_folder(&[]), PathBuf::new());
    }
}
