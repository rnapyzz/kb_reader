//! プロジェクトとメンバーの一覧の、自分で決めた並び順。
//! 並びは、フォルダから見たファイルの場所の一覧で持ち、設定ファイルに覚えておく

use std::path::Path;

/// 並び順に書く名前。Mac と Windows で同じになるように、区切りは `/` にする
pub fn key(path: &Path, root: &Path) -> String {
    let path = path.strip_prefix(root).unwrap_or(path);
    path.to_string_lossy().replace('\\', "/")
}

/// 決めた順に並べる。まだ順番のないもの（新しく増えたもの）は、もとの順のまま後ろに置く
pub fn arrange<T>(list: &mut [T], order: &[String], key: impl Fn(&T) -> String) {
    list.sort_by_cached_key(|item| {
        let key = key(item);
        let place = order.iter().position(|one| *one == key);
        place.unwrap_or(order.len())
    });
}

/// from を to の場所に動かしたあとの並び順。shown は、今の画面の並び。
/// 下に動かすと to のすぐ下、上に動かすと to のすぐ上に入る
pub fn moved(shown: &[String], order: &[String], from: &str, to: &str) -> Vec<String> {
    let mut new = shown.to_vec();
    let place = |name: &str| shown.iter().position(|one| one == name);
    if let (Some(from), Some(to)) = (place(from), place(to)) {
        let item = new.remove(from);
        new.insert(to, item);
    }
    // ほかのフォルダを開いていたときの順番も、消さずに残す
    new.extend(order.iter().filter(|one| !shown.contains(one)).cloned());
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<String> {
        text.chars().map(String::from).collect()
    }

    #[test]
    fn 決めた順に並べて_新しいものは後ろ() {
        let mut list = names("新abc古");
        arrange(&mut list, &names("cba"), String::clone);
        assert_eq!(list, names("cba新古"));
        // 決めていなければ、もとの順のまま
        let mut list = names("bca");
        arrange(&mut list, &[], String::clone);
        assert_eq!(list, names("bca"));
    }

    #[test]
    fn 動かした先に入る() {
        let shown = names("abcd");
        assert_eq!(moved(&shown, &[], "a", "c"), names("bcad"));
        assert_eq!(moved(&shown, &[], "d", "b"), names("adbc"));
        assert_eq!(moved(&shown, &[], "a", "d"), names("bcda"));
        assert_eq!(moved(&shown, &[], "b", "b"), shown);
        assert_eq!(moved(&shown, &[], "ない", "b"), shown);
    }

    #[test]
    fn 今出ていないものの順番も残す() {
        let order = names("xbya");
        assert_eq!(moved(&names("ba"), &order, "a", "b"), names("abxy"));
    }

    #[test]
    fn 場所の書き方をそろえる() {
        let root = Path::new("/kb");
        assert_eq!(key(Path::new("/kb/仕事/概要.md"), root), "仕事/概要.md");
    }
}
