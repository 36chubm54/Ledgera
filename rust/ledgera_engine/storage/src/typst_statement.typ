#let data = json("data.json")
#let theme = data.theme

// Colors come from the light half of the app's active theme (see ReportPdfTheme): paper stays
// white whatever mode the app is in, the accents follow the chosen theme.
#let primary = rgb(theme.primary)
#let on-primary = rgb(theme.on_primary)
#let primary-container = rgb(theme.primary_container)
#let on-primary-container = rgb(theme.on_primary_container)
#let surface = rgb(theme.surface)
#let surface-variant = rgb(theme.surface_variant)
#let on-surface = rgb(theme.on_surface)
#let on-variant = rgb(theme.on_surface_variant)
#let outline = rgb(theme.outline)
#let outline-variant = rgb(theme.outline_variant)
#let income = rgb(theme.income)
#let income-container = income.lighten(84%)
#let expense = rgb(theme.expense)
#let expense-container = expense.lighten(86%)
#let neutral = on-variant
#let neutral-container = surface-variant

#set page(
  paper: "a4",
  flipped: true,
  margin: (x: 12mm, top: 11mm, bottom: 15mm),
  footer: context {
    set text(size: 7pt, fill: on-variant)
    line(length: 100%, stroke: 0.4pt + outline-variant)
    v(-4pt)
    grid(
      columns: (1fr, auto),
      [Ledgera · #data.labels.generated_at #data.generated_at],
      [#data.labels.page #counter(page).display() / #counter(page).final().first()],
    )
  },
)
#set text(font: "__LEDGER_FONT_FAMILY__", size: 8.5pt, fill: on-surface)

#let pill(label, fill: neutral-container, foreground: on-variant, stroke: none) = box(
  fill: fill,
  stroke: stroke,
  radius: 5pt,
  inset: (x: 5pt, y: 2.5pt),
  baseline: 2.5pt,
)[#text(size: 7pt, fill: foreground)[#label]]

#let card(body, fill: surface, width: 1fr, height: auto) = box(
  width: width,
  height: height,
  fill: fill,
  stroke: 0.5pt + outline-variant,
  radius: 7pt,
  inset: 9pt,
)[#body]

#let section-title(label) = block(sticky: true, above: 12pt, below: 6pt)[
  #box(width: 3pt, height: 10pt, fill: primary, radius: 1.5pt, baseline: 1pt)
  #h(5pt)
  #text(size: 10.5pt, fill: on-surface)[#label]
]

#let kpi(label, value, note: none) = card([
  #text(size: 7.5pt, fill: on-variant)[#label]
  #v(5pt)
  #text(size: 14pt)[#value]
  #if note != none {
    v(4pt)
    note
  }
], height: 80pt)

#let progress(ratio, label) = {
  let ratio = calc.max(calc.min(ratio, 1), 0)
  let track = 54pt
  grid(
    columns: (auto, 1fr),
    gutter: 5pt,
    align: (left + horizon, left + horizon),
    box(width: track, height: 5pt, fill: surface-variant, radius: 2.5pt, clip: true)[
      #box(width: track * ratio, height: 5pt, fill: primary, radius: 2.5pt)
    ],
    text(size: 7pt, fill: on-variant)[#label],
  )
}

#let styled-table(..args) = table(
  inset: (x: 6pt, y: 4.5pt),
  fill: (_, y) => if y == 0 { primary-container } else if calc.even(y) { surface } else { white },
  stroke: (_, y) => if y == 0 { (bottom: 0.6pt + outline) } else { (bottom: 0.35pt + outline-variant) },
  ..args,
)

#show table.cell.where(y: 0): set text(size: 7.5pt, fill: on-primary-container)

#let money(value, color: on-surface) = text(fill: color)[#value]
// Signed amounts ("+…" / "−…") pick income or expense color from their sign.
#let signed(value) = money(value, color: if value.starts-with("+") { income } else if value.starts-with("−") { expense } else { on-surface })
#let kind-color(kind) = if kind == "income" { income } else if kind == "expense" or kind == "mandatory" { expense } else { neutral }
#let kind-pill(kind, label) = if kind == "income" {
  pill(label, fill: income-container, foreground: income)
} else if kind == "expense" {
  pill(label, fill: expense-container, foreground: expense)
} else if kind == "mandatory" {
  pill(label, fill: none, foreground: expense, stroke: 0.6pt + expense)
} else {
  pill(label)
}

#let operation-detail(tags, note) = {
  for tag in tags [
    #pill(tag.label, fill: rgb(tag.color), foreground: white)
    #h(2pt)
  ]
  if note != "" {
    if tags.len() > 0 {
      linebreak()
    }
    note
  }
}

