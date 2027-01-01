//! The HTML tree markdownify walks, shaped like BeautifulSoup's: elements,
//! text strings, and comment-like nodes that are kept for sibling relations
//! but never rendered.

use std::borrow::Cow;

#[derive(Debug, Clone)]
pub enum Kind {
    Element {
        name: Cow<'static, str>,
        /// in document order; a repeated attribute keeps its first position
        attrs: Vec<(String, String)>,
    },
    /// NavigableString, including CDATA, declarations and processing
    /// instructions, which markdownify renders as text
    Text(String),
    /// comments and doctypes, which markdownify skips
    Comment(String),
}

#[derive(Debug)]
struct DNode {
    kind: Kind,
    parent: Option<usize>,
    children: Vec<usize>,
    /// index within the parent's children
    pos: usize,
}

#[derive(Debug)]
pub struct Dom {
    nodes: Vec<DNode>,
}

pub const ROOT: usize = 0;

impl Dom {
    /// `root_name` is "[document]" for a whole parsed document.
    pub fn new(root_name: &'static str) -> Self {
        let root = DNode {
            kind: Kind::Element {
                name: Cow::Borrowed(root_name),
                attrs: Vec::new(),
            },
            parent: None,
            children: Vec::new(),
            pos: 0,
        };
        Dom { nodes: vec![root] }
    }

    pub fn push(&mut self, parent: usize, kind: Kind) -> usize {
        let id = self.nodes.len();
        let pos = self.nodes[parent].children.len();
        self.nodes.push(DNode {
            kind,
            parent: Some(parent),
            children: Vec::new(),
            pos,
        });
        self.nodes[parent].children.push(id);
        id
    }

    pub fn element(
        &mut self,
        parent: usize,
        name: impl Into<Cow<'static, str>>,
        attrs: Vec<(String, String)>,
    ) -> usize {
        self.push(
            parent,
            Kind::Element {
                name: name.into(),
                attrs,
            },
        )
    }

    /// Append text, merging with a preceding text node, as the HTML parser
    /// does for text that mammoth writes in pieces.
    pub fn text(&mut self, parent: usize, s: String) {
        if s.is_empty() {
            return;
        }
        if let Some(&last) = self.nodes[parent].children.last()
            && let Kind::Text(t) = &mut self.nodes[last].kind
        {
            t.push_str(&s);
            return;
        }
        self.push(parent, Kind::Text(s));
    }

    /// `PageElement.extract()`: detach a node; its former neighbours become
    /// siblings without merging.
    pub fn remove(&mut self, id: usize) {
        let Some(p) = self.nodes[id].parent.take() else {
            return;
        };
        let pos = self.nodes[id].pos;
        self.nodes[p].children.remove(pos);
        for i in pos..self.nodes[p].children.len() {
            let c = self.nodes[p].children[i];
            self.nodes[c].pos = i;
        }
    }

    /// `PageElement.insert_before(string)`: a new text sibling before `id`.
    pub fn insert_text_before(&mut self, id: usize, text: String) {
        let Some(p) = self.nodes[id].parent else {
            return;
        };
        let pos = self.nodes[id].pos;
        let new = self.nodes.len();
        self.nodes.push(DNode {
            kind: Kind::Text(text),
            parent: Some(p),
            children: Vec::new(),
            pos,
        });
        self.nodes[p].children.insert(pos, new);
        for i in pos + 1..self.nodes[p].children.len() {
            let c = self.nodes[p].children[i];
            self.nodes[c].pos = i;
        }
    }

    /// A new element with no parent yet (`soup.new_tag`).
    pub fn new_element(&mut self, name: Cow<'static, str>, attrs: Vec<(String, String)>) -> usize {
        self.nodes.push(DNode {
            kind: Kind::Element { name, attrs },
            parent: None,
            children: Vec::new(),
            pos: 0,
        });
        self.nodes.len() - 1
    }

    /// `Tag.append(node)`: move `id` to the end of `parent`.
    pub fn append(&mut self, parent: usize, id: usize) {
        self.remove(id);
        self.nodes[id].parent = Some(parent);
        self.nodes[id].pos = self.nodes[parent].children.len();
        self.nodes[parent].children.push(id);
    }

    /// `target.insert_before(node)`: move `id` just before `target`.
    pub fn insert_before(&mut self, target: usize, id: usize) {
        self.remove(id);
        let Some(p) = self.nodes[target].parent else {
            return;
        };
        let pos = self.nodes[target].pos;
        self.nodes[id].parent = Some(p);
        self.nodes[p].children.insert(pos, id);
        for i in pos..self.nodes[p].children.len() {
            let c = self.nodes[p].children[i];
            self.nodes[c].pos = i;
        }
    }

