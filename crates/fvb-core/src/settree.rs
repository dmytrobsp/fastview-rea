//! The in-house XML settings tree: an element has a tag,
//! attributes kept in a map ordered by name and ordered children. The same
//! tree is used by the per-record
//! settings file (`.set`, see [`crate::recset`]).

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::BTreeMap;

/// One element.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Node {
    pub tag: String,
    pub attrs: BTreeMap<String, String>,
    pub children: Vec<Node>,
}

impl Node {
    pub fn new(tag: &str) -> Node {
        Node { tag: tag.into(), ..Default::default() }
    }

    pub fn set(&mut self, k: &str, v: &str) {
        self.attrs.insert(k.into(), v.into());
    }

    /// The attribute, or `default` when absent.
    pub fn get(&self, k: &str, default: &str) -> String {
        self.attrs.get(k).cloned().unwrap_or_else(|| default.into())
    }

    /// The first child with this tag.
    pub fn child(&self, tag: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.tag == tag)
    }

    /// The first child with this tag, appended when missing.
    pub fn child_mut(&mut self, tag: &str) -> &mut Node {
        let i = match self.children.iter().position(|c| c.tag == tag) {
            Some(i) => i,
            None => {
                self.children.push(Node::new(tag));
                self.children.len() - 1
            }
        };
        &mut self.children[i]
    }

    /// `<tag a="v" …/>` or `>` + children one tab deeper +
    /// `</tag>`; `& " < >` escaped in values; `\n` line ends.
    pub fn write(&self, indent: &str, out: &mut String) {
        out.push_str(indent);
        out.push('<');
        out.push_str(&self.tag);
        for (k, v) in &self.attrs {
            let v = v.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;");
            out.push_str(&format!(" {k}=\"{v}\""));
        }
        if self.children.is_empty() {
            out.push_str("/>\n");
            return;
        }
        out.push_str(">\n");
        let deeper = format!("{indent}\t");
        for c in &self.children {
            c.write(&deeper, out);
        }
        out.push_str(&format!("{indent}</{}>\n", self.tag));
    }

    /// The document text: the declaration, then the root element.
    pub fn to_document(&self) -> String {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-16\"?>\n");
        self.write("", &mut out);
        out
    }

    /// The document as the file is written ([`utf16le_crlf`]).
    pub fn to_file_bytes(&self) -> Vec<u8> {
        utf16le_crlf(&self.to_document())
    }

    /// Parse a document's root element (the declaration and
    /// comments skipped; attribute values in double quotes).
    pub fn parse(xml: &str) -> Result<Node, String> {
        fn from_start(e: &BytesStart) -> Result<Node, String> {
            let mut n = Node::new(std::str::from_utf8(e.name().as_ref()).map_err(|e| e.to_string())?);
            for a in e.attributes() {
                let a = a.map_err(|e| e.to_string())?;
                let k = std::str::from_utf8(a.key.as_ref()).map_err(|e| e.to_string())?.to_string();
                let raw = std::str::from_utf8(&a.value).map_err(|e| e.to_string())?;
                n.attrs.insert(k, one_cr(&unescape(raw)));
            }
            Ok(n)
        }
        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(true);
        let mut stack = vec![Node::default()];
        loop {
            match reader.read_event().map_err(|e| e.to_string())? {
                Event::Eof => break,
                Event::Start(e) => stack.push(from_start(&e)?),
                Event::Empty(e) => {
                    let n = from_start(&e)?;
                    stack.last_mut().expect("document node").children.push(n);
                }
                Event::End(_) if stack.len() > 1 => {
                    let n = stack.pop().expect("open element");
                    stack.last_mut().expect("parent").children.push(n);
                }
                _ => {}
            }
        }
        while stack.len() > 1 {
            let n = stack.pop().expect("open element");
            stack.last_mut().expect("parent").children.push(n);
        }
        stack.pop().and_then(|d| d.children.into_iter().next()).ok_or_else(|| "empty document".into())
    }

    /// Parse a file's bytes (UTF-16 with BOM or UTF-8).
    pub fn from_file_bytes(bytes: &[u8]) -> Result<Node, String> {
        Node::parse(&crate::decode_fvb(bytes))
    }
}

/// Attribute values are unescaped by four replacements in this order,
/// so `&amp;lt;` comes out as `<`.
pub fn unescape(v: &str) -> String {
    v.replace("&amp;", "&").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">")
}

/// Every line end of `text` with one CR at most: the CRs before a `\n` but the last one go. A text read with its CR LF
/// and written through [`utf16le_crlf`] used to gain a CR at every line end each time (#540); this gives such a text
/// back. A bare `\n` stays bare, a CR that is not part of a line end stays.
pub fn one_cr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        match line.strip_suffix("\r\n") {
            Some(body) => {
                out.push_str(body.trim_end_matches('\r'));
                out.push_str("\r\n");
            }
            None => out.push_str(line),
        }
    }
    out
}

/// A wide text file as `_wfopen(…, "w, ccs=UTF-16LE")` writes
/// it: a BOM, then UTF-16LE with every `\n` written as CR LF; a line end that has its CR gets no second one.
pub fn utf16le_crlf(text: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    for u in one_cr(&text.replace('\n', "\r\n")).encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}