#let capital-dynamics(points) = {
  if points.len() < 2 {
    return
  }
  let count = points.len()
  let plot-height = 130pt
  let top-pad = 12pt
  let left-pad = 52pt
  let right-pad = 16pt
  let marker = 2.2pt
  let y-of(position) = (1 - position) * plot-height + top-pad
  card([
    #grid(
      columns: (1fr, auto),
      align: (left, right),
      text(size: 10.5pt)[#data.labels.capital_dynamics],
      text(size: 7.5pt, fill: on-variant)[#data.labels.monthly_closing_capital · #data.labels.sum, #data.base_currency],
    )
    #v(2pt)
    #layout(size => {
      let width = size.width
      let span = width - left-pad - right-pad
      let x-of(index) = left-pad + index * span / (count - 1)
      let coords = points.enumerate().map(((index, point)) => (x-of(index), y-of(point.position)))
      let baseline-y = y-of(0)
      box(width: width, height: plot-height + top-pad + 18pt)[
        // Horizontal grid lines with grouped tick labels.
        #for tick in data.capital_axis_ticks {
          let y = y-of(tick.position)
          place(top + left, dx: left-pad, dy: y,
            line(length: span, stroke: (paint: outline-variant, thickness: 0.4pt, dash: "dashed")))
          place(top + left, dx: 0pt, dy: y - 4pt,
            box(width: left-pad - 6pt)[#align(right)[#text(size: 6.5pt, fill: on-variant)[#tick.label]]])
        }
        // Soft area under the line, then the line itself.
        #place(top + left, polygon(
          fill: primary.transparentize(85%),
          stroke: none,
          (coords.first().at(0), baseline-y),
          ..coords,
          (coords.last().at(0), baseline-y),
        ))
        #place(top + left, curve(
          stroke: (paint: primary, thickness: 1.6pt, join: "round", cap: "round"),
          curve.move(coords.first()),
          ..coords.slice(1).map(c => curve.line(c)),
        ))
        #for (index, point) in points.enumerate() {
          let (x, y) = coords.at(index)
          place(top + left, dx: x - marker, dy: y - marker,
            circle(radius: marker, fill: white, stroke: 1.2pt + primary))
          if count <= 13 {
            // Edge labels hug the plot so they never spill past the card.
            let (label-dx, label-align) = if index == count - 1 {
              (x - 90pt + marker, right)
            } else if index == 0 {
              (x - marker, left)
            } else {
              (x - 45pt, center)
            }
            place(top + left, dx: label-dx, dy: y - 13pt,
              box(width: 90pt)[#align(label-align)[#text(size: 6.3pt, fill: on-variant)[#point.label]]])
          }
          place(top + left, dx: x - 30pt, dy: plot-height + top-pad + 5pt,
            box(width: 60pt)[#align(center)[#text(size: 6.5pt, fill: on-variant)[#point.month]]])
        }
      ]
    })
  ], width: 100%)
}

// Header: one title, one period, and plain-language chips.
#block(fill: primary-container, radius: 7pt, inset: (x: 12pt, y: 10pt), width: 100%)[
  #grid(
    columns: (1fr, auto),
    align: (left + horizon, right + horizon),
    [
      #text(size: 17pt, fill: on-primary-container)[#data.heading]
      #v(-6pt)
      #text(size: 9.5pt, fill: on-primary-container)[#data.period]
    ],
    [
      #pill([#data.base_currency], fill: white, foreground: on-primary-container)
      #h(4pt)
      #pill([#data.rates_label], fill: white, foreground: on-primary-container)
    ],
  )
]

#if data.missing_note != "" {
  block(fill: expense-container, radius: 5pt, inset: (x: 10pt, y: 6pt), width: 100%, above: 8pt)[
    #text(size: 8.5pt, fill: expense)[#data.missing_note]
  ]
}

