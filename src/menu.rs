//! 左の一覧の上に並ぶ入口（今日、プロジェクト一覧、メンバー、議事録、カレンダー）。
//! 使わないものは、設定で1つずつ隠せる

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Menu {
    Today,
    Projects,
    People,
    Meetings,
    Calendar,
}

impl Menu {
    /// 左の一覧に並べる順
    pub const ALL: [Menu; 5] = [
        Menu::Today,
        Menu::Projects,
        Menu::People,
        Menu::Meetings,
        Menu::Calendar,
    ];

    /// 画面に出す名前
    pub const fn name(self) -> &'static str {
        match self {
            Menu::Today => "今日",
            Menu::Projects => "プロジェクト一覧",
            Menu::People => "メンバー",
            Menu::Meetings => "議事録",
            Menu::Calendar => "カレンダー",
        }
    }

    /// 開くキー。番号は、左の一覧に並べる順（ALL）に合わせる。
    /// 左の一覧、設定の一覧、キーの登録のどれも、ここを見る
    pub const fn keys(self) -> &'static str {
        match self {
            Menu::Today => "Cmd+1",
            Menu::Projects => "Cmd+2",
            Menu::People => "Cmd+3",
            Menu::Meetings => "Cmd+4",
            Menu::Calendar => "Cmd+5",
        }
    }

    /// 設定ファイルに書く名前。変えると、前の設定が効かなくなる
    pub fn id(self) -> &'static str {
        match self {
            Menu::Today => "today",
            Menu::Projects => "projects",
            Menu::People => "people",
            Menu::Meetings => "meetings",
            Menu::Calendar => "calendar",
        }
    }
}

/// 隠しているかを逆にする。
/// 出すものではなく隠すものを覚えるので、あとで入口を増やしたときに、はじめから出る。
/// 知らない名前（新しい版で書いたもの）は、そのまま残す
pub fn toggle(hidden: &mut Vec<String>, menu: Menu) {
    if is_hidden(hidden, menu) {
        hidden.retain(|id| id != menu.id());
    } else {
        hidden.push(menu.id().to_string());
    }
}

pub fn is_hidden(hidden: &[String], menu: Menu) -> bool {
    hidden.iter().any(|id| id == menu.id())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn はじめは全部出ていて_1つずつ隠して戻せる() {
        let mut hidden = Vec::new();
        assert!(Menu::ALL.iter().all(|menu| !is_hidden(&hidden, *menu)));
        toggle(&mut hidden, Menu::People);
        toggle(&mut hidden, Menu::Today);
        assert!(is_hidden(&hidden, Menu::People) && is_hidden(&hidden, Menu::Today));
        assert!(!is_hidden(&hidden, Menu::Projects));
        toggle(&mut hidden, Menu::People);
        assert_eq!(hidden, ["today"]);
    }

    #[test]
    fn キーの番号は並び順と同じ() {
        for (i, menu) in Menu::ALL.into_iter().enumerate() {
            assert_eq!(menu.keys(), format!("Cmd+{}", i + 1));
        }
    }

    #[test]
    fn 知らない名前は残しておく() {
        let mut hidden = vec!["someday".to_string()];
        toggle(&mut hidden, Menu::Meetings);
        toggle(&mut hidden, Menu::Meetings);
        assert_eq!(hidden, ["someday"]);
    }
}
