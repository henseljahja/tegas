//! Reading what a Word file shows.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use roxmltree::Node;

use crate::embed::hash;
use crate::ink::{self, Rgb};
use crate::limits::{self, note, MAX_GRID, MAX_IMAGE_BYTES, MAX_TEXT_BYTES};
use crate::omml;
use crate::xml::{self, attr, child, children, Rel};
use crate::zip::Package;
use crate::OfficeError;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub struck: bool,
    pub hidden: bool,
    pub link: Option<Rc<str>>,
    /// The text is a formula in the maths subset; true for one on its own line.
    pub math: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Title,
    Heading(usize),
    Text,
    Bullet(usize),
    Number(usize, u32),
    Continue(usize),
    Code,
}

#[derive(Debug, Default)]
pub(crate) struct Cell {
    pub runs: Vec<Run>,
    pub merged: bool,
}

#[derive(Debug)]
pub(crate) enum Block {
    Paragraph(Kind, Vec<Run>),
    Table {
        rows: Vec<Vec<Cell>>,
        header: bool,
        /// The table of front matter fields that export writes.
        fields: bool,
    },
    Image {
        alt: String,
        sha: String,
        kind: &'static str,
        bytes: Vec<u8>,
    },
    /// Only from Markdown: a code block with its language.
    Code {
        language: String,
        text: String,
    },
    /// Only from Markdown: a picture that stays where it is.
    Picture {
        alt: String,
        path: String,
    },
}

#[derive(Debug, Default)]
pub(crate) struct Docx {
    pub lang: Option<String>,
    pub blocks: Vec<Block>,
    /// Text outside the body: headers, footers, notes and comments.
    pub around: Vec<(&'static str, String)>,
    /// Things that have no place in a draft. They also count as content when
    /// a source is compared.
    pub odd: Vec<String>,
    /// Things that were changed and need a look, said as they are.
    pub checks: Vec<String>,
}

/// What is set for the look of text. A closer setting wins.
#[derive(Clone, Copy, Default)]
struct Props {
    vanish: Option<bool>,
    strike: Option<bool>,
    double_strike: Option<bool>,
    /// `Some(None)` is the automatic colour.
    colour: Option<Option<Rgb>>,
    /// Half points.
    size: Option<u32>,
    highlight: Option<Option<Rgb>>,
    run_fill: Option<Option<Rgb>>,
    /// The fill of the paragraph, or else of the table cell.
    fill: Option<Option<Rgb>>,
}

impl Props {
    fn over(self, base: Props) -> Props {
        Props {
            vanish: self.vanish.or(base.vanish),
            strike: self.strike.or(base.strike),
            double_strike: self.double_strike.or(base.double_strike),
            colour: self.colour.or(base.colour),
            size: self.size.or(base.size),
            highlight: self.highlight.or(base.highlight),
            run_fill: self.run_fill.or(base.run_fill),
            fill: self.fill.or(base.fill),
        }
    }

    /// Hidden, tiny, or in the colour of what is behind it.
    fn unseen(&self) -> bool {
        let behind = self
            .highlight
            .flatten()
            .or(self.run_fill.flatten())
            .or(self.fill.flatten())
            .unwrap_or(ink::WHITE);
        self.vanish == Some(true)
            || self.size.is_some_and(|s| s < 8)
            || self.colour.flatten().is_some_and(|c| ink::alike(c, behind))
    }

