//! 左の一覧の入口（今日、プロジェクト一覧、メンバー、議事録、カレンダー）を開く・隠す。種類は menu.rs にある

use super::*;
use crate::menu;

impl Viewer {
    pub(super) fn shows(&self, menu: Menu) -> bool {
        !menu::is_hidden(&self.hidden_menus, menu)
    }

    /// 入口やキーから開く。隠しているものは開かない
    pub(super) fn open_menu(&mut self, menu: Menu) {
        if !self.shows(menu) {
            return;
        }
        match menu {
            Menu::Today => self.open_today(),
            Menu::Projects => self.open_projects(),
            Menu::People => self.open_people(None),
            Menu::Meetings => self.open_meetings(None),
            Menu::Calendar => self.open_calendar(),
        }
    }

    /// 今、その入口の画面を出しているか
    fn is_open(&self, menu: Menu) -> bool {
        match menu {
            Menu::Today => self.today.is_some(),
            Menu::Projects => self.projects.is_some(),
            Menu::People => self.people.is_some(),
            Menu::Meetings => self.meetings.is_some(),
            Menu::Calendar => self.calendar.is_some(),
        }
    }

    /// 出す・隠すを切り替えて、設定ファイルに覚えておく
    pub(super) fn toggle_menu(&mut self, menu: Menu) {
        menu::toggle(&mut self.hidden_menus, menu);
        let hidden = self.hidden_menus.clone();
        Config::update(|config| config.hidden_menus = Some(hidden));
        if !self.shows(menu) {
            // 隠した一覧に「戻る」で出てこないようにする。1人分や1回分の画面は、ブックマークからも開けるので残す
            self.history.retain(|page| {
                let list = match page {
                    Page::Today => Menu::Today,
                    Page::Projects => Menu::Projects,
                    Page::People(None) => Menu::People,
                    Page::Meetings(None) => Menu::Meetings,
                    Page::Calendar(..) => Menu::Calendar,
                    Page::People(_) | Page::Meetings(_) | Page::File(_) => return true,
                };
                list != menu
            });
            // 1人分や1回分の画面を見ているときは、そのままにする
            let shows_list = match menu {
                Menu::Today | Menu::Projects | Menu::Calendar => self.is_open(menu),
                Menu::People => self.people.as_ref().is_some_and(|p| p.current.is_none()),
                Menu::Meetings => self.meetings.as_ref().is_some_and(|m| m.current.is_none()),
            };
            if shows_list {
                self.show_first();
                // 「戻る」を押しても、同じページのままにならないようにする
                if let Some(Page::File(path)) = self.history.last()
                    && self.selected.as_ref() == Some(path)
                {
                    self.history.pop();
                }
            }
        }
        // 「今日」とカレンダーには、隠したものの分を出さないので、集め直す
        if let Some(old) = &self.calendar {
            self.calendar = Some(self.load_calendar(old.month, old.day));
        }
        if self.today.is_some() {
            self.today = Some(self.load_today());
            self.selection = None;
            self.selecting = None;
        }
    }

    pub(super) fn render_menu_link(
        &self,
        menu: Menu,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        link_row(menu.id(), 0, self.is_open(menu), self.theme)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_menu(menu);
                cx.notify();
            }))
            .child(menu.name())
            .child(key_hint(menu.keys(), self.theme))
    }
}
