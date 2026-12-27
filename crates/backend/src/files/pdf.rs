//! Several PDFs as one, page after page, without drawing the pages again.

use super::output::{Output, beside};
use super::{Outcome, Reason, Saved, Trouble};
use lopdf::{Dictionary, Document, Object, ObjectId, Writer};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// What a page may take over from the nodes above it, which stay behind.
const INHERITED: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];
/// Nested deeper than this a page tree is broken.
const DEPTH: usize = 64;

pub(super) fn join(paths: &[PathBuf], name: &str, done: &mut dyn FnMut(f32)) -> Outcome<Saved> {
    let first = paths.first().ok_or(Reason::Read)?;
    let mut whole = Document::with_version("1.7");
    let mut pages: Vec<Object> = Vec::new();
    let tree = whole.new_object_id();
    let mut before = 0;
    let (mut forms, mut layers) = (Vec::new(), Layers::default());
    for (index, path) in paths.iter().enumerate() {
        before += std::fs::metadata(path).map_err(Trouble::read(path))?.len();
        let mut part = open(path)?;
        cut_loose_ends(&mut part);
        part.renumber_objects_with(whole.max_id + 1);
        whole.max_id = part.max_id;
        let found = part.get_pages();
        if found.is_empty() || (found.len() as i64) < pages_told(&part) {
            let few = format!("{}: only {} pages can be read", path.display(), found.len());
            return Err(Trouble::new(Reason::Read, few));
        }
        for id in found.into_values() {
            let mut page = with_inherited(&part, id)?;
            page.set("Parent", tree);
            part.objects.insert(id, Object::Dictionary(page));
            pages.push(id.into());
        }
        let kept = |key: &[u8]| part.catalog().ok()?.get_deref(key, &part).ok()?.as_dict().ok();
        forms.extend(kept(b"AcroForm").and_then(|form| Form::of(form, &part)));
        if let Some(own) = kept(b"OCProperties") {
            layers.add(own, &part);
        }
        whole.objects.extend(part.objects);
        done((index + 1) as f32 / (paths.len() + 1) as f32);
    }
    let mut node = Dictionary::new();
    node.set("Type", "Pages");
    node.set("Count", pages.len() as i64);
    node.set("Kids", pages);
    whole.objects.insert(tree, Object::Dictionary(node));
    let mut catalog = Dictionary::new();
    catalog.set("Type", "Catalog");
    catalog.set("Pages", tree);
    if !forms.is_empty() {
        let form = one_form(forms, &mut whole);
        catalog.set("AcroForm", form);
    }
    if !layers.all.is_empty() {
        catalog.set("OCProperties", layers.told());
    }
    let catalog = whole.add_object(catalog);
    whole.trailer.set("Root", catalog);
    // The trees and catalogs of the parts are not needed any more.
    whole.prune_objects();
    let out = Output::new(beside(first), name, "pdf");
    whole.save(&out.path)?;
    let after = out.bytes();
    Ok(Saved {
        path: out.keep()?,
        count: paths.len(),
        before,
        after,
    })
}

/// What refers to nothing stands for nothing. In the joined file its number may belong to something else.
fn cut_loose_ends(part: &mut Document) {
    fn cut(object: &mut Object, known: &HashSet<ObjectId>) {
        match object {
            Object::Reference(id) if !known.contains(id) => *object = Object::Null,
            Object::Array(items) => items.iter_mut().for_each(|item| cut(item, known)),
            Object::Dictionary(dict) => dict.iter_mut().for_each(|(_, value)| cut(value, known)),
            Object::Stream(stream) => {
                stream.dict.iter_mut().for_each(|(_, value)| cut(value, known));
                if stream.dict.get(b"Length").is_ok_and(Object::is_null) {
                    stream.dict.set("Length", stream.content.len() as i64);
                }
            }
            _ => {}
        }
    }
    let known: HashSet<ObjectId> = part.objects.keys().copied().collect();
    part.objects.values_mut().for_each(|object| cut(object, &known));
}

/// The fields to fill in of one part, with the look of what is written there.
struct Form {
    fields: Vec<Object>,
    look: Option<Object>,
    fonts: Dictionary,
    /// The reader has to draw what is written.
    draws: bool,
}

