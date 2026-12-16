//! The pictures a copy shows travel with it ([`Fragment::media`]): pasted into another document,
//! they go into that document's media, under keys that don't collide with its own (#Copy between
//! documents). A copy names its pictures by their key in the document it came from, and another
//! document has none of them, or another picture under the same key.
//!
//! Pictures are named by inline pictures, the pictures drawn in graphics, the members of groups
//! and drawing canvases, and table cell backgrounds.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::Fragment;
use crate::para::InlineObject;
use crate::table::MAX_TABLE_DEPTH;
use crate::{Block, Document, Part};

/// Groups nested deeper than this aren't followed (a hostile file can nest them without end).
const MAX_GROUP_DEPTH: usize = 32;

/// Every media key `o` names.
fn object_keys<'a>(o: &'a InlineObject, depth: usize, out: &mut BTreeSet<&'a str>) {
    match o {
        InlineObject::Image { media, .. } => {
            out.insert(media.as_str());
        }
        InlineObject::Graphic { graphic, .. } => {
            for i in &graphic.items {
                if let crate::graphic::GraphicItem::Image { media, .. } = i {
                    out.insert(media.as_str());
                }
            }
        }
        InlineObject::Group { children, .. } if depth < MAX_GROUP_DEPTH => children.iter().for_each(|c| object_keys(&c.obj, depth + 1, out)),
        _ => {}
    }
}

/// Every media key the blocks name (in tables too, to [`MAX_TABLE_DEPTH`]).
fn block_keys<'a>(blocks: impl Iterator<Item = &'a Block>, out: &mut BTreeSet<&'a str>) {
    let mut todo: Vec<(&Block, usize)> = blocks.map(|b| (b, 0)).collect();
    while let Some((b, depth)) = todo.pop() {
        match b {
            Block::Para(p) => p.objects.iter().for_each(|o| object_keys(o, 0, out)),
            Block::Table(t) if depth < MAX_TABLE_DEPTH => {
                for c in t.rows.iter().flat_map(|r| r.cells.iter()) {
                    if let Some(pic) = &c.props.picture {
                        out.insert(pic.media.as_str());
                    }
                    todo.extend(c.blocks.iter().map(|cb| (&**cb, depth + 1)));
                }
            }
            Block::Table(_) => {}
        }
    }
}

/// Renames in `o` the keys `map` renames.
fn relink_object(o: &mut InlineObject, map: &BTreeMap<String, String>, depth: usize) {
    match o {
        InlineObject::Image { media, .. } => {
            if let Some(k) = map.get(media.as_str()) {
                *media = k.clone();
            }
        }
        InlineObject::Graphic { graphic, .. } => {
            let named =
                |i: &crate::graphic::GraphicItem| matches!(i, crate::graphic::GraphicItem::Image { media, .. } if map.contains_key(media.as_str()));
            // Shared with the document copied from: copied only when one of its pictures moves.
            if graphic.items.iter().any(named) {
                for i in &mut Arc::make_mut(graphic).items {
                    if let crate::graphic::GraphicItem::Image { media, .. } = i
                        && let Some(k) = map.get(media.as_str())
                    {
                        *media = k.clone();
                    }
                }
            }
        }
        InlineObject::Group { children, .. } if depth < MAX_GROUP_DEPTH => {
            children.iter_mut().for_each(|c| relink_object(&mut c.obj, map, depth + 1))
        }
        _ => {}
    }
}

/// Renames in `b` (in tables too) the keys `map` renames.
fn relink_block(b: &mut Block, map: &BTreeMap<String, String>, depth: usize) {
    match b {
        Block::Para(p) => {
            if p.objects.iter().any(|o| {
                let mut keys = BTreeSet::new();
                object_keys(o, 0, &mut keys);
                keys.iter().any(|k| map.contains_key(*k))
            }) {
                p.objects.iter_mut().for_each(|o| relink_object(o, map, 0));
                p.touch();
            }
        }
        Block::Table(t) if depth < MAX_TABLE_DEPTH => {
            for c in t.rows.iter_mut().flat_map(|r| r.cells.iter_mut()) {
                if let Some(k) = c.props.picture.as_ref().and_then(|pic| map.get(pic.media.as_str())).cloned()
                    && let Some(pic) = c.props.picture.as_mut()
                {
                    pic.media = k;
                }
                c.blocks.iter_mut().for_each(|cb| relink_block(Arc::make_mut(cb), map, depth + 1));
            }
        }
        Block::Table(_) => {}
    }
}

impl Document {
    /// The pictures `blocks` and the text boxes `parts` show, from this document's media (the
    /// bytes are shared, not copied).
    pub fn media_of(&self, blocks: &[Block], parts: &BTreeMap<u32, Part>) -> BTreeMap<String, Arc<Vec<u8>>> {
        let mut keys = BTreeSet::new();
        block_keys(blocks.iter().chain(parts.values().flat_map(|p| p.blocks.iter().map(|b| &**b))), &mut keys);
        keys.into_iter().filter_map(|k| Some((k.to_string(), self.media.get(k)?.clone()))).collect()
    }
}

impl Fragment {
    /// `blocks` and `parts` with the pictures they show from `doc`.
    pub(crate) fn of(doc: &Document, blocks: Vec<Block>, parts: BTreeMap<u32, Part>) -> Fragment {
        let media = doc.media_of(&blocks, &parts);
        Fragment { blocks, parts, media }
    }

    /// Before pasting into `doc`: the pictures it shows go into `doc`'s media, and its objects
    /// name them by their keys there. A picture `doc` already holds under the same key (a copy
    /// pasted back into its own document) stays as it is; one it holds under another key is
    /// named by that key; another gets a new key. [`Fragment::media`] is emptied.
    pub fn bring_media(&mut self, doc: &mut Document) {
        let media = std::mem::take(&mut self.media);
        let mut keys = BTreeSet::new();
        block_keys(self.blocks.iter().chain(self.parts.values().flat_map(|p| p.blocks.iter().map(|b| &**b))), &mut keys);
        let mut map = BTreeMap::new();
        for key in keys {
            let Some(bytes) = media.get(key) else { continue };
            if doc.media.get(key).is_some_and(|ours| Arc::ptr_eq(ours, bytes) || **ours == **bytes) {
                continue;
            }
            let ext = key.rsplit_once('.').map_or("png", |(_, e)| e);
            let new = doc.add_media((**bytes).clone(), ext);
            if new != key {
                map.insert(key.to_string(), new);
            }
        }
        if map.is_empty() {
            return;
        }
        self.blocks.iter_mut().for_each(|b| relink_block(b, &map, 0));
        for part in self.parts.values_mut() {
            part.blocks.iter_mut().for_each(|b| relink_block(Arc::make_mut(b), &map, 0));
        }
    }
}