    /// Copy `src`'s node `id` and its descendants under `parent`; the new
    /// node's id.
    pub fn copy_from(&mut self, parent: usize, src: &Dom, id: usize) -> usize {
        let new = self.push(parent, src.nodes[id].kind.clone());
        let mut stack = vec![(id, new)];
        while let Some((from, to)) = stack.pop() {
            for &c in &src.nodes[from].children {
                let copy = self.push(to, src.nodes[c].kind.clone());
                stack.push((c, copy));
            }
        }
        new
    }

    pub fn remove_attr(&mut self, id: usize, key: &str) {
        if let Kind::Element { attrs, .. } = &mut self.nodes[id].kind {
            attrs.retain(|(k, _)| k != key);
        }
    }

    /// `Tag.append(string)`: a new text node at the end, never merged.
    pub fn append_text(&mut self, id: usize, text: String) {
        self.push(id, Kind::Text(text));
    }

    /// The `.string` setter: replace all children with one text node.
    pub fn set_string(&mut self, id: usize, text: String) {
        for c in std::mem::take(&mut self.nodes[id].children) {
            self.nodes[c].parent = None;
        }
        self.push(id, Kind::Text(text));
    }

    /// bs4 class matching: any whitespace-separated class, or the whole value.
    pub fn has_class(&self, id: usize, class: &str) -> bool {
        self.attr(id, "class")
            .is_some_and(|v| v == class || v.split_ascii_whitespace().any(|c| c == class))
    }

    pub fn kind(&self, id: usize) -> &Kind {
        &self.nodes[id].kind
    }

    pub fn children(&self, id: usize) -> &[usize] {
        &self.nodes[id].children
    }

    pub fn name(&self, id: usize) -> Option<&str> {
        match &self.nodes[id].kind {
            Kind::Element { name, .. } => Some(name),
            _ => None,
        }
    }

