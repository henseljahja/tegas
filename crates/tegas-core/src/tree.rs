//! The document tree as JSON, as `spec/TREE.md` defines it.

use crate::ast::*;
use crate::diag::Span;
use crate::json::Json;
use crate::value::Value;

struct Node(Vec<(String, Json)>);

impl Node {
    fn new() -> Node {
        Node(Vec::new())
    }

    fn put(mut self, name: &str, value: Json) -> Node {
        self.0.push((name.to_string(), value));
        self
    }

    fn text(self, name: &str, value: &str) -> Node {
        self.put(name, Json::str(value))
    }

    fn some(self, name: &str, value: Option<&str>) -> Node {
        match value {
            Some(v) if !v.is_empty() => self.text(name, v),
            _ => self,
        }
    }

    fn list(self, name: &str, items: Vec<Json>) -> Node {
        if items.is_empty() {
            self
        } else {
            self.put(name, Json::Array(items))
        }
    }

    fn value(self, value: &Option<Value>) -> Node {
        match value {
            Some(v) => self.put("value", v.to_json()),
            None => self,
        }
    }

    fn at(self, span: Span, positions: bool) -> Json {
        let node = if positions {
            let numbers = [
                span.start.line,
                span.start.column,
                span.end.line,
                span.end.column,
            ];
            self.put(
                "pos",
                Json::Array(numbers.into_iter().map(Json::num).collect()),
            )
        } else {
            self
        };
        Json::Object(node.0)
    }
}

fn words(list: &[String]) -> Vec<Json> {
    list.iter().map(|w| Json::str(w.clone())).collect()
}

struct Writer {
    positions: bool,
}

impl Writer {
    fn inline(&self, content: &[Inline]) -> Vec<Json> {
        content
            .iter()
            .map(|n| {
                let node = Node::new();
                let node = match &n.kind {
                    InlineKind::Text(t) => node.text("kind", "text").text("text", t),
                    InlineKind::SoftBreak => node.text("kind", "softbreak"),
                    InlineKind::Code(t) => node.text("kind", "code").text("text", t),
                    InlineKind::Emphasis(c) => node
                        .text("kind", "emphasis")
                        .list("content", self.inline(c)),
                    InlineKind::Strong(c) => {
                        node.text("kind", "strong").list("content", self.inline(c))
                    }
                    InlineKind::Link { address, content } => node
                        .text("kind", "link")
                        .text("address", address)
                        .list("content", self.inline(content)),
                    InlineKind::Value(v) => node
                        .text("kind", "value")
                        .text("type", &v.type_name)
                        .some("argument", v.argument.as_deref())
                        .text("raw", &v.raw)
                        .value(&v.value),
                };
                node.at(n.span, self.positions)
            })
            .collect()
    }

    fn block(&self, b: &Block) -> Json {
        let node = Node::new();
        let node = match &b.kind {
            BlockKind::Heading(h) => node
                .text("kind", "heading")
                .put("level", Json::num(h.level))
                .some("key", Some(&h.key))
                .some("id", h.id.as_deref())
                .some("tag", h.tag.as_deref())
                .some("argument", h.argument.as_deref())
                .list("options", words(&h.options))
                .list("content", self.inline(&h.content))
                .list("path", words(h.path.as_deref().unwrap_or_default())),
            BlockKind::Paragraph(content) => node
                .text("kind", "paragraph")
                .list("content", self.inline(content)),
            BlockKind::ValueText { raw, span } => {
                let inner = Node::new()
                    .text("kind", "text")
                    .text("text", raw)
                    .at(*span, self.positions);
                node.text("kind", "paragraph").list("content", vec![inner])
            }
            BlockKind::Image { alt, path } => node
                .text("kind", "image")
                .text("alt", alt)
                .text("path", path),
            BlockKind::List { ordered, items } => {
                let items = items
                    .iter()
                    .map(|i| {
                        Node::new()
                            .list("blocks", i.blocks.iter().map(|b| self.block(b)).collect())
                            .at(i.span, self.positions)
                    })
                    .collect();
                node.text("kind", "list")
                    .put("ordered", Json::Bool(*ordered))
                    .list("items", items)
            }
            BlockKind::Code { language, text } => node
                .text("kind", "code")
                .some("language", Some(language))
                .some("text", Some(text)),
            BlockKind::Table(t) => {
                let columns = t.columns.iter().map(|c| self.column(c)).collect();
                let rows = t.rows.iter().map(|r| self.row(r)).collect();
                node.text("kind", "table")
                    .put("columns", Json::Array(columns))
                    .put("rows", Json::Array(rows))
            }
            BlockKind::Broken(text) => node.text("kind", "broken").text("text", text),
        };
        node.at(b.span, self.positions)
    }

    fn column(&self, c: &Column) -> Json {
        let options = [(c.list, "list"), (c.sum, "sum"), (c.optional, "optional")]
            .iter()
            .filter(|o| o.0)
            .map(|o| Json::str(o.1))
            .collect();
        let ty = c.ty.as_ref();
        Node::new()
            .some("name", Some(&c.name))
            .some("key", Some(&c.key))
            .some("type", ty.map(|t| t.name.as_str()))
            .some("argument", ty.and_then(|t| t.argument.as_deref()))
            .list("options", options)
            .at(c.span, self.positions)
    }

    fn row(&self, r: &Row) -> Json {
        let kind = match r.kind {
            RowKind::Data => "data",
            RowKind::Subtotal => "subtotal",
            RowKind::Total => "total",
        };
        let cells = r.cells.iter().map(|c| {
            let node = Node::new();
            let node = match &c.content {
                CellContent::Blank => node,
                CellContent::Rich(content) => node.list("content", self.inline(content)),
                CellContent::Value { raw, value, .. } => node.text("raw", raw).value(value),
                CellContent::List(items) => {
                    let inner = items
                        .iter()
                        .map(|i| Json::Object(Node::new().text("raw", &i.raw).value(&i.value).0))
                        .collect();
                    node.text("raw", &c.plain_text()).list("items", inner)
                }
                CellContent::Marker { label } => node.text("label", label),
            };
            node.at(c.span, self.positions)
        });
        Node::new()
            .text("kind", kind)
            .put("cells", Json::Array(cells.collect()))
            .at(r.span, self.positions)
    }
}

impl Document {
    /// The tree as JSON, with or without the `pos` members.
    pub fn to_json(&self, positions: bool) -> Json {
        let writer = Writer { positions };
        let front = self
            .front
            .iter()
            .map(|f| {
                Node::new()
                    .text("key", &f.key)
                    .text("raw", &f.raw)
                    .value(&f.value)
                    .at(f.span, positions)
            })
            .collect();
        let blocks = self.blocks.iter().map(|b| writer.block(b)).collect();
        let format = self.front_value("format").unwrap_or("1").to_string();
        Json::Object(
            Node::new()
                .put("tree", Json::num(1))
                .put(
                    "format",
                    Json::Number(if format == "1" { format } else { "1".into() }),
                )
                .list("front", front)
                .put("blocks", Json::Array(blocks))
                .0,
        )
    }
}
