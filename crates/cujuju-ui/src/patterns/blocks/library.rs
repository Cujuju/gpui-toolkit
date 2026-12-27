use super::*;
const LIBRARY_HEIGHT: f32 = 246.;
impl PatternWorkshop {
    pub(super) fn library(&mut self, b: &Block, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let search = self.input(SEARCH, "", 1, w, cx, |_, _| {});
        let query = search.read(cx).text().trim().to_lowercase();
        let mut list = stack()
            .id("catalog")
            .max_h(px(LIBRARY_HEIGHT))
            .overflow_y_scroll()
            .track_scroll(&self.catalog_scroll);
        let mut category = "";
        let mut choices = row();
        for &k in Kind::ALL {
            if k == Kind::Group && b.inner.is_none() {
                continue;
            }
            if !format!("{} {} {}", k.category(), k.label(), k.key())
                .to_lowercase()
                .contains(&query)
            {
                continue;
            }
            if category != k.category() {
                if !category.is_empty() {
                    list = list.child(choices)
                }
                category = k.category();
                list = list.child(title(category));
                choices = row();
            }
            choices = choices.child(edit(k.label(), k == b.kind, w, cx, move |s| s.choose(k)))
        }
        stack()
            .child(hint(SEARCH, w, cx))
            .child(slot(SEARCH, search))
            .child(list.child(choices).follow_focus(&self.catalog_scroll))
    }
}
