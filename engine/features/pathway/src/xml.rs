//! A small mutable XML tree (ElementTree semantics) over roxmltree, which is read-only.
//! Elements live in an arena and are addressed by index, so glyph maps can hold them while the
//! tree is edited. Comments and processing instructions are dropped, as ElementTree does.

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub ns: String,
    pub name: String,
    /// (namespace, local name, value) in document order
    pub attrs: Vec<(String, String, String)>,
    pub kids: Vec<usize>,
    /// text before the first child, and after this element's end tag (ElementTree's text/tail)
    pub text: String,
    pub tail: String,
}

#[derive(Default)]
pub struct Doc {
    pub n: Vec<Node>,
}

pub const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

impl Doc {
    /// Parse `xml` into the arena; returns the root element.
    pub fn parse(&mut self, xml: &str) -> Result<usize, String> {
        let opt = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
        let d = roxmltree::Document::parse_with_options(xml, opt).map_err(|e| e.to_string())?;
        Ok(self.load(d.root_element()))
    }

    fn load(&mut self, el: roxmltree::Node) -> usize {
        let tag = el.tag_name();
        let attrs = el.attributes()
            .map(|a| (a.namespace().unwrap_or("").to_string(), a.name().to_string(), a.value().to_string()))
            .collect();
        let id = self.n.len();
        self.n.push(Node { ns: tag.namespace().unwrap_or("").into(), name: tag.name().into(), attrs, ..Default::default() });
        let mut last: Option<usize> = None;
        for c in el.children() {
            if c.is_element() {
                let k = self.load(c);
                self.n[id].kids.push(k);
                last = Some(k);
            } else if c.is_text() {
                let t = c.text().unwrap_or("");
                match last { Some(k) => self.n[k].tail.push_str(t), None => self.n[id].text.push_str(t) }
            }
        }
        id
    }

    pub fn name(&self, el: usize) -> &str { &self.n[el].name }

    /// First attribute with local name `key`, in any namespace (pathway_layout.attr).
    pub fn attr(&self, el: usize, key: &str) -> Option<&str> {
        self.n[el].attrs.iter().find(|a| a.1 == key).map(|a| a.2.as_str())
    }
    pub fn attr_opt(&self, el: Option<usize>, key: &str) -> Option<&str> { el.and_then(|e| self.attr(e, key)) }

    /// Attribute without a namespace (ElementTree `el.get(key)`).
    pub fn get(&self, el: usize, key: &str) -> Option<&str> {
        self.n[el].attrs.iter().find(|a| a.0.is_empty() && a.1 == key).map(|a| a.2.as_str())
    }

    pub fn set(&mut self, el: usize, ns: &str, key: &str, value: impl Into<String>) {
        let value = value.into();
        let attrs = &mut self.n[el].attrs;
        match attrs.iter_mut().find(|a| a.0 == ns && a.1 == key) {
            Some(a) => a.2 = value,
            None => attrs.push((ns.into(), key.into(), value)),
        }
    }

    pub fn unset(&mut self, el: usize, ns: &str, key: &str) { self.n[el].attrs.retain(|a| !(a.0 == ns && a.1 == key)); }

    pub fn child(&self, el: usize, key: &str) -> Option<usize> {
        self.n[el].kids.iter().copied().find(|&k| self.n[k].name == key)
    }
    pub fn child_opt(&self, el: Option<usize>, key: &str) -> Option<usize> { el.and_then(|e| self.child(e, key)) }

    /// Children of the `key` container of `el` (pathway_layout.items).
    pub fn items(&self, el: Option<usize>, key: &str) -> Vec<usize> {
        self.child_opt(el, key).map(|c| self.n[c].kids.clone()).unwrap_or_default()
    }

    /// `el` and all its descendants, depth first.
    pub fn iter(&self, el: usize) -> Vec<usize> {
        fn walk(d: &Doc, el: usize, out: &mut Vec<usize>) {
            out.push(el);
            for &k in &d.n[el].kids { walk(d, k, out) }
        }
        let mut out = vec![];
        walk(self, el, &mut out);
        out
    }

    pub fn new_el(&mut self, ns: &str, name: &str) -> usize {
        self.n.push(Node { ns: ns.into(), name: name.into(), ..Default::default() });
        self.n.len() - 1
    }