    pub fn attr(&self, id: usize, key: &str) -> Option<&str> {
        match &self.nodes[id].kind {
            Kind::Element { attrs, .. } => attrs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str()),
            _ => None,
        }
    }

    pub fn set_attr(&mut self, id: usize, key: &str, value: String) {
        if let Kind::Element { attrs, .. } = &mut self.nodes[id].kind {
            match attrs.iter_mut().find(|(k, _)| k == key) {
                Some(slot) => slot.1 = value,
                None => attrs.push((key.to_string(), value)),
            }
        }
    }

    pub fn parent(&self, id: usize) -> Option<usize> {
        self.nodes[id].parent
    }

    fn sibling(&self, id: usize, offset: isize) -> Option<usize> {
        let n = &self.nodes[id];
        let p = n.parent?;
        let idx = n.pos.checked_add_signed(offset)?;
        self.nodes[p].children.get(idx).copied()
    }

    pub fn prev(&self, id: usize) -> Option<usize> {
        self.sibling(id, -1)
    }

    pub fn next(&self, id: usize) -> Option<usize> {
        self.sibling(id, 1)
    }

    pub fn is_element_named(&self, id: usize, names: &[&str]) -> bool {
        self.name(id).is_some_and(|n| names.contains(&n))
    }

    /// Descendant elements in document order matching `pred`.
    pub fn find_all_by(&self, id: usize, pred: &dyn Fn(&Dom, usize) -> bool, out: &mut Vec<usize>) {
        let Some(&first) = self.children(id).first() else {
            return;
        };
        let mut node = first;
        loop {
            if matches!(self.nodes[node].kind, Kind::Element { .. }) {
                if pred(self, node) {
                    out.push(node);
                }
                if let Some(&first) = self.children(node).first() {
                    node = first;
                    continue;
                }
            }
            // Follow sibling/parent links in preorder, without retaining
            // a stack proportional to the width of the document.
            node = loop {
                if let Some(next) = self.next(node) {
                    break next;
                }
                let Some(parent) = self.parent(node) else {
                    return;
                };
                if parent == id {
                    return;
                }
                node = parent;
            };
        }
    }

    pub fn find_all(&self, id: usize, names: &[&str]) -> Vec<usize> {
        let mut out = Vec::new();
        self.find_all_by(id, &|d, c| d.is_element_named(c, names), &mut out);
        out
    }

    pub fn find(&self, id: usize, name: &str) -> Option<usize> {
        // Walk in document order without collecting matches or queuing siblings.
        let mut node = *self.children(id).first()?;
        loop {
            if let Some(tag) = self.name(node) {
                if tag == name {
                    return Some(node);
                }
                if let Some(&first) = self.children(node).first() {
                    node = first;
                    continue;
                }
            }
            // Climb to the next sibling, never leaving the requested subtree.
            node = loop {
                if let Some(next) = self.next(node) {
                    break next;
                }
                node = self.parent(node)?;
                if node == id {
                    return None;
                }
            };
        }
    }

    pub fn prev_element_sibling(&self, id: usize) -> Option<usize> {
        let n = &self.nodes[id];
        let p = n.parent?;
        self.nodes[p].children[..n.pos]
            .iter()
            .rev()
            .copied()
            .find(|&c| self.name(c).is_some())
    }

    pub fn has_ancestor(&self, id: usize, name: &str) -> bool {
        let mut cur = self.parent(id);
        while let Some(p) = cur {
            if self.name(p) == Some(name) {
                return true;
            }
            cur = self.parent(p);
        }
        false
    }

    /// `Tag.get_text()`: all descendant strings (comments excluded).
    pub fn get_text(&self, id: usize, sep: &str, strip: bool) -> String {
        let mut parts = Vec::new();
        let mut stack: Vec<usize> = self.nodes[id].children.iter().rev().copied().collect();
        while let Some(c) = stack.pop() {
            match &self.nodes[c].kind {
                Kind::Text(t) => {
                    let t = if strip {
                        crate::pystr::strip(t)
                    } else {
                        t.as_str()
                    };
                    if !strip || !t.is_empty() {
                        parts.push(t);
                    }
                }
                Kind::Comment(_) => {}
                Kind::Element { name, .. } => {
                    // strings inside these are Script/Stylesheet/... types,
                    // which get_text() leaves out
                    if !matches!(name.as_ref(), "script" | "style" | "template" | "rt" | "rp") {
                        stack.extend(self.nodes[c].children.iter().rev());
                    }
                }
            }
        }
        parts.join(sep)
    }

    /// `Tag.string`: the single string child, following single-child elements.
    pub fn string(&self, id: usize) -> Option<&str> {
        let children = &self.nodes[id].children;
        if children.len() != 1 {
            return None;
        }
        match &self.nodes[children[0]].kind {
            Kind::Text(t) | Kind::Comment(t) => Some(t),
            Kind::Element { .. } => self.string(children[0]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_match_stays_inside_subtree_and_follows_moves() {
        let mut dom = Dom::new("[document]");
        let section = dom.element(ROOT, "section", vec![]);
        let group = dom.element(section, "div", vec![]);
        let nested = dom.element(group, "p", vec![]);
        let sibling = dom.element(section, "p", vec![]);
        dom.element(ROOT, "footer", vec![]);

        assert_eq!(dom.find(section, "p"), Some(nested));
        assert_eq!(dom.find(section, "section"), None);
        assert_eq!(dom.find(section, "footer"), None);
        dom.insert_before(group, sibling);
        assert_eq!(dom.find(section, "p"), Some(sibling));
        dom.remove(group);
        assert_eq!(dom.find(group, "p"), Some(nested));
        assert_eq!(dom.find(section, "div"), None);
    }
}

#[cfg(test)]
mod allocation_tests {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    struct Probe;
    thread_local! {
        static TRAFFIC: Cell<Option<usize>> = const { Cell::new(None) };
    }
    fn count(bytes: usize) {
        let _ = TRAFFIC.try_with(|n| {
            if let Some(old) = n.get() {
                n.set(Some(old + bytes));
            }
        });
    }
    unsafe impl GlobalAlloc for Probe {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            count(layout.size());
            unsafe { System.alloc(layout) }
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            count(size);
            unsafe { System.realloc(ptr, layout, size) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }
    }
    #[global_allocator]
    static ALLOC: Probe = Probe;

    #[test]
    fn find_all_preserves_preorder_without_a_sibling_stack() {
        let mut dom = Dom::new("[document]");
        let subtree = dom.element(ROOT, "section", vec![]);
        let first = dom.element(subtree, "match", vec![]);
        let nested = dom.element(first, "match", vec![]);
        for _ in 0..8192 {
            dom.element(subtree, "other", vec![]);
        }
        dom.text(subtree, "plain text".into());
        let comment = dom.push(subtree, Kind::Comment("ignored".into()));
        dom.element(comment, "match", vec![]);
        let last = dom.element(subtree, "match", vec![]);
        let outside = dom.element(ROOT, "match", vec![]);
        // Existing contents are preserved; searches exclude the starting
        // node and skip all children of non-elements.
        let mut found = vec![outside];
        found.reserve(3);
        TRAFFIC.set(Some(0));
        dom.find_all_by(subtree, &|d, c| d.name(c) == Some("match"), &mut found);
        let bytes = TRAFFIC.replace(None).unwrap();
        assert_eq!(found, [outside, first, nested, last]);
        assert_eq!(dom.find_all(last, &["match"]), Vec::<usize>::new());
        println!("descendant traversal allocated {bytes} bytes");
        assert_eq!(bytes, 0);
    }
}
