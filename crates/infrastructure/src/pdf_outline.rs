use crate::extractors::pdf_extractor::decode_pdf_bytes;
use domain::{toc_title, TocEntry, MAX_TOC_DEPTH, MAX_TOC_ENTRIES};
use hayro::hayro_syntax::object::dict::keys::{
    A, D, DEST, DESTS, FIRST, KIDS, NAMES, NEXT, OUTLINES, S, TITLE,
};
use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, Name, Object, ObjectIdentifier};
use hayro::hayro_syntax::Pdf;
use std::collections::{HashMap, HashSet};

const MAX_OUTLINE_VISITS: usize = 4 * MAX_TOC_ENTRIES;
const MAX_NAME_TREE_NODES: usize = 10_000;
const MAX_DESTINATION_HOPS: usize = 4;

struct Destinations<'a> {
    pages: HashMap<ObjectIdentifier, usize>,
    page_count: usize,
    legacy: Option<Dict<'a>>,
    named: HashMap<Vec<u8>, Object<'a>>,
}

impl<'a> Destinations<'a> {
    fn new(pdf: &'a Pdf, catalog: &Dict<'a>) -> Self {
        let pages = pdf
            .pages()
            .iter()
            .enumerate()
            .filter_map(|(index, page)| page.raw().obj_id().map(|id| (id, index)))
            .collect();
        let named = catalog
            .get::<Dict<'_>>(NAMES)
            .and_then(|names| names.get::<Dict<'_>>(DESTS))
            .map(name_tree_entries)
            .unwrap_or_default();
        Self {
            pages,
            page_count: pdf.pages().len(),
            legacy: catalog.get::<Dict<'_>>(DESTS),
            named,
        }
    }

    fn page_of(&self, destination: Object<'a>, hops: usize) -> Option<usize> {
        if hops > MAX_DESTINATION_HOPS {
            return None;
        }
        match destination {
            Object::Array(array) => self.explicit_page(&array),
            Object::Dict(dict) => self.page_of(dict.get::<Object<'_>>(D)?, hops + 1),
            Object::Name(name) => self.page_of(self.named_destination(&name)?, hops + 1),
            Object::String(name) => {
                self.page_of(self.named_destination(name.as_bytes())?, hops + 1)
            }
            _ => None,
        }
    }

    fn explicit_page(&self, array: &Array<'a>) -> Option<usize> {
        match array.raw_iter().next()? {
            MaybeRef::Ref(page) => self.pages.get(&page.into()).copied(),
            MaybeRef::NotRef(Object::Number(number)) => {
                let index = number.as_f64();
                (index >= 0.0 && (index as usize) < self.page_count).then_some(index as usize)
            }
            MaybeRef::NotRef(_) => None,
        }
    }

    fn named_destination(&self, name: &[u8]) -> Option<Object<'a>> {
        self.named.get(name).cloned().or_else(|| {
            let key = Name::new_unescaped(name);
            self.legacy.as_ref()?.get::<Object<'_>>(&*key)
        })
    }
}

fn name_tree_entries<'a>(root: Dict<'a>) -> HashMap<Vec<u8>, Object<'a>> {
    let mut entries = HashMap::new();
    let mut pending = vec![root];
    let mut visited = 0;
    while let Some(node) = pending.pop() {
        visited += 1;
        if visited > MAX_NAME_TREE_NODES {
            break;
        }
        if let Some(names) = node.get::<Array<'_>>(NAMES) {
            let mut items = names.iter::<Object<'_>>();
            while let (Some(key), Some(value)) = (items.next(), items.next()) {
                if let Object::String(key) = key {
                    entries.entry(key.as_bytes().to_vec()).or_insert(value);
                }
            }
        }
        if let Some(kids) = node.get::<Array<'_>>(KIDS) {
            pending.extend(kids.iter::<Dict<'_>>());
        }
    }
    entries
}