    fn struck(&self) -> bool {
        self.strike == Some(true) || self.double_strike == Some(true)
    }
}

/// The colour that a `color` or `shd` element names. A theme colour wins over
/// the written one, as in Word.
fn colour(
    node: Node,
    plain: &str,
    theme: [&str; 3],
    colours: &HashMap<String, Rgb>,
) -> Option<Rgb> {
    let [name, tint, shade] = theme;
    let named = attr(node, name).and_then(|n| {
        let key = match n {
            "dark1" | "text1" => "dk1",
            "light1" | "background1" => "lt1",
            "dark2" | "text2" => "dk2",
            "light2" | "background2" => "lt2",
            "hyperlink" => "hlink",
            "followedHyperlink" => "folHlink",
            other => other,
        };
        colours.get(key).copied()
    });
    let Some(found) = named else {
        return attr(node, plain).and_then(ink::rgb);
    };
    let part = |name: &str| attr(node, name).and_then(|v| u8::from_str_radix(v, 16).ok());
    let found = match part(tint) {
        Some(t) => ink::tint(found, (255 - i32::from(t)) * 1000 / 255),
        None => found,
    };
    Some(match part(shade) {
        Some(s) => ink::tint(found, (i32::from(s) - 255) * 1000 / 255),
        None => found,
    })
}

fn shading(properties: Option<Node>, colours: &HashMap<String, Rgb>) -> Option<Option<Rgb>> {
    let node = child(properties?, "shd")?;
    Some(if attr(node, "val") == Some("solid") {
        let theme = ["themeColor", "themeTint", "themeShade"];
        colour(node, "color", theme, colours)
    } else {
        let theme = ["themeFill", "themeFillTint", "themeFillShade"];
        colour(node, "fill", theme, colours)
    })
}

fn highlight(name: &str) -> Option<Rgb> {
    let code = match name {
        "black" => "000000",
        "white" => "FFFFFF",
        "blue" => "0000FF",
        "cyan" => "00FFFF",
        "green" => "00FF00",
        "magenta" => "FF00FF",
        "red" => "FF0000",
        "yellow" => "FFFF00",
        "darkBlue" => "000080",
        "darkCyan" => "008080",
        "darkGreen" => "008000",
        "darkMagenta" => "800080",
        "darkRed" => "800000",
        "darkYellow" => "808000",
        "darkGray" => "808080",
        "lightGray" => "C0C0C0",
        _ => return None,
    };
    ink::rgb(code)
}

/// The settings of an `rPr` element.
fn text_props(properties: Option<Node>, colours: &HashMap<String, Rgb>) -> Props {
    let theme = ["themeColor", "themeTint", "themeShade"];
    let narrow = value(properties, "w")
        .and_then(|s| s.parse::<u32>().ok())
        .is_some_and(|s| s < 10);
    Props {
        vanish: on(properties, "vanish").or(narrow.then_some(true)),
        strike: on(properties, "strike"),
        double_strike: on(properties, "dstrike"),
        colour: properties
            .and_then(|p| child(p, "color"))
            .map(|c| colour(c, "val", theme, colours)),
        size: value(properties, "sz").and_then(|s| s.parse().ok()),
        highlight: value(properties, "highlight").map(highlight),
        run_fill: shading(properties, colours),
        fill: None,
    }
}

#[derive(Clone, Copy, Default)]
struct Style {
    kind: Option<Kind>,
    code: bool,
    props: Props,
    /// A table style that changes the text of some cells.
    conditional: bool,
}

#[derive(Default)]
struct Styles {
    named: HashMap<String, Style>,
    /// The settings of every run that says nothing else.
    base: Props,
    paragraph: Style,
    character: Style,
    table: Style,
}

impl Styles {
    fn get(&self, id: Option<&str>, or: Style) -> Style {
        id.and_then(|i| self.named.get(i)).copied().unwrap_or(or)
    }
}

struct Reader<'p> {
    package: &'p Package,
    rels: BTreeMap<String, Rel>,
    styles: Styles,
    colours: HashMap<String, Rgb>,
    /// Link targets by relationship id.
    links: HashMap<String, Rc<str>>,
    /// What the table and the cell around the paragraph set.
    outer: Props,
    /// What the paragraph sets for its runs.
    inner: Props,
    /// Reading a header or footer, where page numbers are computed.
    margin: bool,
    /// What the file grows into, so that it can be limited.
    link_bytes: usize,
    image_bytes: usize,
    grid: usize,
    too_much: Option<&'static str>,
    lists: HashMap<(String, usize), Level>,
    /// The next number, by shared list definition and level.
    counters: HashMap<(String, usize), u32>,
    /// The lists that have been used, by list and level.
    started: HashSet<(String, usize)>,
    bookmarks: HashMap<String, Rc<str>>,
    /// The header, footer and note texts already listed.
    seen: HashSet<(&'static str, String)>,
    out: Docx,
}

/// A switch such as `<w:b/>`, which `w:val="0"` turns off.
fn on(properties: Option<Node>, name: &str) -> Option<bool> {
    let node = child(properties?, name)?;
    Some(!matches!(attr(node, "val"), Some("0" | "false" | "none")))
}

fn value<'a>(properties: Option<Node<'a, '_>>, name: &str) -> Option<&'a str> {
    attr(child(properties?, name)?, "val")
}

fn monospace(font: &str) -> bool {
    let font = font.to_ascii_lowercase();
    ["mono", "courier", "consolas", "menlo"]
        .iter()
        .any(|m| font.contains(m))
}

fn read_styles(bytes: &[u8], colours: &HashMap<String, Rgb>) -> Result<Styles, OfficeError> {
    let doc = xml::parse(bytes)?;
    let root = doc.root_element();
    let defaults = child(root, "docDefaults");
    let default_of = |outer: &str, inner: &str| {
        defaults
            .and_then(|d| child(d, outer))
            .and_then(|d| child(d, inner))
    };
    let mut out = Styles {
        base: Props {
            fill: shading(default_of("pPrDefault", "pPr"), colours),
            ..text_props(default_of("rPrDefault", "rPr"), colours)
        },
        ..Styles::default()
    };
    let mut raw: HashMap<&str, (Style, Option<&str>)> = HashMap::new();
    let mut default_ids = Vec::new();
    for node in children(root, "style") {
        let Some(id) = attr(node, "styleId") else {
            continue;
        };
        let name = value(Some(node), "name").unwrap_or(id).to_ascii_lowercase();
        let number = |prefix: &str| {
            name.strip_prefix(prefix)
                .map(str::trim)
                .and_then(|n| {
                    if n.is_empty() {
                        Some(1)
                    } else {
                        n.parse().ok()
                    }
                })
                .map(|n: usize| n.min(9))
        };
        let kind = if name == "title" {
            Some(Kind::Title)
        } else if let Some(n) = number("heading ") {
            Some(Kind::Heading(n))
        } else if let Some(n) = number("list continue") {
            Some(Kind::Continue(n))
        } else if name.contains("code") || name.contains("preformatted") {
            Some(Kind::Code)
        } else {
            None
        };
        let cell_fill = shading(child(node, "tcPr"), colours);
        let style = Style {
            kind,
            code: value(Some(node), "name").is_some_and(|n| n == "Code Char"),
            props: Props {
                fill: shading(child(node, "pPr"), colours).or(cell_fill),
                ..text_props(child(node, "rPr"), colours)
            },
            conditional: children(node, "tblStylePr").any(|p| {
                child(p, "rPr").is_some_and(|r| {
                    ["vanish", "color", "sz"]
                        .iter()
                        .any(|n| child(r, n).is_some())
                })
            }),
        };
        if matches!(attr(node, "default"), Some("1" | "true" | "on")) {
            default_ids.push((attr(node, "type"), id));
        }
        raw.insert(id, (style, value(Some(node), "basedOn")));
    }
    for (id, (style, parent)) in &raw {
        let mut style = *style;
        let mut next = *parent;
        // A limit, because styles can point at each other.
        for _ in 0..16 {
            let Some((up, above)) = next.and_then(|p| raw.get(p)) else {
                break;
            };
            style.props = style.props.over(up.props);
            style.kind = style.kind.or(up.kind);
            style.conditional |= up.conditional;
            next = *above;
        }
        out.named.insert(id.to_string(), style);
    }
    for (kind, id) in default_ids {
        let style = out.named.get(id).copied().unwrap_or_default();
        match kind {
            Some("paragraph") => out.paragraph = style,
            Some("character") => out.character = style,
            Some("table") => out.table = style,
            _ => {}
        }
    }
    Ok(out)
}

/// A list marker that could be read as part of the text.
fn wordy(level: Node) -> bool {
    let Some(text) = value(Some(level), "lvlText") else {
        return false;
    };
    let mut rest = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            chars.next();
        } else {
            rest.push(c);
        }
    }
    // `o` is the usual second bullet.
    rest != "o" && (rest.chars().count() > 2 || rest.chars().any(char::is_alphanumeric))
}

