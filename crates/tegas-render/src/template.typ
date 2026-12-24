// The page layout. The settings in `th` come from the theme. Everything from the
// document is in `d` and is only ever placed as a value: there is no `eval` here.
#let d = sys.inputs.doc

#set document(title: d.title)
#set text(
  font: (d.font, d.mono),
  size: th.size,
  fill: th.text,
  lang: d.lang,
  region: d.region,
  hyphenate: false,
  ligatures: false,
  top-edge: 0.8em,
  bottom-edge: -0.2em,
)
#set page(
  paper: th.paper,
  margin: th.margin,
  fill: th.background,
  footer: context {
    set text(size: 8pt, fill: th.muted)
    grid(
      columns: (1fr, auto),
      column-gutter: 1em,
      d.title,
      // The signature page is added to another file, so it has no number.
      if d.kind == "document" { counter(page).display("1 / 1", both: true) },
    )
  },
)
#set par(leading: th.leading, spacing: th.leading + 0.6em, justify: false)
#show link: set text(fill: th.accent)
#show link: underline
#show raw: set text(font: d.mono, size: th.code, features: (calt: 0))
#set raw(theme: none)
#set heading(numbering: none)
#show heading: set block(above: 1.3em, below: 0.7em, sticky: true)
#show heading: set par(leading: 0.3em)
#show heading.where(level: 1): set text(size: th.headings.at(0))
#show heading.where(level: 2): set text(size: th.headings.at(1))
#show heading.where(level: 3): set text(size: th.headings.at(2))
#show heading.where(level: 4): set text(size: th.headings.at(3))
#show heading.where(level: 5): set text(size: th.headings.at(4), fill: th.muted)
#show title: set text(size: th.title, weight: "bold")
#show title: set par(leading: 0.3em)
#set list(indent: 0.2em, body-indent: 0.7em)
#set enum(indent: 0.2em, body-indent: 0.7em)

#let inline(n) = {
  if type(n) == str { n }
  else if type(n) == array { n.map(inline).join() }
  else if n.k == "code" { raw(n.t) }
  else if n.k == "emph" { emph(inline(n.c)) }
  else if n.k == "strong" { strong(inline(n.c)) }
  else if n.k == "keep" { box(inline(n.c)) }
  else if n.k == "mono" { text(font: d.mono, size: 0.92em, features: (calt: 0), inline(n.c)) }
  else if n.k == "url" { link(n.u, inline(n.c)) }
  else if n.k == "jump" { link(label(n.u), inline(n.c)) }
  else if n.k == "anchor" [#metadata(none)#label(n.u)]
}

#let pairs(rows) = grid(
  columns: (auto, 1fr),
  column-gutter: 1.2em,
  row-gutter: 0.55em,
  ..rows.map(((k, v)) => (text(fill: th.muted, k), v)).flatten(),
)

#let data-table(n) = {
  let count = n.head.len()
  // Many columns get smaller text, never below 6 pt.
  let size = if count > 7 { calc.max(6pt, th.table * 7 / count) } else { th.table }
  set text(size: size)
  set par(leading: 0.35em)
  show raw: set text(size: size)
  table(
    columns: count,
    inset: (x: 5pt, y: 4.5pt),
    align: (x, y) => top + if n.right.at(x) { right } else { left },
    stroke: (x, y) => (bottom: 0.5pt + th.line),
    fill: (x, y) => if y == 0 or n.rows.at(y - 1).total { th.fill },
    table.header(repeat: true, ..n.head.map(h => strong(h.name))),
    ..n.rows.map(row => row.cells.map(cell => {
      let body = inline(cell)
      if row.total {
        table.cell(breakable: not row.whole, stroke: (top: 1pt + th.accent, bottom: 1pt + th.accent), strong(body))
      } else {
        table.cell(breakable: not row.whole, body)
      }
    })).flatten(),
  )
}

#let picture(n) = {
  let shown = layout(room => {
    let natural = measure(image(n.data, alt: n.alt))
    let tallest = calc.min(120mm, room.height * 0.8)
    let scale = calc.min(1.0, room.width / natural.width, tallest / natural.height)
    image(n.data, alt: n.alt, width: natural.width * scale)
  })
  block(breakable: false, {
    if n.anchor [#metadata(none)#label(n.u)]
    block(below: 0.4em, shown)
    text(size: th.table, fill: th.muted, n.alt)
  })
}

#let render(n) = {
  if n.k == "heading" { heading(level: n.level, inline(n.c)) }
  else if n.k == "par" { par(inline(n.c)) }
  else if n.k == "list" {
    let items = n.items.map(item => item.map(render).join())
    if n.ordered { enum(tight: n.tight, ..items) } else { list(tight: n.tight, ..items) }
  }
  else if n.k == "code" {
    block(
      width: 100%,
      fill: th.fill,
      inset: 8pt,
      radius: 3pt,
      raw(n.t, block: true, lang: if n.lang == "" { none } else { n.lang }),
    )
  }
  else if n.k == "image" { picture(n) }
  else if n.k == "table" { data-table(n) }
}

#title(d.title)
#if d.kind == "document" {
  if d.meta.len() > 0 {
    set text(size: th.table)
    pairs(d.meta)
  }
  line(length: 100%, stroke: 1pt + th.accent)
  d.blocks.map(render).join()
} else {
  d.intro.map(t => par(t)).join()
  if d.head.len() > 0 { data-table(d) }
  if d.facts.len() > 0 {
    set text(size: th.table)
    pairs(d.facts)
  }
  d.notes.map(t => par(text(fill: th.muted, t))).join()
}