impl Form {
    fn of(form: &Dictionary, part: &Document) -> Option<Self> {
        let fields = form.get_deref(b"Fields", part).ok()?.as_array().ok()?.clone();
        let fonts = (form.get_deref(b"DR", part).and_then(Object::as_dict))
            .and_then(|from| from.get_deref(b"Font", part)?.as_dict())
            .cloned();
        (!fields.is_empty()).then(|| Self {
            fields,
            look: form.get(b"DA").ok().cloned(),
            fonts: fonts.unwrap_or_default(),
            draws: form.get(b"NeedAppearances").and_then(Object::as_bool).unwrap_or(false),
        })
    }
}

/// Fields of the same name are one field. Those of each part stay below a name of their own, or what is written in one
/// part would show in the others.
fn one_form(forms: Vec<Form>, whole: &mut Document) -> Dictionary {
    let several = forms.len() > 1;
    let (mut fields, mut fonts) = (Vec::new(), Dictionary::new());
    let mut form = Dictionary::new();
    for (index, part) in forms.into_iter().enumerate() {
        for (name, font) in &part.fonts {
            if !fonts.has(name) {
                fonts.set(name.clone(), font.clone());
            }
        }
        if part.draws {
            form.set("NeedAppearances", true);
        }
        let mut above = Dictionary::new();
        if let Some(look) = part.look {
            above.set("DA", look);
        }
        if !several {
            form.extend(&above);
            fields = part.fields;
            break;
        }
        let id = whole.new_object_id();
        for field in part.fields.iter().filter_map(|field| field.as_reference().ok()) {
            if let Ok(field) = whole.get_object_mut(field).and_then(Object::as_dict_mut) {
                field.set("Parent", id);
            }
        }
        above.set("T", Object::string_literal(format!("{}", index + 1)));
        above.set("Kids", part.fields);
        whole.objects.insert(id, Object::Dictionary(above));
        fields.push(id.into());
    }
    let mut from = Dictionary::new();
    from.set("Font", fonts);
    form.set("DR", from);
    form.set("Fields", fields);
    form
}

/// Layers, some of which do not show. Without this all of them would.
#[derive(Default)]
struct Layers {
    all: Vec<Object>,
    off: Vec<Object>,
    order: Vec<Object>,
}

impl Layers {
    fn add(&mut self, own: &Dictionary, part: &Document) {
        let list = |dict: &Dictionary, key: &[u8]| -> Vec<Object> {
            let list = dict.get_deref(key, part).and_then(Object::as_array);
            list.cloned().unwrap_or_default()
        };
        let all = list(own, b"OCGs");
        if let Ok(shown) = own.get_deref(b"D", part).and_then(Object::as_dict) {
            if shown
                .get(b"BaseState")
                .and_then(Object::as_name)
                .is_ok_and(|state| state == b"OFF")
            {
                let on = list(shown, b"ON");
                self.off.extend(all.iter().filter(|layer| !on.contains(layer)).cloned());
            } else {
                self.off.extend(list(shown, b"OFF"));
            }
            self.order.extend(list(shown, b"Order"));
        }
        self.all.extend(all);
    }

    fn told(self) -> Dictionary {
        let mut shown = Dictionary::new();
        shown.set("OFF", self.off);
        shown.set("Order", self.order);
        let mut told = Dictionary::new();
        told.set("OCGs", self.all);
        told.set("D", shown);
        told
    }
}

/// One that only needs a password to be changed opens without any, as in every reader.
fn open(path: &Path) -> Outcome<Document> {
    let read = |e: lopdf::Error| Trouble::new(Reason::Read, format!("{}: {e}", path.display()));
    let mut bytes = std::fs::read(path).map_err(Trouble::read(path))?;
    let mut doc = Document::load_mem(&bytes).map_err(read)?;
    if doc.trailer.get(b"Encrypt").is_ok_and(|lock| lock.as_dict().is_ok()) {
        set_apart(&mut bytes, &doc.trailer).map_err(read)?;
        doc = Document::load_mem(&bytes).map_err(read)?;
    }
    // Its pages would be left out untold.
    if doc.trailer.has(b"Encrypt") {
        return Err(Trouble::new(Reason::Locked, path.display()));
    }
    Ok(doc)
}