    /// ET.SubElement with every attribute in `ns` (pathway_layout._element).
    pub fn add(&mut self, parent: usize, ns: &str, name: &str, attrs: &[(&str, String)]) -> usize {
        let el = self.new_el(ns, name);
        for (k, v) in attrs { self.set(el, ns, k, v.clone()); }
        self.n[parent].kids.push(el);
        el
    }

    pub fn remove(&mut self, parent: usize, kid: usize) {
        if let Some(i) = self.n[parent].kids.iter().position(|&k| k == kid) { self.n[parent].kids.remove(i); }
    }

    /// ElementTree.tostring: the core namespace of `el` stays the default one.
    pub fn to_string(&self, el: usize) -> String {
        let mut nss: Vec<String> = Vec::new();
        for e in self.iter(el) {
            let n = &self.n[e];
            for ns in std::iter::once(&n.ns).chain(n.attrs.iter().map(|a| &a.0)) {
                if !ns.is_empty() && ns != XML_NS && !nss.contains(ns) { nss.push(ns.clone()); }
            }
        }
        let prefixes: Vec<(String, String)> = nss.iter().enumerate().map(|(i, ns)| {
            let known = match ns.as_str() {
                crate::layout::LAYOUT => "layout", crate::layout::RENDER => "render", crate::layout::XSI => "xsi",
                "http://www.w3.org/1998/Math/MathML" => "math", "http://www.w3.org/1999/02/22-rdf-syntax-ns#" => "rdf",
                _ => "",
            };
            (ns.clone(), if known.is_empty() { format!("ns{i}") } else { known.into() })
        }).collect();
        let mut out = String::new();
        self.write(el, &self.n[el].ns, &prefixes, true, &mut out);
        out
    }

    fn write(&self, el: usize, default: &str, pre: &[(String, String)], top: bool, out: &mut String) {
        let n = &self.n[el];
        let prefix = |ns: &str| pre.iter().find(|p| p.0 == ns).map(|p| p.1.as_str()).unwrap_or("");
        let qname = if n.ns == default { n.name.clone() } else if n.ns.is_empty() { n.name.clone() } else { format!("{}:{}", prefix(&n.ns), n.name) };
        out.push('<');
        out.push_str(&qname);
        let mut inner = default;
        if top {
            if !n.ns.is_empty() { out.push_str(&format!(" xmlns=\"{}\"", esc(&n.ns, true))); }
            for (ns, p) in pre { out.push_str(&format!(" xmlns:{p}=\"{}\"", esc(ns, true))); }
        } else if n.ns.is_empty() && !default.is_empty() {
            out.push_str(" xmlns=\"\"");
            inner = "";
        }
        for (ns, k, v) in &n.attrs {
            let p = if ns.is_empty() { String::new() } else if ns == XML_NS { "xml:".into() } else { format!("{}:", prefix(ns)) };
            out.push_str(&format!(" {p}{k}=\"{}\"", esc(v, true)));
        }
        if n.kids.is_empty() && n.text.is_empty() {
            out.push_str(" />");
        } else {
            out.push('>');
            out.push_str(&esc(&n.text, false));
            for &k in &n.kids { self.write(k, inner, pre, false, out); }
            out.push_str(&format!("</{qname}>"));
        }
        if !top { out.push_str(&esc(&n.tail, false)); }
    }
}

fn esc(s: &str, attr: bool) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' if attr => o.push_str("&quot;"),
            '\n' if attr => o.push_str("&#10;"),
            _ => o.push(c),
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_keeps_namespaces_and_text() {
        let src = r#"<a xmlns="urn:a" xmlns:b="urn:b" b:x="1"><b:c>t&amp;<d/>tail</b:c><e xmlns="">z</e></a>"#;
        let mut d = Doc::default();
        let r = d.parse(src).unwrap();
        let out = d.to_string(r);
        let mut d2 = Doc::default();
        let r2 = d2.parse(&out).unwrap();
        assert_eq!(d2.to_string(r2), out);
        let c = d2.n[r2].kids[0];
        assert_eq!((d2.n[c].ns.as_str(), d2.n[c].text.as_str()), ("urn:b", "t&"));
        assert_eq!(d2.n[d2.n[c].kids[0]].tail, "tail");
        assert_eq!(d2.n[d2.n[r2].kids[1]].ns, "");
        assert_eq!(d2.attr(r2, "x"), Some("1"));
    }
}
