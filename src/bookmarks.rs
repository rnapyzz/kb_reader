//! ブックマーク。すぐ開きたいページや画面を覚えておく。
//! ページのほうには何も書かず、開いているフォルダごとに分けて、設定ファイルに書く

use std::path::Path;

/// どのフォルダにも同じ名前であるファイル。名前だけでは、どれのことか分からない
const COMMON: [&str; 4] = ["概要", "プロフィール", "1on1", "振り返り"];

/// どの画面で開くか
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Screen {
    /// ふつうのページ
    Page,
    /// メンバー1人分の画面
    Person,
    /// 議事録の、要点が先に出る画面
    Meeting,
}

/// 設定ファイルに書くときの、画面の名前
const SCREENS: [(Screen, &str); 3] = [
    (Screen::Page, "page"),
    (Screen::Person, "member"),
    (Screen::Meeting, "meeting"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub screen: Screen,
    /// 開いているフォルダから見た、ファイルの場所。区切りは `/`
    pub path: String,
}

impl Bookmark {
    /// 設定ファイルに書く形。`page:10_projects/仕事/概要.md`
    pub fn to_line(&self) -> String {
        let name = SCREENS.iter().find(|(screen, _)| *screen == self.screen);
        format!("{}:{}", name.map_or("page", |(_, name)| name), self.path)
    }

    pub fn from_line(line: &str) -> Option<Self> {
        let (name, path) = line.split_once(':')?;
        let (screen, _) = SCREENS.iter().find(|(_, one)| *one == name)?;
        Some(Bookmark {
            screen: *screen,
            path: path.to_string(),
        })
    }

    /// 一覧に出す名前
    pub fn name(&self) -> String {
        let stem = stem(&self.path);
        let folder = self.path.rsplit('/').nth(1);
        match folder {
            Some(folder) if self.screen == Screen::Person || stem == "概要" => folder.to_string(),
            Some(folder) if COMMON.contains(&stem) => format!("{folder}/{stem}"),
            _ => stem.to_string(),
        }
    }
}

fn stem(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(".md").unwrap_or(file)
}

/// ファイルが移っていたら、移った先につなぎ直す。変えたものがあれば true。
/// どれのことか1つに決まらないときは、何もしない（一覧に「見つかりません」と出る）
pub fn relink(bookmarks: &mut Vec<Bookmark>, files: &[String]) -> bool {
    let mut changed = false;
    for bookmark in bookmarks.iter_mut() {
        if files.contains(&bookmark.path) {
            continue;
        }
        if let Some(path) = moved_to(&bookmark.path, files) {
            bookmark.path = path;
            changed = true;
        }
    }
    if changed {
        // 移った先も、もうブックマークしてあったとき
        let mut seen: Vec<Bookmark> = Vec::new();
        bookmarks.retain(|one| {
            let is_new = !seen.contains(one);
            seen.push(one.clone());
            is_new
        });
    }
    changed
}

fn moved_to(path: &str, files: &[String]) -> Option<String> {
    let only = |tail: &str| {
        let tail = format!("/{tail}");
        let mut found = files
            .iter()
            .filter(|file| format!("/{file}").ends_with(&tail));
        found.next().filter(|_| found.next().is_none()).cloned()
    };
    let parts: Vec<&str> = path.rsplit('/').take(2).collect();
    // フォルダごと移したとき（`仕事/概要.md` が、過去のものの置き場所へなど）
    if let [file, folder] = parts[..]
        && let Some(found) = only(&format!("{folder}/{file}"))
    {
        return Some(found);
    }
    // ファイルだけ移したとき
    (!COMMON.contains(&stem(path)))
        .then(|| only(parts[0]))
        .flatten()
}

/// 設定ファイルの中で、開いているフォルダを見分ける名前。
/// 同じフォルダなら、開き方が違っても同じになるように、本当の場所にそろえる
pub fn folder_key(root: &Path) -> String {
    let real = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    real.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(path: &str) -> Bookmark {
        Bookmark {
            screen: Screen::Page,
            path: path.to_string(),
        }
    }

    fn files(list: &[&str]) -> Vec<String> {
        list.iter().map(|one| one.to_string()).collect()
    }

    #[test]
    fn 書いて読むと同じになる() {
        for (screen, _) in SCREENS {
            let path = "仕事/a:b.md".to_string();
            let bookmark = Bookmark { screen, path };
            assert_eq!(Bookmark::from_line(&bookmark.to_line()), Some(bookmark));
        }
        assert_eq!(Bookmark::from_line("知らない:a.md"), None);
        assert_eq!(Bookmark::from_line("a.md"), None);
    }

    #[test]
    fn 見分けのつく名前にする() {
        assert_eq!(page("ホーム.md").name(), "ホーム");
        assert_eq!(page("10_projects/仕事/概要.md").name(), "仕事");
        assert_eq!(page("メンバー/青木さん/1on1.md").name(), "青木さん/1on1");
        let person = Bookmark {
            screen: Screen::Person,
            path: "メンバー/青木さん/プロフィール.md".to_string(),
        };
        assert_eq!(person.name(), "青木さん");
    }

    #[test]
    fn 移った先につなぎ直す() {
        let mut list = vec![page("10_projects/仕事/概要.md"), page("00_inbox/メモ.md")];
        let now = files(&[
            "40_archives/仕事/概要.md",
            "10_projects/別/概要.md",
            "20_areas/メモ.md",
        ]);
        assert!(relink(&mut list, &now));
        assert_eq!(
            list,
            [page("40_archives/仕事/概要.md"), page("20_areas/メモ.md")]
        );
        assert!(!relink(&mut list, &now));
    }

    #[test]
    fn 決められないときは変えない() {
        let before = vec![page("a/メモ.md"), page("仕事/概要.md"), page("消した.md")];
        let mut list = before.clone();
        // 同じ名前が2つある。概要は、ほかのプロジェクトのものしかない
        let now = files(&["b/メモ.md", "c/メモ.md", "別/概要.md", "まだ消した.md"]);
        assert!(!relink(&mut list, &now));
        assert_eq!(list, before);
        // フォルダが読めなかったときも、消さずに残す
        assert!(!relink(&mut list, &[]));
        assert_eq!(list, before);
    }

    #[test]
    fn 移った先がもうあれば_1つにする() {
        let mut list = vec![page("b/メモ.md"), page("a/メモ.md")];
        assert!(relink(&mut list, &files(&["b/メモ.md"])));
        assert_eq!(list, [page("b/メモ.md")]);
    }
}