/// The library only opens a lock that is an object of its own. Many programs write it straight into the trailer: adds a
/// revision to the file in which it is one.
fn set_apart(bytes: &mut Vec<u8>, trailer: &Dictionary) -> lopdf::Result<()> {
    const MARK: &[u8] = b"startxref";
    let mark = bytes.windows(MARK.len()).rposition(|part| part == MARK);
    let last = mark.and_then(|at| {
        let number = bytes[at + MARK.len()..].trim_ascii_start();
        let end = number.iter().position(|b| !b.is_ascii_digit()).unwrap_or(number.len());
        str::from_utf8(&number[..end]).ok()?.parse::<i64>().ok()
    });
    let (Some(last), Ok(id)) = (last, trailer.get(b"Size").and_then(Object::as_i64)) else {
        return Ok(());
    };
    let mut next = Dictionary::new();
    for key in [&b"Root"[..], b"Info", b"ID"] {
        if let Ok(value) = trailer.get(key) {
            next.set(key, value.clone());
        }
    }
    next.set("Size", id + 1);
    next.set("Prev", last);
    next.set("Encrypt", Object::Reference((id as u32, 0)));
    bytes.push(b'\n');
    let lock = bytes.len();
    bytes.extend(format!("{id} 0 obj\n").bytes());
    Writer::write_object(bytes, trailer.get(b"Encrypt")?)?;
    bytes.extend(b"\nendobj\n");
    let table = bytes.len();
    bytes.extend(format!("xref\n{id} 1\n{lock:010} 00000 n \ntrailer\n").bytes());
    Writer::write_object(bytes, &Object::Dictionary(next))?;
    bytes.extend(format!("\nstartxref\n{table}\n%%EOF\n").bytes());
    Ok(())
}

/// How many pages the file says it has.
fn pages_told(part: &Document) -> i64 {
    let tree = part.catalog().and_then(|c| c.get_deref(b"Pages", part));
    let count = tree.and_then(Object::as_dict).and_then(|t| t.get_deref(b"Count", part));
    count.and_then(Object::as_i64).unwrap_or(0)
}

