//! Page-level edits on lopdf: picking, reordering and rotating pages, and merging documents.

use std::collections::BTreeSet;
use std::sync::Arc;

use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::{PdfError, Progress, file_from_fd, load_editable, save_document};

/// Attributes a page may inherit from its ancestors in the page tree.
const INHERITABLE: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// One page of the output: which input page it is and how many degrees to turn it clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct PageEdit {
    /// Index of the page in the input, from 0.
    pub index: u32,
    /// A multiple of 90; added to the page's current rotation.
    pub rotation: i32,
}

/// Writes a PDF with the input's pages as listed in `pages`: in that order, turned as asked.
/// Pages not listed are removed, together with everything only they used, and links to them
/// are cut, so a removed page leaves nothing behind. Split, delete, reorder and rotate all use this.
#[uniffi::export]
pub fn rearrange(input_fd: i32, output_fd: i32, pages: Vec<PageEdit>) -> Result<(), PdfError> {
    let input = file_from_fd(input_fd)?;
    let output = file_from_fd(output_fd)?;
    let mut document = load_editable(input)?;
    let page_ids: Vec<ObjectId> = document.get_pages().into_values().collect();

    if pages.is_empty() {
        return Err(PdfError::InvalidInput {
            reason: "the new PDF needs at least one page".into(),
        });
    }
    let mut chosen = BTreeSet::new();
    for edit in &pages {
        if edit.index as usize >= page_ids.len() {
            return Err(PdfError::PageOutOfRange { index: edit.index });
        }
        if edit.rotation % 90 != 0 {
            return Err(PdfError::InvalidInput {
                reason: format!("rotation {} is not a multiple of 90", edit.rotation),
            });
        }
        if !chosen.insert(edit.index) {
            return Err(PdfError::InvalidInput {
                reason: format!("page {} is listed twice", edit.index + 1),
            });
        }
    }

    let kids: Vec<ObjectId> = pages
        .iter()
        .map(|edit| page_ids[edit.index as usize])
        .collect();
    for edit in &pages {
        let id = page_ids[edit.index as usize];
        flatten_inherited(&mut document, id);
        let page = document
            .get_dictionary_mut(id)
            .map_err(|_| PdfError::InvalidPdf)?;
        let current = page.get(b"Rotate").and_then(Object::as_i64).unwrap_or(0);
        page.set(
            "Rotate",
            (current + i64::from(edit.rotation)).rem_euclid(360),
        );
    }
    let removed: BTreeSet<ObjectId> = page_ids
        .iter()
        .filter(|id| !kids.contains(id))
        .copied()
        .collect();
    for object in document.objects.values_mut() {
        cut_references(object, &removed);
    }
    replace_page_tree(&mut document, &kids)?;
    document.prune_objects();
    save_document(&mut document, output)?;
    Ok(())
}

/// Reads page ranges such as `"1-3, 5, 8-10"` (pages counted from 1) into one list of page
/// indices (from 0) per range. Spaces are ignored; `"3-1"` counts down.
#[uniffi::export]
pub fn parse_page_ranges(text: String, page_count: u32) -> Result<Vec<Vec<u32>>, PdfError> {
    let invalid = |reason: String| PdfError::InvalidInput { reason };
    let page = |part: &str| -> Result<u32, PdfError> {
        let number: u32 = part
            .trim()
            .parse()
            .map_err(|_| invalid(format!("\"{}\" is not a page number", part.trim())))?;
        if number == 0 || number > page_count {
            return Err(invalid(format!(
                "page {number} does not exist; this PDF has {page_count} pages"
            )));
        }
        Ok(number - 1)
    };
    let ranges: Vec<Vec<u32>> = text
        .split(',')
        .filter(|part| !part.trim().is_empty())
        .map(|part| match part.split_once('-') {
            Some((start, end)) => {
                let (start, end) = (page(start)?, page(end)?);
                Ok(if start <= end {
                    (start..=end).collect()
                } else {
                    (end..=start).rev().collect()
                })
            }
            None => Ok(vec![page(part)?]),
        })
        .collect::<Result<_, PdfError>>()?;
    if ranges.is_empty() {
        return Err(invalid("enter at least one page or range".into()));
    }
    Ok(ranges)
}

