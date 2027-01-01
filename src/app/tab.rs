use crate::engine::mesin::ViewId;

/// Satu web view: url, judul, dan handle view mesin (M1.2).
/// Sleep tier / audible / excluded menyusul di M5 (ROADMAP).
pub struct Tab {
    /// Identitas stabil mesin, bukan indeks di `Window::tabs` — tab bisa
    /// ditutup/dibuka lagi tanpa tabrakan id (M2).
    id: ViewId,
    url: String,
    title: String,
    view: Option<ViewId>,
    creating: bool,
    /// Tab pinned: sempit, tanpa `×`, selalu di kiri strip (M2).
    pinned: bool,
}

impl Tab {
    pub fn new(id: ViewId, url: String) -> Self {
        Self {
            id,
            url,
            title: String::from("Dreamy"),
            view: None,
            creating: false,
            pinned: false,
        }
    }

    pub fn id(&self) -> ViewId {
        self.id
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn view(&self) -> Option<ViewId> {
        self.view
    }

    /// Benar tepat sekali: tab belum punya view dan tidak sedang diminta.
    pub fn request_view(&mut self) -> bool {
        if self.view.is_none() && !self.creating {
            self.creating = true;
            true
        } else {
            false
        }
    }

    pub fn cancel_view(&mut self) {
        self.creating = false;
    }

    pub fn set_view(&mut self, v: Option<ViewId>) {
        self.view = v;
        self.creating = false;
    }

    pub fn set_title(&mut self, t: String) {
        self.title = t;
    }

    pub fn set_url(&mut self, u: String) {
        self.url = u;
    }

    pub fn is_pinned(&self) -> bool {
        self.pinned
    }

    pub fn set_pinned(&mut self, pinned: bool) {
        self.pinned = pinned;
    }
}

#[cfg(test)]
mod tests {
    use super::Tab;

    #[test]
    fn keeps_its_stable_id_and_url() {
        let t = Tab::new(7, "about:newtab".to_string());
        assert_eq!(t.id(), 7);
        assert_eq!(t.url(), "about:newtab");
        assert_eq!(t.view(), None);
    }
}