#v(8pt)
#let delta-color = if data.kpis.balance_delta_positive { income } else { expense }
#let delta-fill = if data.kpis.balance_delta_positive { income-container } else { expense-container }
#let delta-symbol = if data.kpis.balance_delta_positive { "▲" } else { "▼" }
#let count-note(count) = text(size: 7.5pt, fill: on-variant)[#data.labels.operations_count #count]
#grid(
  columns: (1fr, 1fr, 1fr, 1fr),
  gutter: 8pt,
  kpi([#data.labels.opening_balance], [#data.kpis.opening_balance]),
  kpi([#data.labels.income], [#money(data.kpis.income, color: income)], note: count-note(data.kpis.income_count)),
  kpi([#data.labels.expenses], [#money(data.kpis.expenses, color: expense)], note: count-note(data.kpis.expense_count)),
  kpi(
    [#data.labels.final_balance],
    [#data.kpis.final_balance],
    note: box(fill: delta-fill, radius: 4pt, inset: (x: 5pt, y: 2.5pt))[
      #text(size: 7.2pt, fill: delta-color)[#delta-symbol #data.kpis.balance_delta]
    ],
  ),
)

#v(8pt)
#capital-dynamics(data.capital_dynamics)

#let monthly-table = {
  let cells = data.monthly.map(row => (
    [#row.month],
    [#money(row.income, color: income)],
    [#money(row.expenses, color: expense)],
    [#money(row.net, color: if row.net_positive { income } else { expense })],
  )).flatten()
  styled-table(
    columns: (1.2fr, 1fr, 1fr, 1fr),
    align: (left, right, right, right),
    table.header([#data.labels.month], [#data.labels.income], [#data.labels.expenses], [#data.labels.net]),
    ..cells,
  )
}
#let tags-table = {
  let cells = data.tags.map(row => (
    [#pill(row.tag, fill: primary-container, foreground: on-primary-container)],
    [#row.operations_count],
    [#signed(row.amount)],
  )).flatten()
  styled-table(
    columns: (1fr, auto, auto),
    align: (left, right, right),
    table.header([#data.labels.tag], [#data.labels.operations], [#data.labels.amount]),
    ..cells,
  )
}

#if data.monthly.len() > 0 and data.tags.len() > 0 {
  grid(
    columns: (1.4fr, 1fr),
    gutter: 12pt,
    [#section-title(data.labels.by_month) #monthly-table],
    [#section-title(data.labels.tags) #tags-table],
  )
} else if data.monthly.len() > 0 {
  section-title(data.labels.by_month)
  monthly-table
} else if data.tags.len() > 0 {
  section-title(data.labels.tags)
  tags-table
}

#if data.debts.len() > 0 {
  section-title(data.labels.debts)
  let debt-cells = data.debts.map(debt => (
    [#debt.contact], [#debt.kind], [#debt.status], [#debt.currency],
    [#debt.total], [#debt.remaining], [#progress(debt.progress_percent / 100, [#debt.progress_label])],
  )).flatten()
  styled-table(
    columns: (2fr, 1fr, 1fr, 0.8fr, 1.2fr, 1.2fr, 1.5fr),
    align: (left, left, left, left, right, right, left),
    table.header([#data.labels.contact], [#data.labels.kind], [#data.labels.status], [#data.labels.currency], [#data.labels.total], [#data.labels.remaining], [#data.labels.progress]),
    ..debt-cells,
  )
}

#if data.grouped {
  section-title(data.labels.categories)
  if data.categories.len() == 0 {
    text(fill: on-variant)[#data.labels.no_operations]
  } else {
    let category-cells = data.categories.map(row => (
      [#row.category], [#row.operations_count], [#signed(row.amount)],
    )).flatten()
    styled-table(
      columns: (2fr, 1fr, 1.4fr),
      align: (left, right, right),
      table.header([#data.labels.category], [#data.labels.operations], [#data.labels.amount]),
      ..category-cells,
    )
  }
} else {
  section-title(data.labels.operations)
  if data.operations.len() == 0 {
    text(fill: on-variant)[#data.labels.no_operations]
  } else {
    let operation-cells = data.operations.map(row => (
      [#row.date],
      [#kind-pill(row.kind, row.type_label)],
      [#row.category],
      [#operation-detail(row.tags, row.note)],
      [#money(row.amount, color: kind-color(row.kind))],
    )).flatten()
    styled-table(
      columns: (1fr, 1.3fr, 2fr, 2.4fr, 1.3fr),
      align: (left + horizon, left + horizon, left + horizon, left + horizon, right + horizon),
      table.header([#data.labels.date], [#data.labels.type], [#data.labels.category], [#data.labels.tags_note], [#data.labels.amount]),
      ..operation-cells,
    )
  }
}

#if data.transfers.len() > 0 {
  section-title(data.labels.transfers)
  let transfer-cells = data.transfers.map(row => (
    [#row.transfer_id], [#row.date], [#row.from_wallet], [#row.source_amount],
    [#row.to_wallet], [#row.target_amount],
    [#row.historical_rate], [#row.commission], [#pill(row.status, fill: income-container, foreground: income)], [#row.note],
  )).flatten()
  styled-table(
    columns: (0.6fr, 0.9fr, 2fr, 1.35fr, 2fr, 1.35fr, 0.9fr, 1.1fr, 0.9fr, 1.5fr),
    align: (left, left, left, right, left, right, right, left, left, left),
    table.header([#data.labels.id], [#data.labels.date], [#data.labels.from], [#data.labels.sent], [#data.labels.to], [#data.labels.received], [#data.labels.rate], [#data.labels.commission], [#data.labels.status], [#data.labels.note]),
    ..transfer-cells,
  )
}
