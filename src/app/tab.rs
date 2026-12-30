use crate::engine::mesin::ViewId;

/// Satu web view: url, judul, dan handle view mesin (M1.2).
/// Sleep tier / audible / excluded menyusul di M5 (ROADMAP).
pub struct Tab {
    url: String,
    title: String,
    view: Option<ViewId>,
    creating: bool,
}

impl Tab {
    pub fn new(url: String) -> Self {
        Self {
            url,
            title: String::from("Dreamy"),
            view: None,
            creating: false,
        }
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
}