fn with_inherited(part: &Document, id: ObjectId) -> Outcome<Dictionary> {
    let broken = |e: lopdf::Error| Trouble::new(Reason::Read, e);
    let mut page = part.get_dictionary(id).map_err(broken)?.clone();
    let mut above = page.get(b"Parent").and_then(Object::as_reference).ok();
    for _ in 0..DEPTH {
        let Some(node) = above.and_then(|id| part.get_dictionary(id).ok()) else {
            break;
        };
        for key in INHERITED {
            if !page.has(key)
                && let Ok(value) = node.get(key)
            {
                page.set(key, value.clone());
            }
        }
        above = node.get(b"Parent").and_then(Object::as_reference).ok();
    }
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::super::output::tests::Folder;
    use super::*;
    use lopdf::dictionary;

    /// A PDF whose pages take their size from the node above.
    fn sheet(pages: usize, width: i64) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let tree = doc.new_object_id();
        let kids: Vec<Object> = (0..pages)
            .map(|_| {
                doc.add_object(dictionary! { "Type" => "Page", "Parent" => tree })
                    .into()
            })
            .collect();
        let node = dictionary! {
            "Type" => "Pages", "Count" => pages as i64, "Kids" => kids,
            "MediaBox" => vec![0.into(), 0.into(), width.into(), 100.into()],
        };
        doc.objects.insert(tree, node.into());
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
        doc.trailer.set("Root", catalog);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn pages_come_one_after_the_other_and_keep_their_size() {
        let folder = Folder::new("pdf");
        let parts = [
            folder.write("a.pdf", &sheet(2, 111)),
            folder.write("b.pdf", &sheet(1, 222)),
        ];
        let saved = join(&parts, "a (all)", &mut |_| {}).unwrap();
        let whole = Document::load(&saved.path).unwrap();
        let widths: Vec<i64> = whole
            .get_pages()
            .into_values()
            .map(|id| {
                let page = whole.get_dictionary(id).unwrap();
                page.get(b"MediaBox").unwrap().as_array().unwrap()[2].as_i64().unwrap()
            })
            .collect();
        assert_eq!(widths, [111, 111, 222]);
        assert_eq!(folder.names(), ["a (all).pdf", "a.pdf", "b.pdf"]);
    }

    /// The bytes of a PDF after a change to it.
    fn changed(change: impl FnOnce(&mut Document)) -> Vec<u8> {
        let mut doc = Document::load_mem(&sheet(2, 50)).unwrap();
        change(&mut doc);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn fields_layers_and_loose_ends_come_along() {
        let part = |written: &str| {
            changed(|doc| {
                let field = doc.add_object(dictionary! {
                    "FT" => "Tx", "T" => Object::string_literal("name"), "V" => Object::string_literal(written),
                });
                let layer = doc.add_object(dictionary! { "Type" => "OCG", "Name" => Object::string_literal("hidden") });
                let page = *doc.get_pages().values().next().unwrap();
                let page = doc.get_object_mut(page).unwrap().as_dict_mut().unwrap();
                page.set("Annots", vec![field.into()]);
                page.set("Metadata", Object::Reference((900, 0)));
                let catalog = doc.catalog_mut().unwrap();
                catalog.set(
                    "AcroForm",
                    dictionary! { "Fields" => vec![field.into()], "NeedAppearances" => true },
                );
                let shown = dictionary! { "BaseState" => "OFF" };
                catalog.set(
                    "OCProperties",
                    dictionary! { "OCGs" => vec![layer.into()], "D" => shown },
                );
            })
        };
        let folder = Folder::new("pdf-form");
        let parts = [folder.write("a.pdf", &part("An")), folder.write("b.pdf", &part("Bình"))];
        let whole = Document::load(join(&parts, "x", &mut |_| {}).unwrap().path).unwrap();
        let catalog = whole.catalog().unwrap();
        let below = |dict: &Dictionary, key: &[u8]| whole.dereference(dict.get(key).unwrap()).unwrap().1.clone();
        let form = below(catalog, b"AcroForm").as_dict().unwrap().clone();
        let groups = below(&form, b"Fields").as_array().unwrap().clone();
        let written: Vec<Vec<u8>> = (groups.iter())
            .map(|group| {
                let group = whole.dereference(group).unwrap().1.as_dict().unwrap().clone();
                let field = below(&group, b"Kids").as_array().unwrap()[0].clone();
                let field = whole.dereference(&field).unwrap().1.as_dict().unwrap().clone();
                assert!(field.has(b"Parent"));
                field.get(b"V").unwrap().as_str().unwrap().to_vec()
            })
            .collect();
        assert_eq!(written, ["An".as_bytes(), "Bình".as_bytes()]);
        let layers = below(catalog, b"OCProperties").as_dict().unwrap().clone();
        let shown = below(&layers, b"D").as_dict().unwrap().clone();
        assert_eq!(shown.get(b"OFF").unwrap().as_array().unwrap().len(), 2);
        let first = *whole.get_pages().values().next().unwrap();
        assert!(whole.get_dictionary(first).unwrap().get(b"Metadata").unwrap().is_null());
    }

    #[test]
    fn a_locked_file_or_a_lost_page_is_told() {
        let lock = || dictionary! { "Filter" => "Standard", "V" => 1, "R" => 2, "P" => -4 };
        let inside = changed(|doc| doc.trailer.set("Encrypt", lock()));
        let beside = changed(|doc| {
            let id = doc.add_object(lock());
            doc.trailer.set("Encrypt", id);
        });
        let lost = changed(|doc| {
            let last = *doc.get_pages().values().last().unwrap();
            doc.objects.remove(&last);
        });
        for (name, bytes, reason) in [
            ("inside", inside, Reason::Locked),
            ("beside", beside, Reason::Locked),
            ("lost", lost, Reason::Read),
        ] {
            let folder = Folder::new(&format!("pdf-{name}"));
            let parts = [folder.write("a.pdf", &sheet(1, 10)), folder.write("b.pdf", &bytes)];
            assert_eq!(join(&parts, "x", &mut |_| {}).unwrap_err().reason, reason, "{name}");
            assert_eq!(folder.names(), ["a.pdf", "b.pdf"], "{name}");
        }
    }

    #[test]
    fn a_broken_file_is_told_and_leaves_nothing_behind() {
        let folder = Folder::new("pdf-bad");
        let parts = [
            folder.write("a.pdf", &sheet(1, 10)),
            folder.write("b.pdf", b"no pdf at all"),
        ];
        assert_eq!(join(&parts, "x", &mut |_| {}).unwrap_err().reason, Reason::Read);
        assert_eq!(folder.names(), ["a.pdf", "b.pdf"]);
    }
}