fn read_lists(bytes: &[u8]) -> Result<HashMap<(String, usize), Level>, OfficeError> {
    let doc = xml::parse(bytes)?;
    let level = |node: Node| {
        attr(node, "ilvl")
            .and_then(|l| l.parse::<usize>().ok())
            .filter(|&l| l < 9)
    };
    let mut kinds = HashMap::new();
    for list in children(doc.root_element(), "abstractNum") {
        for lvl in children(list, "lvl") {
            if let (Some(id), Some(l)) = (attr(list, "abstractNumId"), level(lvl)) {
                let bullet = value(Some(lvl), "numFmt") == Some("bullet");
                let start = value(Some(lvl), "start")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(1);
                let marker = wordy(lvl).then(|| value(Some(lvl), "lvlText").unwrap_or(""));
                kinds.insert((id, l), (bullet, start, marker));
            }
        }
    }
    let mut out = HashMap::new();
    for num in children(doc.root_element(), "num") {
        let (Some(id), Some(list)) = (attr(num, "numId"), value(Some(num), "abstractNumId")) else {
            continue;
        };
        for l in 0..9 {
            if let Some(&(bullet, start, marker)) = kinds.get(&(list, l)) {
                let level = Level {
                    shared: list.to_string(),
                    bullet,
                    start,
                    again: None,
                    marker: marker.map(|m| m.chars().take(100).collect::<String>().into()),
                };
                out.insert((id.to_string(), l), level);
            }
        }
        for change in children(num, "lvlOverride") {
            if let (Some(l), Some(lvl)) = (level(change), child(change, "lvl")) {
                if let Some(entry) = out.get_mut(&(id.to_string(), l)).filter(|_| wordy(lvl)) {
                    let text = value(Some(lvl), "lvlText").unwrap_or("");
                    entry.marker = Some(text.chars().take(100).collect::<String>().into());
                }
            }
            let start = value(Some(change), "startOverride").and_then(|s| s.parse().ok());
            if let (Some(l), Some(start)) = (level(change), start) {
                if let Some(entry) = out.get_mut(&(id.to_string(), l)) {
                    entry.again = Some(start);
                }
            }
        }
    }
    Ok(out)
}

/// One level of one list.
#[derive(Clone)]
struct Level {
    /// The definition that lists share. They count on together.
    shared: String,
    bullet: bool,
    start: u32,
    /// The number this list starts again at.
    again: Option<u32>,
    /// Marker text with words or digits in it.
    marker: Option<Rc<str>>,
}

#[derive(Default)]
struct Field {
    instruction: String,
    separated: bool,
    /// The result is a page number that the program computes.
    skipped: bool,
}

/// The most fields inside each other.
const MAX_FIELDS: usize = 32;

#[derive(Default)]
struct Paragraph {
    runs: Vec<Run>,
    images: Vec<Block>,
    /// The open fields.
    field: Vec<Field>,
    /// The open fields whose result is skipped.
    skipping: usize,
    /// Bytes of the links of the runs.
    link_bytes: usize,
}

