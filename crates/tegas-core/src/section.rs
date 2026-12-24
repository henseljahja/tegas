//! The tagged sections of section 11 and the rules for their places (T1804).

use std::collections::HashSet;

use crate::ast::{Block, BlockKind, Heading};
use crate::diag::{pos, Sink};
use crate::names::TAGS;

pub(crate) struct Section<'a> {
    pub heading: &'a Heading,
    pub block: &'a Block,
    /// The blocks before the next heading.
    pub body: &'a [Block],
    pub parent: Option<usize>,
    /// The content of the section is checked by sections 12 and 13.
    pub ok: bool,
}

impl Section<'_> {
    pub fn tag(&self) -> Option<&str> {
        self.heading.tag.as_deref()
    }
}

fn right_argument(h: &Heading) -> bool {
    let trim = h.options.iter().filter(|o| *o == "trim").count();
    let options = if h.tag.as_deref() == Some("string") {
        h.options.len() == trim && trim <= 1
    } else {
        h.options.is_empty()
    };
    let argument = match (h.tag.as_deref(), h.argument.as_deref()) {
        (Some("values"), Some(a)) => {
            !matches!(a.split(':').next(), Some("quoted" | "null" | "empty"))
        }
        (Some("values"), None) => false,
        (Some("data"), a) => a.is_none_or(|a| !a.contains(':')),
        (_, a) => a.is_none(),
    };
    options && argument
}

pub(crate) fn read<'a>(blocks: &'a [Block], sink: &mut Sink) -> Vec<Section<'a>> {
    let mut sections: Vec<Section> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    // The parts of an operation that are there, and whether `{api}` is.
    let mut parts: HashSet<(usize, &str)> = HashSet::new();
    let mut api = false;
    // Whether each section, or one above it, has a tag.
    let mut tagged: Vec<bool> = Vec::new();
    for (i, block) in blocks.iter().enumerate() {
        let BlockKind::Heading(heading) = &block.kind else {
            continue;
        };
        while stack
            .last()
            .is_some_and(|&s| sections[s].heading.level >= heading.level)
        {
            stack.pop();
        }
        let parent = stack.last().copied();
        let inside = parent.is_some_and(|p| tagged[p]);
        let above = parent.and_then(|p| sections[p].tag());
        let right = match heading.tag.as_deref() {
            None => !inside,
            Some(tag) => {
                TAGS.contains(&tag)
                    && right_argument(heading)
                    && match tag {
                        "map" | "item" | "list" | "values" | "string" | "json" => {
                            matches!(above, Some("data" | "map" | "item"))
                        }
                        "reserved" => matches!(above, Some("record" | "enum")),
                        "parameters" | "request" | "responses" | "errors" => {
                            above == Some("operation")
                                && parent.is_some_and(|p| parts.insert((p, tag)))
                        }
                        "api" => !inside && !std::mem::replace(&mut api, true),
                        _ => !inside,
                    }
            }
        };
        if !right {
            sink.add(
                1804,
                pos(block.span.start.line, 1),
                "This heading has an unknown tag, or one at a wrong place, or none",
            );
        }
        let end = blocks[i + 1..]
            .iter()
            .position(|b| matches!(b.kind, BlockKind::Heading(_)) || b.is_broken_heading())
            .map_or(blocks.len(), |n| i + 1 + n);
        let ok = right && parent.is_none_or(|p| sections[p].ok);
        stack.push(sections.len());
        tagged.push(inside || heading.tag.is_some());
        sections.push(Section {
            heading,
            block,
            body: &blocks[i + 1..end],
            parent,
            ok,
        });
    }
    sections
}
