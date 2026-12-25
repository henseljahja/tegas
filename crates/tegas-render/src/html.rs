//! HTML output: one file, no scripts, everything escaped.

use std::fmt::Write;

use tegas_core::ast::RowKind;
use tegas_core::Report;
use tegas_theme::{
    font_family, Edge, Facts, Headings, Layout, PageSize, Palette, Tables, Theme, Title, MATHS,
};

use crate::mathml;
use crate::model::{self, Block, Node};
use crate::{Attachments, RenderError};

pub(crate) fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
}

fn escaped(text: &str) -> String {
    let mut out = String::new();
    escape(text, &mut out);
    out
}

fn base64(bytes: &[u8], out: &mut String) {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for chunk in bytes.chunks(3) {
        let mut three = [0; 3];
        three[..chunk.len()].copy_from_slice(chunk);
        let all = u32::from_be_bytes([0, three[0], three[1], three[2]]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(DIGITS[(all >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
}

fn inline(nodes: &[Node], out: &mut String) {
    let wrap = |open: &str, body: &[Node], close: &str, out: &mut String| {
        out.push_str(open);
        inline(body, out);
        out.push_str(close);
    };
    for node in nodes {
        match node {
            Node::Text(t) => escape(t, out),
            Node::Code(t) => {
                out.push_str("<code>");
                escape(t, out);
                out.push_str("</code>");
            }
            Node::Emph(c) => wrap("<em>", c, "</em>", out),
            Node::Strong(c) => wrap("<strong>", c, "</strong>", out),
            Node::Keep(c) => wrap("<span class=\"keep\">", c, "</span>", out),
            Node::Mono(c) => wrap("<span class=\"mono\">", c, "</span>", out),
            Node::Url(url, c) => {
                let open = format!(
                    "<a class=\"out\" rel=\"noreferrer noopener\" href=\"{}\">",
                    escaped(url)
                );
                wrap(&open, c, "</a>", out);
            }
            Node::Jump(n, c) => wrap(&format!("<a href=\"#t{n}\">"), c, "</a>", out),
            Node::Anchor(n) => {
                let _ = write!(out, "<span id=\"t{n}\"></span>");
            }
            Node::Math(formula) => mathml::write(formula, false, out),
        }
    }
}

fn blocks(
    source: &[Block],
    attachments: &Attachments,
    tight: bool,
    out: &mut String,
) -> Result<(), RenderError> {
    for block in source {
        match block {
            Block::Heading { level, content } => {
                let _ = write!(out, "<h{level}>");
                inline(content, out);
                let _ = writeln!(out, "</h{level}>");
            }
            Block::Paragraph(content) => {
                out.push_str(if tight { "" } else { "<p>" });
                inline(content, out);
                out.push_str(if tight { "\n" } else { "</p>\n" });
            }
            Block::Math(formula) => {
                out.push_str("<div class=\"wide\" tabindex=\"0\">\n");
                mathml::write(formula, true, out);
                out.push_str("\n</div>\n");
            }
            Block::List {
                ordered,
                tight,
                items,
            } => {
                let tag = if *ordered { "ol" } else { "ul" };
                let _ = writeln!(out, "<{tag}>");
                for item in items {
                    out.push_str("<li>");
                    blocks(item, attachments, *tight, out)?;
                    out.push_str("</li>\n");
                }
                let _ = writeln!(out, "</{tag}>");
            }
            Block::Code { language, text } => {
                out.push_str("<pre tabindex=\"0\"><code");
                if !language.is_empty() {
                    let _ = write!(out, " class=\"language-{}\"", escaped(language));
                }
                out.push('>');
                // A first line feed right after `<pre><code>` is kept by HTML.
                escape(text, out);
                out.push_str("</code></pre>\n");
            }
            Block::Image { anchor, alt, path } => {
                let (bytes, picture) = model::image(path, attachments)?;
                let mime = picture.mime;
                out.push_str("<figure");
                if *anchor > 0 {
                    let _ = write!(out, " id=\"t{anchor}\"");
                }
                let _ = write!(
                    out,
                    ">\n<img alt=\"{}\" src=\"data:{mime};base64,",
                    escaped(alt)
                );
                base64(bytes, out);
                let _ = writeln!(
                    out,
                    "\">\n<figcaption>{}</figcaption>\n</figure>",
                    escaped(alt)
                );
            }
            Block::Table { columns, rows } => {
                out.push_str("<div class=\"wide\" tabindex=\"0\">\n<table>\n<thead>\n<tr>");
                let class = |right: bool| if right { " class=\"num\"" } else { "" };
                for column in columns {
                    let _ = write!(
                        out,
                        "<th scope=\"col\"{}>{}</th>",
                        class(column.right),
                        escaped(&column.name)
                    );
                }
                out.push_str("</tr>\n</thead>\n<tbody>\n");
                for row in rows {
                    out.push_str(match row.kind {
                        RowKind::Data => "<tr>",
                        RowKind::Subtotal => "<tr class=\"total subtotal\">",
                        RowKind::Total => "<tr class=\"total\">",
                    });
                    for (cell, column) in row.cells.iter().zip(columns) {
                        let _ = write!(out, "<td{}>", class(column.right));
                        inline(cell, out);
                        out.push_str("</td>");
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</tbody>\n</table>\n</div>\n");
            }
        }
    }
    Ok(())
}

fn style(theme: &Theme, layout: Layout, maths: bool, out: &mut String) {
    let c = Palette::of(theme);
    let mut names = vec![&theme.text_font, &theme.code_font];
    if !names.contains(&&theme.heading_font) {
        names.push(&theme.heading_font);
    }
    let used = names.into_iter().filter_map(|name| font_family(name));
    // The maths font is large, so only a document with a formula carries it.
    for family in used.chain(maths.then_some(&MATHS)) {
        // The licence goes with the fonts.
        let _ = writeln!(out, "/*\n{}*/", family.licence.replace("*/", "* /"));
        for file in family.files {
            let cff = file.file.ends_with(".otf");
            let _ = write!(
                out,
                "@font-face{{font-family:\"{}\";font-style:{};font-weight:{};src:url(data:font/{};base64,",
                family.name,
                if file.italic { "italic" } else { "normal" },
                if cff { "400" } else { "100 800" },
                if cff { "otf" } else { "ttf" },
            );
            base64(file.bytes, out);
            let format = if cff { "opentype" } else { "truetype" };
            let _ = writeln!(out, ") format(\"{format}\")}}");
        }
    }
    let s = &theme.sizes;
    let m = &theme.margin;
    let page = match theme.page_size {
        PageSize::A4 => "A4",
        PageSize::A5 => "A5",
        PageSize::Letter => "letter",
        PageSize::Legal => "legal",
    };
    let (text_font, code_font) = (&theme.text_font, &theme.code_font);
    let _ = write!(
        out,
        "@page{{size:{page};margin:{} {} {} {}}}
body{{margin:0;background:{bg};color:{fg};font-family:\"{text_font}\",sans-serif;font-size:{size};line-height:{lh};font-variant-ligatures:none}}
main{{max-width:52rem;margin:0 auto;padding:2rem 1.25rem}}
h1{{font-size:{title};line-height:1.2;margin:0 0 .6em}}
h2{{font-size:{h2}}}h3{{font-size:{h3}}}h4{{font-size:{h4}}}h5{{font-size:{h5}}}h6{{font-size:{h6};color:{muted}}}
h2,h3,h4,h5,h6{{line-height:1.3;margin:1.4em 0 .5em;break-after:avoid}}
a{{color:{accent}}}
code,pre,.mono{{font-family:\"{code_font}\",monospace;font-variant-ligatures:none}}
code,.mono{{font-size:{code};overflow-wrap:anywhere}}
pre{{background:{fill};padding:.75rem;border-radius:3px;overflow-x:auto;white-space:pre-wrap}}
dl{{display:grid;grid-template-columns:auto 1fr;gap:.2em 1.2em;font-size:{table};border-bottom:2px solid {accent};padding-bottom:1em;margin:0 0 1.5em}}
dt{{color:{muted}}}dd{{margin:0;overflow-wrap:anywhere}}
.wide{{overflow-x:auto;margin:1em 0}}
table{{border-collapse:collapse;font-size:{table}}}
th,td{{border-bottom:1px solid {line};padding:.35em .6em;text-align:left;vertical-align:top}}
th{{background:{fill}}}
.num{{text-align:right}}
.keep{{white-space:nowrap}}
tr.total td{{background:{fill};font-weight:700;border-top:2px solid {accent};border-bottom:2px solid {accent}}}
figure{{margin:1em 0;break-inside:avoid}}
img{{max-width:100%;height:auto}}
figcaption{{color:{muted};font-size:{table}}}
{math_style}@media print{{
main{{max-width:none;padding:0}}
.wide{{overflow:visible}}
thead{{display:table-header-group}}
tr{{break-inside:avoid}}
a.out::after{{content:\" (\" attr(href) \")\";overflow-wrap:anywhere}}
*{{-webkit-print-color-adjust:exact;print-color-adjust:exact}}
}}
",
        m.top,
        m.right,
        m.bottom,
        m.left,
        bg = c.background,
        fg = c.text,
        muted = c.muted,
        accent = c.accent,
        line = c.line,
        fill = c.fill,
        size = s.text,
        lh = theme.line_height,
        title = s.title,
        h2 = s.headings[0],
        h3 = s.headings[1],
        h4 = s.headings[2],
        h5 = s.headings[3],
        h6 = s.headings[4],
        code = s.code,
        table = s.table,
        math_style = if maths { MATH_STYLE } else { "" },
    );
    layout_style(theme, layout, &c, out);
}

/// The families of a theme that this build has no files for. Its HTML names them
/// and does not carry them, so the program that shows it has to load them, or say
/// that it uses another font (SPEC 15).
pub fn fonts_left_out(theme: &Theme) -> Vec<&str> {
    let names = [&theme.text_font, &theme.code_font, &theme.heading_font];
    let mut out: Vec<&str> = Vec::new();
    for name in names {
        let empty = font_family(name).is_none_or(|family| family.files.is_empty());
        if empty && !out.contains(&name.as_str()) {
            out.push(name);
        }
    }
    out
}

/// The rules for the heading font and the layout choices, after the others.
/// Nothing for the default ones.
fn layout_style(theme: &Theme, layout: Layout, c: &Palette, out: &mut String) {
    let (accent, bg, fill, line, text) = (&c.accent, &c.background, &c.fill, &c.line, &c.text);
    if theme.heading_font != theme.text_font {
        let _ = writeln!(
            out,
            "h1,h2,h3,h4,h5,h6{{font-family:\"{}\",sans-serif}}",
            theme.heading_font
        );
    }
    // Its digits differ in width unless a table asks for one width.
    if theme.text_font == "Atkinson Hyperlegible Next" {
        out.push_str(".num{font-variant-numeric:tabular-nums}\n");
    }
    *out += &match layout.title {
        Title::Plain => String::new(),
        Title::Band => format!("h1{{background:{accent};color:{bg};margin:-2rem -1.25rem 1rem;padding:2rem 1.25rem 1.25rem}}\n@media print{{h1{{margin:0 0 1rem}}}}\n"),
        Title::Centered => format!("h1{{text-align:center;border-bottom:4px double {accent};padding-bottom:.5em}}\ndl{{border-bottom:0}}\n"),
        Title::Side => format!("@media (min-width:44rem){{header:has(dl){{display:grid;grid-template-columns:1fr 34%;gap:2rem;align-items:start}}}}\nheader dl{{display:block;border-bottom:0;border-left:3px solid {accent};padding:0 0 0 1rem}}\nheader dd{{margin-bottom:.6em}}\n"),
        Title::Cover => format!("h1{{background:{accent};color:{bg};margin:-2rem -1.25rem 1.5rem;padding:9rem 1.25rem 1.5rem}}\ndl{{border-bottom:0}}\n@media print{{header{{break-after:page}}h1{{margin:0 0 1.5rem;padding-top:40vh}}}}\n"),
    };
    *out += &match layout.facts {
        Facts::List => String::new(),
        Facts::Form => format!("dl{{grid-template-columns:minmax(0,3fr) minmax(0,7fr);gap:0;border:1px solid {line};border-bottom:0;padding:0}}\ndt,dd{{border-bottom:1px solid {line};padding:.4em .6em;overflow-wrap:anywhere}}\ndt{{background:{fill};border-right:1px solid {line}}}\n"),
        Facts::Columns => "dl{grid-template-columns:repeat(auto-fit,minmax(9rem,1fr));gap:.9em 1.2em;border-bottom:0}\ndl div{min-width:0}dt{overflow-wrap:anywhere}dd{font-weight:700}\n".to_string(),
    };
    *out += &match layout.headings {
        Headings::Plain => String::new(),
        Headings::Ruled => format!("h2{{border-top:2px solid {accent};padding-top:.4em}}\n"),
        Headings::Marker => format!("h2{{border-left:5px solid {accent};padding-left:.6em}}\n"),
        Headings::Band => format!("h2{{background:{accent};color:{bg};padding:.3em .5em}}\nh2 a{{color:inherit}}\n"),
        Headings::Centered => "h2,h3{text-align:center}\n".to_string(),
        Headings::Hanging => format!("h2{{color:{accent}}}\n@media (min-width:44rem),print{{main>p,main>ul,main>ol,main>h3,main>h4,main>h5,main>h6{{margin-left:20%}}main>:is(h3,h4,h5,h6):has(+.wide,+pre,+figure){{margin-left:0}}}}\n"),
    };
    *out += &match layout.tables {
        Tables::Rows => String::new(),
        Tables::Grid => format!("th,td{{border:1px solid {line}}}\npre{{border:1px solid {line};border-radius:0}}\n"),
        Tables::Open => format!("table{{border-top:2px solid {text};border-bottom:2px solid {text}}}\nth{{background:none;border-bottom:1px solid {text}}}td{{border-bottom:0}}tr.total td{{background:none}}\npre{{border:1px solid {line};border-radius:0}}\n"),
        // A total row has no fill, so that it never looks like a common row.
        Tables::Stripes => format!("th{{background:{accent};color:{bg}}}td{{border-bottom:0}}\ntbody tr:nth-child(even) td{{background:{fill}}}\ntbody tr.total td{{background:none}}\n"),
    };
    *out += &match layout.edge {
        Edge::None => String::new(),
        Edge::Top => format!("body{{border-top:8px solid {accent}}}\n"),
        Edge::Side => format!("body{{border-left:10px solid {accent}}}\n"),
        Edge::Frame => format!("main{{border:1px solid {accent};margin:1rem auto}}\n@media print{{main{{padding:.6em .8em}}}}\n"),
    };
}

/// Only in a document with a formula.
const MATH_STYLE: &str = "math{font-family:\"Libertinus Math\",math}
mtd.left{text-align:left}
mtd.right{text-align:right}
.aligned mtd{padding-left:0;padding-right:0}
.aligned mtd.right+mtd.left+mtd.right{padding-left:1em}
";

/// One self-contained HTML file of a document that has no errors.
pub fn render_html(
    report: &Report,
    theme: &Theme,
    attachments: &Attachments,
) -> Result<String, RenderError> {
    let model = model::build(report, theme)?;
    let mut out = String::new();
    let _ = write!(
        out,
        "<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{}</title>\n<style>\n",
        escaped(&model.lang),
        escaped(&model.title)
    );
    let layout = theme.layout_for(&model.title, &model.meta);
    // A side column and a cover hold the title and the facts together.
    let header = matches!(layout.title, Title::Side | Title::Cover);
    style(theme, layout, model.maths, &mut out);
    let _ = write!(
        out,
        "</style>\n</head>\n<body>\n<main>\n{}<h1>{}</h1>\n",
        if header { "<header>\n" } else { "" },
        escaped(&model.title)
    );
    if !model.meta.is_empty() {
        out.push_str("<dl>\n");
        // In columns each label stays with its value.
        let (open, close) = match layout.facts {
            Facts::Columns => ("<div>", "</div>"),
            _ => ("", ""),
        };
        for (key, value) in &model.meta {
            let _ = writeln!(
                out,
                "{open}<dt>{}</dt><dd>{}</dd>{close}",
                escaped(key),
                escaped(value)
            );
        }
        out.push_str("</dl>\n");
    }
    if header {
        out.push_str("</header>\n");
    }
    blocks(&model.blocks, attachments, false, &mut out)?;
    out.push_str("</main>\n</body>\n</html>\n");
    Ok(out)
}