impl Paragraph {
    fn push(&mut self, run: Run) {
        if run.text.is_empty() || self.skipping > 0 {
            return;
        }
        if let Some(last) = self.runs.last_mut() {
            // Compared without copying the text, which grows.
            let same = last.math.is_none()
                && run.math.is_none()
                && last.bold == run.bold
                && last.italic == run.italic
                && last.code == run.code
                && last.struck == run.struck
                && last.hidden == run.hidden
                && last.link == run.link;
            if same {
                last.text.push_str(&run.text);
                return;
            }
        }
        self.link_bytes += run.link.as_ref().map_or(0, |l| l.len());
        self.runs.push(run);
    }
}

/// A field that only shows a page number. A switch could make it show words.
fn page_field(instruction: &str) -> bool {
    let mut words = instruction.split_whitespace();
    let name = words.next().unwrap_or("").to_ascii_uppercase();
    if !matches!(name.as_str(), "PAGE" | "NUMPAGES" | "SECTIONPAGES") {
        return false;
    }
    while let Some(word) = words.next() {
        let format = words.next().unwrap_or("").to_ascii_lowercase();
        if word != "\\*" || !matches!(format.as_str(), "arabic" | "mergeformat" | "roman") {
            return false;
        }
    }
    true
}

fn link_targets(rels: &BTreeMap<String, Rel>) -> HashMap<String, Rc<str>> {
    rels.iter()
        .filter(|r| r.1.kind == "hyperlink")
        .map(|r| (r.0.clone(), r.1.target.as_str().into()))
        .collect()
}