fn item_destination<'a>(item: &Dict<'a>) -> Option<Object<'a>> {
    item.get::<Object<'_>>(DEST).or_else(|| {
        let action = item.get::<Dict<'_>>(A)?;
        let go_to = action
            .get::<Name<'_>>(S)
            .is_some_and(|kind| &*kind == b"GoTo");
        go_to.then(|| action.get::<Object<'_>>(D)).flatten()
    })
}

pub(crate) fn pdf_outline(pdf: &Pdf) -> Vec<TocEntry> {
    let xref = pdf.xref();
    let Some(catalog) = xref.get::<Dict<'_>>(xref.root_id()) else {
        return Vec::new();
    };
    let Some(first) = catalog
        .get::<Dict<'_>>(OUTLINES)
        .and_then(|outlines| outlines.get::<Dict<'_>>(FIRST))
    else {
        return Vec::new();
    };
    let destinations = Destinations::new(pdf, &catalog);
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    let mut pending = vec![(first, 0_usize)];
    let mut visits = 0;
    while let Some((item, depth)) = pending.pop() {
        visits += 1;
        if visits > MAX_OUTLINE_VISITS || entries.len() == MAX_TOC_ENTRIES {
            break;
        }
        if item.obj_id().is_some_and(|id| !seen.insert(id)) {
            continue;
        }
        if let Some(next) = item.get::<Dict<'_>>(NEXT) {
            pending.push((next, depth));
        }
        if let Some(child) = item.get::<Dict<'_>>(FIRST) {
            pending.push((child, depth + 1));
        }
        let title = item
            .get::<hayro::hayro_syntax::object::String<'_>>(TITLE)
            .and_then(|title| decode_pdf_bytes(title.as_bytes()))
            .and_then(|title| toc_title(&title));
        let page = item_destination(&item).and_then(|target| destinations.page_of(target, 0));
        if let (Some(title), Some(position)) = (title, page) {
            entries.push(TocEntry {
                title,
                depth: depth.min(usize::from(MAX_TOC_DEPTH)) as u8,
                position,
                anchor: None,
            });
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf_pages::tests::pdf_with_objects;

    fn outline_of(objects: &[&str]) -> Vec<(String, u8, usize)> {
        let pdf = Pdf::new(pdf_with_objects(objects)).unwrap();
        pdf_outline(&pdf)
            .into_iter()
            .map(|entry| (entry.title, entry.depth, entry.position))
            .collect()
    }

    const THREE_PAGES: [&str; 4] = [
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
    ];

    #[test]
    fn nested_bookmarks_keep_their_order_depth_and_page() {
        let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R >>"];
        objects.extend(THREE_PAGES);
        objects.extend([
            "<< /Type /Outlines /First 7 0 R /Last 9 0 R >>",
            "<< /Title (Part one) /Parent 6 0 R /Next 9 0 R /First 8 0 R /Dest [3 0 R /Fit] >>",
            "<< /Title <FEFF00C90074006100700065> /Parent 7 0 R /A << /S /GoTo /D [4 0 R /XYZ 0 0 0] >> >>",
            "<< /Title (Part two) /Parent 6 0 R /Prev 7 0 R /Dest (second) >>",
            "<< /Dests 11 0 R >>",
            "<< /Names [(second) [5 0 R /Fit]] >>",
        ]);
        objects[0] = "<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R /Names 10 0 R >>";

        assert_eq!(
            outline_of(&objects),
            vec![
                ("Part one".to_string(), 0, 0),
                ("Étape".to_string(), 1, 1),
                ("Part two".to_string(), 0, 2),
            ]
        );
    }

    #[test]
    fn a_looping_outline_stops_instead_of_spinning() {
        let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R >>"];
        objects.extend(THREE_PAGES);
        objects.extend([
            "<< /Type /Outlines /First 7 0 R >>",
            "<< /Title (Again) /Next 7 0 R /First 7 0 R /Dest [3 0 R /Fit] >>",
        ]);

        assert_eq!(outline_of(&objects), vec![("Again".to_string(), 0, 0)]);
    }

    #[test]
    fn a_pdf_without_bookmarks_has_an_empty_outline() {
        let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R >>"];
        objects.extend(THREE_PAGES);

        assert!(outline_of(&objects).is_empty());
    }
}