/// Writes one PDF with the pages of every input, in the order given.
#[uniffi::export]
pub fn merge(
    input_fds: Vec<i32>,
    output_fd: i32,
    progress: Arc<dyn Progress>,
) -> Result<(), PdfError> {
    let inputs = input_fds
        .into_iter()
        .map(file_from_fd)
        .collect::<Result<Vec<_>, _>>()?;
    let output = file_from_fd(output_fd)?;
    if inputs.len() < 2 {
        return Err(PdfError::InvalidInput {
            reason: "merging needs at least two PDFs".into(),
        });
    }
    let total = inputs.len() as u32 + 1;
    let mut merged = Document::with_version("1.7");
    let mut next_id = 1;
    let mut kids = Vec::new();
    for (done, input) in inputs.into_iter().enumerate() {
        if progress.is_cancelled() {
            return Err(PdfError::Cancelled);
        }
        progress.on_progress(done as u32, total);
        let mut document = load_editable(input)?;
        // Give every document its own range of object ids, so they cannot collide.
        document.renumber_objects_with(next_id);
        next_id = document.max_id + 1;
        let page_ids: Vec<ObjectId> = document.get_pages().into_values().collect();
        for &id in &page_ids {
            flatten_inherited(&mut document, id);
        }
        if document.version > merged.version {
            merged.version = document.version.clone();
        }
        kids.extend(page_ids);
        merged.objects.extend(document.objects);
    }
    merged.max_id = next_id - 1;
    if progress.is_cancelled() {
        return Err(PdfError::Cancelled);
    }
    progress.on_progress(total - 1, total);
    let catalog_id = merged.new_object_id();
    merged.objects.insert(
        catalog_id,
        Object::Dictionary(Dictionary::from_iter([("Type", "Catalog".into())])),
    );
    merged.trailer.set("Root", catalog_id);
    // shortcut: interactive form fields (AcroForm) of the inputs are dropped; merge their field lists if users need fillable forms kept.
    replace_page_tree(&mut merged, &kids)?;
    merged.prune_objects();
    save_document(&mut merged, output)?;
    progress.on_progress(total, total);
    Ok(())
}

/// Copies attributes the page inherits from its ancestors onto the page itself,
/// so it keeps them when it moves to another page tree.
pub(crate) fn flatten_inherited(document: &mut Document, page_id: ObjectId) {
    let mut found = Vec::new();
    for key in INHERITABLE {
        let mut node = document.get_dictionary(page_id).ok();
        while let Some(dict) = node {
            if let Ok(value) = dict.get(key) {
                found.push((key, value.clone()));
                break;
            }
            node = dict
                .get(b"Parent")
                .and_then(Object::as_reference)
                .and_then(|id| document.get_dictionary(id))
                .ok();
        }
    }
    if let Ok(page) = document.get_dictionary_mut(page_id) {
        for (key, value) in found {
            page.set(key, value);
        }
    }
}

/// Points the catalog at a new, flat page tree holding `kids` in order. The old tree is left
/// unreferenced for `prune_objects` to remove.
pub(crate) fn replace_page_tree(
    document: &mut Document,
    kids: &[ObjectId],
) -> Result<(), PdfError> {
    let pages_id = document.new_object_id();
    for &kid in kids {
        document
            .get_dictionary_mut(kid)
            .map_err(|_| PdfError::InvalidPdf)?
            .set("Parent", pages_id);
    }
    let tree = Dictionary::from_iter([
        ("Type", Object::from("Pages")),
        (
            "Kids",
            kids.iter()
                .map(|&id| Object::Reference(id))
                .collect::<Vec<_>>()
                .into(),
        ),
        ("Count", (kids.len() as i64).into()),
    ]);
    document.objects.insert(pages_id, Object::Dictionary(tree));
    document
        .catalog_mut()
        .map_err(|_| PdfError::InvalidPdf)?
        .set("Pages", pages_id);
    Ok(())
}

/// Replaces every reference to a removed page with null: outlines, links and form widgets
/// that pointed at it stop holding it in the file.
fn cut_references(object: &mut Object, removed: &BTreeSet<ObjectId>) {
    match object {
        Object::Reference(id) if removed.contains(id) => *object = Object::Null,
        Object::Array(items) => items
            .iter_mut()
            .for_each(|item| cut_references(item, removed)),
        Object::Dictionary(dict) => dict
            .iter_mut()
            .for_each(|(_, value)| cut_references(value, removed)),
        Object::Stream(stream) => stream
            .dict
            .iter_mut()
            .for_each(|(_, value)| cut_references(value, removed)),
        _ => {}
    }
}