impl Reader<'_> {
    fn odd(&mut self, what: impl AsRef<str>) {
        note(&mut self.out.odd, what.as_ref());
    }

    fn odd_field(&mut self, instruction: &str) {
        let short: String = instruction.trim().chars().take(200).collect();
        self.odd(format!("field: {short}"));
    }

    /// A field whose result is not a page number in a header or footer is
    /// content that the program computes or keeps.
    fn computed(&self, instruction: &str) -> bool {
        !(self.margin && page_field(instruction))
    }

    fn inline(&mut self, node: Node, paragraph: &mut Paragraph, base: &Run) {
        for node in node.children().filter(Node::is_element) {
            match node.tag_name().name() {
                "r" => self.run(node, paragraph, base),
                "hyperlink" => {
                    if let Some(tip) = attr(node, "tooltip").filter(|t| !t.is_empty()) {
                        self.odd(format!("the title of a link: {tip}"));
                    }
                    let link: Option<Rc<str>> = match (attr(node, "id"), attr(node, "anchor")) {
                        (Some(id), anchor) => {
                            if let Some(anchor) = anchor {
                                self.odd(format!("the place inside a linked page: {anchor}"));
                            }
                            let found = self.links.get(id).cloned();
                            if found.is_none() {
                                self.odd("a link whose address is missing");
                            }
                            found
                        }
                        (None, Some(anchor)) => Some(
                            self.bookmarks
                                .get(anchor)
                                .cloned()
                                .unwrap_or_else(|| format!("#{anchor}").into()),
                        ),
                        _ => None,
                    };
                    let base = Run {
                        link,
                        ..base.clone()
                    };
                    self.inline(node, paragraph, &base);
                }
                "fldSimple" => {
                    let instruction = attr(node, "instr").unwrap_or("");
                    if self.computed(instruction) {
                        self.odd_field(instruction);
                        self.inline(node, paragraph, base);
                    }
                }
                "del" | "moveFrom" => {
                    self.odd("tracked change: removed text");
                    self.inline(node, paragraph, base);
                }
                "ins" | "moveTo" => {
                    self.odd("tracked change: added text");
                    self.inline(node, paragraph, base);
                }
                "oMath" => self.formula(node, false, paragraph, base),
                "oMathPara" => {
                    for part in node.children().filter(Node::is_element) {
                        match part.tag_name().name() {
                            "oMath" => self.formula(part, true, paragraph, base),
                            "oMathParaPr" => {}
                            name => self.odd(format!("unknown content in a formula: {name}")),
                        }
                    }
                }
                "AlternateContent" => {
                    self.odd("alternate content");
                    self.inline(node, paragraph, base);
                }
                "bdo" | "dir" => {
                    self.odd("text direction override");
                    self.inline(node, paragraph, base);
                }
                "smartTag" | "sdt" | "sdtContent" | "customXml" => {
                    self.inline(node, paragraph, base);
                }
                // Only reached below content that is not known, such as a shape.
                "hlinkClick" | "hlinkHover" => self.picture_links(node, None),
                "pPr" | "rPr" | "sdtPr" | "sdtEndPr" | "smartTagPr" | "customXmlPr" | "fldData"
                | "bookmarkStart" | "bookmarkEnd" | "proofErr" | "permStart" | "permEnd"
                | "commentRangeStart" | "commentRangeEnd" => {}
                name if name.contains("Range") => {}
                name => {
                    self.odd(format!("unknown content in a paragraph: {name}"));
                    self.inline(node, paragraph, base);
                }
            }
        }
    }

    /// One `m:oMath`. Anything in it that the subset cannot say is reported.
    fn formula(&mut self, node: Node, block: bool, paragraph: &mut Paragraph, base: &Run) {
        let text = || -> String {
            node.descendants()
                .filter(|n| n.tag_name().name() == "t")
                .filter_map(|n| n.text())
                .take(100)
                .collect()
        };
        // The look of the runs inside can hide or strike a part of it.
        let (mut hidden, mut struck) = (false, false);
        let word_look =
            |n: &Node| n.tag_name().name() == "rPr" && n.tag_name().namespace() != Some(omml::NS);
        for part in node.descendants().filter(Node::is_element) {
            let maths_run =
                part.tag_name().name() == "r" && !part.children().any(|c| word_look(&c));
            let properties = if word_look(&part) {
                Some(part)
            } else if maths_run {
                // The style of the paragraph still applies.
                None
            } else {
                continue;
            };
            let (shown, _) = self.look(properties);
            hidden |= shown.unseen();
            struck |= shown.struck();
        }
        match omml::read(node, block) {
            Ok(latex) => paragraph.push(Run {
                text: latex,
                math: Some(block),
                hidden,
                struck,
                link: base.link.clone(),
                ..Run::default()
            }),
            Err(why) => self.odd(format!("formula: {} ({why})", text())),
        }
    }

    /// How a run with these properties is seen, with its character style, and
    /// whether that style marks code.
    fn look(&mut self, properties: Option<Node>) -> (Props, bool) {
        let style = self
            .styles
            .get(value(properties, "rStyle"), self.styles.character);
        let code = style.code;
        let shown = text_props(properties, &self.colours)
            .over(style.props)
            .over(self.inner);
        if properties
            .is_some_and(|p| child(p, "textFill").is_some() || child(p, "textOutline").is_some())
        {
            self.odd("text effect that can change its colour");
        }
        (shown, code)
    }

    fn run(&mut self, node: Node, paragraph: &mut Paragraph, base: &Run) {
        let properties = child(node, "rPr");
        let font = properties
            .and_then(|p| child(p, "rFonts"))
            .and_then(|f| attr(f, "ascii"));
        let (shown, code) = self.look(properties);
        let look = Run {
            text: String::new(),
            bold: base.bold || on(properties, "b").unwrap_or(false),
            italic: base.italic || on(properties, "i").unwrap_or(false),
            code: base.code || code || font.is_some_and(monospace),
            struck: shown.struck(),
            hidden: shown.unseen(),
            link: base.link.clone(),
            math: None,
        };
        let text = |t: &str| Run {
            text: t.to_string(),
            ..look.clone()
        };
        for part in node.children().filter(Node::is_element) {
            match part.tag_name().name() {
                "t" | "delText" => paragraph.push(text(part.text().unwrap_or(""))),
                "tab" | "ptab" => paragraph.push(text("\t")),
                "br" | "cr" => {
                    if matches!(attr(part, "type"), None | Some("textWrapping")) {
                        paragraph.push(text("\n"));
                    }
                }
                "noBreakHyphen" => paragraph.push(text("-")),
                "sym" => self.odd(format!("symbol: {}", attr(part, "char").unwrap_or(""))),
                "fldChar" => self.field_mark(attr(part, "fldCharType"), paragraph),
                "instrText" | "delInstrText" => match paragraph.field.last_mut() {
                    Some(field) if !field.separated => {
                        field.instruction.push_str(part.text().unwrap_or(""));
                    }
                    _ => self.odd("field code outside a field"),
                },
                "drawing" => self.drawing(part, paragraph, base.link.as_deref()),
                "pict" | "object" => {
                    let shape: String = part
                        .descendants()
                        .filter_map(|n| attr(n, "string").or_else(|| n.text()))
                        .collect();
                    self.odd(format!("drawing or embedded object: {}", shape.trim()));
                    let href = part.descendants().filter_map(|n| attr(n, "href"));
                    for link in base.link.as_deref().into_iter().chain(href) {
                        self.odd(format!("the link of a picture: {link}"));
                    }
                }
                "footnoteReference" | "endnoteReference" | "commentReference" => {
                    self.odd("note or comment mark");
                }
                "AlternateContent" => {
                    self.odd("alternate content");
                    self.inline(part, paragraph, base);
                }
                // These show nothing.
                "rPr"
                | "softHyphen"
                | "lastRenderedPageBreak"
                | "annotationRef"
                | "footnoteRef"
                | "endnoteRef"
                | "separator"
                | "continuationSeparator" => {}
                name => {
                    let inside: String = part
                        .descendants()
                        .filter(|n| n.tag_name().name() == "t")
                        .filter_map(|n| n.text())
                        .take(20)
                        .collect();
                    self.odd(format!("unknown content in a run: {name} {inside}"));
                }
            }
        }
    }

    /// The begin, separator or end of a field.
    fn field_mark(&mut self, mark: Option<&str>, paragraph: &mut Paragraph) {
        match mark {
            Some("begin") if paragraph.field.len() < MAX_FIELDS => {
                paragraph.field.push(Field::default());
            }
            Some("begin") => self.odd("fields nested too deeply"),
            Some("separate") => {
                if let Some(field) = paragraph.field.last_mut().filter(|f| !f.separated) {
                    field.separated = true;
                    field.skipped = !self.computed(&field.instruction);
                    if field.skipped {
                        paragraph.skipping += 1;
                    } else {
                        self.odd_field(&field.instruction);
                    }
                }
            }
            _ => {
                if let Some(field) = paragraph.field.pop() {
                    paragraph.skipping -= usize::from(field.skipped);
                    if !field.separated && self.computed(&field.instruction) {
                        self.odd_field(&field.instruction);
                    }
                }
            }
        }
    }

    /// The links of a picture, around it or on it, which a draft cannot keep.
    fn picture_links(&mut self, node: Node, around: Option<&str>) {
        if let Some(link) = around {
            self.odd(format!("the link of a picture: {link}"));
        }
        for part in node.descendants().filter(Node::is_element) {
            let name = part.tag_name().name();
            if matches!(name, "docPr" | "cNvPr") {
                if let Some(title) = attr(part, "title").filter(|t| !t.is_empty()) {
                    self.odd(format!("the title of a picture: {title}"));
                }
            }
            if matches!(name, "hlinkClick" | "hlinkHover") {
                if let Some(tip) = attr(part, "tooltip").filter(|t| !t.is_empty()) {
                    self.odd(format!("the title of a link: {tip}"));
                }
                match attr(part, "id").and_then(|id| self.rels.get(id)) {
                    Some(rel) => {
                        let link = format!("the link of a picture: {}", rel.target);
                        self.odd(link);
                    }
                    None => self.odd("a link whose address is missing"),
                }
            }
        }
    }

    /// The addresses of the text links and VML shapes in a part that is only
    /// quoted as text, or left out.
    fn skipped_links(&mut self, node: Node) {
        for part in node.descendants().filter(Node::is_element) {
            if part.tag_name().name() == "hyperlink" {
                let found = attr(part, "id").and_then(|id| self.links.get(id)).cloned();
                match (found, attr(part, "anchor")) {
                    (Some(link), _) => self.odd(format!("a link in left out content: {link}")),
                    (None, Some(anchor)) => {
                        self.odd(format!("a link in left out content: #{anchor}"));
                    }
                    (None, None) => self.odd("a link whose address is missing"),
                }
            }
            if let Some(link) = attr(part, "href") {
                self.odd(format!("the link of a picture: {link}"));
            }
        }
    }

    fn drawing(&mut self, node: Node, paragraph: &mut Paragraph, link: Option<&str>) {
        self.picture_links(node, link);
        self.skipped_links(node);
        let find = |name: &str| node.descendants().find(|n| n.tag_name().name() == name);
        let alt = find("docPr")
            .and_then(|n| attr(n, "descr"))
            .unwrap_or("")
            .to_string();
        let package = self.package;
        let bytes = find("blip")
            .and_then(|n| attr(n, "embed"))
            .and_then(|id| self.rels.get(id))
            .filter(|r| !r.external)
            .and_then(|r| package.get(&r.target));
        for text in node.descendants().filter(|n| n.tag_name().name() == "t") {
            self.odd(format!("text in a drawing: {}", text.text().unwrap_or("")));
        }
        let kind = bytes.and_then(|b| {
            if b.starts_with(b"\x89PNG") {
                Some("png")
            } else if b.starts_with(&[0xFF, 0xD8]) {
                Some("jpg")
            } else {
                None
            }
        });
        self.image_bytes = self
            .image_bytes
            .saturating_add(bytes.map_or(0, <[u8]>::len));
        if self.image_bytes > MAX_IMAGE_BYTES {
            self.too_much = Some("many pictures");
            return;
        }
        match (bytes, kind) {
            (Some(bytes), Some(kind)) => paragraph.images.push(Block::Image {
                alt,
                sha: hash(bytes),
                kind,
                bytes: bytes.to_vec(),
            }),
            _ => self.odd(format!("shape, chart or unknown picture: {alt}")),
        }
    }

    fn paragraph(&mut self, node: Node) -> (Kind, Paragraph) {
        let properties = child(node, "pPr");
        let style = self
            .styles
            .get(value(properties, "pStyle"), self.styles.paragraph);
        let direct = Props {
            fill: shading(properties, &self.colours),
            ..Props::default()
        };
        self.inner = direct
            .over(style.props)
            .over(self.outer)
            .over(self.styles.base);
        let mut kind = style.kind.unwrap_or(Kind::Text);
        let numbering = properties.and_then(|p| child(p, "numPr"));
        let list = value(numbering, "numId").filter(|&n| n != "0");
        if let (Some(list), false) = (list, matches!(kind, Kind::Heading(_))) {
            let level = value(numbering, "ilvl")
                .and_then(|l| l.parse::<usize>().ok())
                .unwrap_or(0)
                .min(8);
            let key = (list.to_string(), level);
            if let Some(marker) = self.lists.get(&key).and_then(|l| l.marker.clone()) {
                self.odd(format!("list marker text: {marker}"));
            }
            kind = match self.lists.get(&key) {
                Some(found) if !found.bullet => {
                    let shared = (found.shared.clone(), level);
                    let again = found.again.filter(|_| self.started.insert(key.clone()));
                    let number = again
                        .or_else(|| self.counters.get(&shared).copied())
                        .unwrap_or(found.start);
                    self.counters
                        .insert(shared.clone(), number.saturating_add(1));
                    // A deeper level starts again below the next item.
                    for deeper in level + 1..9 {
                        self.counters.remove(&(shared.0.clone(), deeper));
                    }
                    Kind::Number(level, number)
                }
                _ => Kind::Bullet(level),
            };
        }
        let mut paragraph = Paragraph::default();
        self.inline(node, &mut paragraph, &Run::default());
        // A field that goes on into the next paragraph.
        for field in std::mem::take(&mut paragraph.field) {
            self.odd_field(&field.instruction);
        }
        self.link_bytes = self.link_bytes.saturating_add(paragraph.link_bytes);
        if self.link_bytes > MAX_TEXT_BYTES {
            self.too_much = Some("much link text");
            paragraph.runs.clear();
        }
        (kind, paragraph)
    }

    fn table(&mut self, node: Node) {
        let mut rows = Vec::new();
        let mut header = false;
        let properties = child(node, "tblPr");
        let style = self
            .styles
            .get(value(properties, "tblStyle"), self.styles.table);
        if style.conditional {
            self.odd("table style that changes the text of some cells");
        }
        let around = Props {
            fill: shading(properties, &self.colours),
            ..Props::default()
        }
        .over(style.props);
        for (r, row) in node
            .descendants()
            .filter(|n| n.tag_name().name() == "tr")
            .filter(|n| n.ancestors().find(|a| a.tag_name().name() == "tbl") == Some(node))
            .enumerate()
        {
            let properties = child(row, "trPr");
            if r == 0 {
                header = on(properties, "tblHeader").unwrap_or(false);
            }
            if on(properties, "hidden").unwrap_or(false) {
                self.odd("hidden table row");
            }
            let mut cells = Vec::new();
            for cell in row.descendants().filter(|n| {
                n.tag_name().name() == "tc"
                    && n.ancestors().find(|a| a.tag_name().name() == "tr") == Some(row)
            }) {
                let properties = child(cell, "tcPr");
                self.outer = Props {
                    fill: shading(properties, &self.colours),
                    ..Props::default()
                }
                .over(around);
                let mut out = Cell {
                    merged: properties.is_some_and(|p| {
                        child(p, "gridSpan").is_some()
                            || child(p, "vMerge").is_some()
                            || child(p, "hMerge").is_some()
                    }),
                    ..Cell::default()
                };
                for p in cell.descendants().filter(|n| n.tag_name().name() == "p") {
                    if p.ancestors().find(|a| a.tag_name().name() == "tc") != Some(cell) {
                        continue;
                    }
                    let (_, mut paragraph) = self.paragraph(p);
                    if !paragraph.images.is_empty() {
                        self.odd("picture in a table cell");
                    }
                    if !out.runs.is_empty() && !paragraph.runs.is_empty() {
                        out.runs.push(Run {
                            text: "\n".into(),
                            ..Run::default()
                        });
                    }
                    out.runs.append(&mut paragraph.runs);
                }
                if cell.descendants().any(|n| n.tag_name().name() == "tbl") {
                    self.odd("table inside a table");
                    let text: String = cell
                        .descendants()
                        .filter(|n| n.tag_name().name() == "t")
                        .filter_map(|n| n.text())
                        .collect();
                    self.odd(format!("cell with a table: {text}"));
                    let inner = cell.descendants().filter(|n| {
                        n.tag_name().name() == "tbl"
                            && n.ancestors().skip(1).find(|a| a.tag_name().name() == "tc")
                                == Some(cell)
                    });
                    for table in inner {
                        self.picture_links(table, None);
                        self.skipped_links(table);
                    }
                }
                cells.push(out);
            }
            rows.push(cells);
        }
        self.outer = Props::default();
        let width = rows.iter().map(Vec::len).max().unwrap_or(0).min(200);
        self.grid = self.grid.saturating_add(rows.len().saturating_mul(width));
        if self.grid > MAX_GRID {
            self.too_much = Some("large tables");
            return;
        }
        let fields = child(node, "tblPr")
            .and_then(|p| child(p, "tblCaption"))
            .is_some_and(|c| attr(c, "val") == Some("tegas-fields"));
        self.out.blocks.push(Block::Table {
            rows,
            header,
            fields,
        });
    }

    fn body(&mut self, node: Node) {
        for node in node.children().filter(Node::is_element) {
            match node.tag_name().name() {
                "p" => {
                    let (kind, paragraph) = self.paragraph(node);
                    if !paragraph.runs.is_empty() || kind == Kind::Code {
                        self.out.blocks.push(Block::Paragraph(kind, paragraph.runs));
                    }
                    self.out.blocks.extend(paragraph.images);
                }
                "tbl" => self.table(node),
                "sectPr" => {}
                "altChunk" => self.odd("imported text block (altChunk)"),
                "subDoc" | "contentPart" => self.odd("content from another part"),
                "AlternateContent" => {
                    self.odd("alternate content");
                    self.body(node);
                }
                _ => self.body(node),
            }
        }
    }

    /// The text of a header, footer, note or comment part.
    fn side(&mut self, part: &str, what: &'static str) -> Result<(), OfficeError> {
        let package = self.package;
        let Some(bytes) = package.get(part) else {
            return Ok(());
        };
        let doc = xml::parse(bytes)?;
        let own = xml::rels(package, part)?;
        let links = std::mem::replace(&mut self.links, link_targets(&own));
        let main = std::mem::replace(&mut self.rels, own);
        self.margin = matches!(what, "header" | "footer");
        for p in doc.descendants().filter(|n| n.tag_name().name() == "p") {
            let (_, paragraph) = self.paragraph(p);
            let text: String = paragraph
                .runs
                .iter()
                .map(|r| {
                    let mark = if r.hidden { "[hidden] " } else { "" };
                    format!("{mark}{}", r.text)
                })
                .collect();
            if !paragraph.images.is_empty() {
                self.odd(format!("picture in a {what}"));
            }
            for link in paragraph.runs.iter().filter_map(|r| r.link.as_deref()) {
                self.odd(format!("link in a {what}: {link}"));
            }
            if !text.trim().is_empty() && self.seen.insert((what, text.clone())) {
                self.out.around.push((what, text));
            }
        }
        self.rels = main;
        self.links = links;
        self.margin = false;
        Ok(())
    }
}

pub(crate) fn read(package: &Package) -> Result<Docx, OfficeError> {
    let main = xml::main_part(package, "word/")?;
    let rels = xml::rels(package, &main)?;
    let part = |kind: &str| {
        rels.values()
            .find(|r| r.kind == kind && !r.external)
            .and_then(|r| package.get(&r.target))
    };
    let colours = ink::theme(part("theme"))?;
    let styles = part("styles")
        .map(|b| read_styles(b, &colours))
        .transpose()?
        .unwrap_or_default();
    let lists = part("numbering")
        .map(read_lists)
        .transpose()?
        .unwrap_or_default();
    let mut lang = None;
    if let Some(bytes) = part("styles") {
        lang = xml::parse(bytes)?
            .descendants()
            .find(|n| n.tag_name().name() == "lang")
            .and_then(|n| attr(n, "val"))
            .map(String::from);
    }
    let mut swapped = false;
    if let Some(bytes) = part("settings") {
        // `w:t1="dark1"` and so on is what every program writes.
        swapped = xml::parse(bytes)?
            .descendants()
            .filter(|n| n.tag_name().name() == "clrSchemeMapping")
            .flat_map(|n| n.attributes())
            .any(|a| {
                let usual = match a.name() {
                    "bg1" => "light1",
                    "t1" => "dark1",
                    "bg2" => "light2",
                    "t2" => "dark2",
                    other => other,
                };
                a.value() != usual
            });
    }
    // Each part is read once, however many relationships name it.
    let sides: BTreeSet<(String, &'static str)> = rels
        .values()
        .filter_map(|r| {
            let what = match r.kind.as_str() {
                "header" => "header",
                "footer" => "footer",
                "footnotes" => "footnote",
                "endnotes" => "endnote",
                "comments" => "comment",
                _ => return None,
            };
            Some((r.target.clone(), what))
        })
        .collect();
    let ole = rels
        .values()
        .filter(|r| {
            matches!(
                r.kind.as_str(),
                "oleObject" | "package" | "aFChunk" | "control"
            )
        })
        .count();
    let bytes = package
        .get(&main)
        .ok_or_else(|| OfficeError::new("The document part is missing"))?;
    let doc = xml::parse(bytes)?;
    let mut bookmarks = HashMap::new();
    for p in doc.descendants().filter(|n| n.tag_name().name() == "p") {
        // The text is built once, however many bookmarks the paragraph has.
        let mut text: Option<Rc<str>> = None;
        for mark in p
            .descendants()
            .filter(|n| n.tag_name().name() == "bookmarkStart")
        {
            let Some(name) = attr(mark, "name") else {
                continue;
            };
            let text = text.get_or_insert_with(|| {
                let shown: String = p
                    .descendants()
                    .filter(|n| n.tag_name().name() == "t")
                    .filter_map(|n| n.text())
                    .flat_map(str::chars)
                    .take(500)
                    .collect();
                format!("#{shown}").into()
            });
            bookmarks.insert(name.to_string(), text.clone());
        }
    }
    let mut reader = Reader {
        package,
        links: link_targets(&rels),
        rels,
        styles,
        colours,
        outer: Props::default(),
        inner: Props::default(),
        margin: false,
        link_bytes: 0,
        image_bytes: 0,
        grid: 0,
        too_much: None,
        lists,
        counters: HashMap::new(),
        started: HashSet::new(),
        bookmarks,
        seen: HashSet::new(),
        out: Docx {
            lang,
            ..Docx::default()
        },
    };
    if swapped {
        reader.odd("theme colours are swapped");
    }
    let root = doc.root_element();
    if child(root, "background").is_some() {
        reader.odd("page background");
    }
    if let Some(body) = child(root, "body") {
        reader.body(body);
    }
    for (target, what) in sides {
        reader.side(&target, what)?;
    }
    for _ in 0..ole {
        reader.odd("embedded file or control");
    }
    match reader.too_much {
        Some(what) => Err(limits::too_much(what)),
        None => Ok(reader.out),
    }
}
