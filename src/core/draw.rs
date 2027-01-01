//! Figures as SVG and as LaTeX (pgfplots), without any other program.

use super::error::{err, hint, Result};
use super::question::xml;
use super::sim::{Column, Run};
use super::study::MapResult;
use std::fmt::Write as _;

const COLOURS: [&str; 8] = ["#1f5fb4", "#c0332b", "#0b7a5b", "#8a5a00", "#6a3d9a", "#00798c", "#b0487b", "#4d4d4d"];
const FONT: &str = "font-family=\"Helvetica, Arial, sans-serif\"";

/// The columns to draw: the named ones, or those that belong together with the first.
fn choose<'a>(run: &'a Run, names: &[String]) -> Result<Vec<&'a Column>> {
    let find = |n: &String| {
        run.columns.iter().find(|c| c.name == n.as_str()).ok_or_else(|| {
            super::error::Error(format!("there is no column '{n}'{}", hint(n, run.columns.iter().map(|c| c.name.as_ref()))))
        })
    };
    if !names.is_empty() {
        return names.iter().map(find).collect();
    }
    let first = &run.columns[1];
    Ok(run.columns[1..].iter().filter(|c| c.unit == first.unit).take(COLOURS.len()).collect())
}

fn axis<'a>(run: &'a Run, name: Option<&str>) -> Result<&'a Column> {
    Ok(choose(run, &[name.unwrap_or("t").to_string()])?[0])
}

fn label(c: &Column) -> String {
    if c.unit == "1" { c.name.to_string() } else { format!("{} [{}]", c.name, c.unit) }
}

fn range(columns: &[&Column]) -> (f64, f64) {
    let all = columns.iter().flat_map(|c| &c.values).filter(|v| v.is_finite());
    let (a, b) = all.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    if a > b {
        (0.0, 1.0)
    } else if a == b {
        (a - a.abs().max(1.0) * 0.5, b + b.abs().max(1.0) * 0.5)
    } else {
        (a, b)
    }
}

/// Round marks between a and b, about `n` of them.
fn ticks(a: f64, b: f64, n: f64) -> Vec<f64> {
    let raw = (b - a) / n;
    let base = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * base).find(|s| *s >= raw).unwrap_or(raw);
    let first = (a / step - 1e-9).ceil() as i64;
    (first..).map(|k| k as f64 * step).take_while(|v| *v <= b + 1e-9 * step).collect()
}

fn mark(x: f64) -> String {
    let r: f64 = format!("{x:.5e}").parse().unwrap_or(x);
    if r != 0.0 && !(1e-3..1e5).contains(&r.abs()) { format!("{r:e}") } else { format!("{r}") }
}

/// Columns over `x` (time if none is named); one field below the other for each unit.
pub fn svg(run: &Run, title: &str, x: Option<&str>, names: &[String]) -> Result<String> {
    let x = axis(run, x)?;
    let columns = choose(run, names)?;
    let mut fields: Vec<(&str, Vec<&Column>)> = Vec::new();
    for c in columns {
        match fields.iter_mut().find(|f| f.0 == c.unit.as_ref()) {
            Some(f) => f.1.push(c),
            None => fields.push((c.unit.as_ref(), vec![c])),
        }
    }
    let (left, width, height, gap, top) = (78.0, 560.0, if fields.len() == 1 { 340.0 } else { 210.0 }, 26.0, 56.0);
    let total = top + fields.len() as f64 * (height + gap) + 36.0;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 800 {total}\" {FONT} font-size=\"13\" fill=\"#222\">\n<rect width=\"800\" height=\"{total}\" fill=\"#fff\"/>\n<text x=\"{left}\" y=\"26\" font-size=\"16\" font-weight=\"600\">{}</text>\n",
        xml(title)
    );
    let (x0, x1) = range(&[x]);
    let px = |v: f64| left + width * (v - x0) / (x1 - x0);
    let mut colour = 0;
    for (k, (unit, list)) in fields.iter().enumerate() {
        let (mut y0, mut y1) = range(list);
        let room = 0.05 * (y1 - y0);
        (y0, y1) = (y0 - room, y1 + room);
        let base = top + k as f64 * (height + gap) + height;
        let py = |v: f64| base - height * (v - y0) / (y1 - y0);
        for v in ticks(y0, y1, if fields.len() == 1 { 7.0 } else { 4.0 }) {
            let _ = writeln!(out, "<path d=\"M{left} {0:.1}h{width}\" stroke=\"#ddd\"/><text x=\"{1}\" y=\"{2:.1}\" text-anchor=\"end\">{3}</text>", py(v), left - 8.0, py(v) + 4.5, mark(v));
        }
        for v in ticks(x0, x1, 8.0) {
            let _ = writeln!(out, "<path d=\"M{0:.1} {base}v-{height}\" stroke=\"#eee\"/>", px(v));
            if k + 1 == fields.len() {
                let _ = writeln!(out, "<text x=\"{:.1}\" y=\"{}\" text-anchor=\"middle\">{}</text>", px(v), base + 18.0, mark(v));
            }
        }
        let _ = writeln!(out, "<path d=\"M{left} {}v{height}h{width}\" fill=\"none\" stroke=\"#222\"/>", base - height);
        if *unit != "1" {
            let _ = writeln!(out, "<text x=\"{left}\" y=\"{}\">{}</text>", base - height - 7.0, xml(unit));
        }
        for (i, c) in list.iter().enumerate() {
            let ink = COLOURS[colour % COLOURS.len()];
            colour += 1;
            let mut path = String::new();
            let mut pen = 'M';
            for (a, b) in x.values.iter().zip(&c.values) {
                if a.is_finite() && b.is_finite() {
                    let _ = write!(path, "{pen}{:.2} {:.2}", px(*a), py(*b));
                    pen = 'L';
                } else {
                    pen = 'M';
                }
            }
            let _ = writeln!(out, "<path d=\"{path}\" fill=\"none\" stroke=\"{ink}\" stroke-width=\"1.8\" stroke-linejoin=\"round\"/>");
            let y = base - height + 14.0 + 20.0 * i as f64;
            let _ = writeln!(out, "<path d=\"M{} {}h18\" stroke=\"{ink}\" stroke-width=\"3\"/><text x=\"{}\" y=\"{}\">{}</text>", left + width + 14.0, y - 4.0, left + width + 38.0, y, xml(&c.name));
        }
    }
    let _ = writeln!(out, "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{}</text>\n</svg>", left + width / 2.0, total - 8.0, xml(&label(x)));
    Ok(out)
}

/// The same as a pgfplots picture, to be typeset in the fonts of a paper.
pub fn latex(run: &Run, title: &str, x: Option<&str>, names: &[String]) -> Result<String> {
    let x = axis(run, x)?;
    let columns = choose(run, names)?;
    if columns.iter().any(|c| c.unit != columns[0].unit) {
        return err("a LaTeX figure has one vertical axis; choose columns of the same unit");
    }
    let safe = |s: &str| s.replace('_', "\\_").replace('|', "$|$").replace('%', "\\%").replace('^', "\\^{}");
    let mut out = format!(
        "% \\usepackage{{pgfplots}} \\pgfplotsset{{compat=1.18}}\n\\begin{{tikzpicture}}\n\\begin{{axis}}[width=12cm, height=7.5cm, title={{{}}}, xlabel={{{}}}, ylabel={{{}}}, grid=major, legend pos=outer north east, no markers]\n",
        safe(title),
        safe(&label(x)),
        safe(if columns[0].unit == "1" { "" } else { &columns[0].unit })
    );
    for c in columns {
        out += "\\addplot+[thick] coordinates {";
        for (a, b) in x.values.iter().zip(&c.values).filter(|(a, b)| a.is_finite() && b.is_finite()) {
            let _ = write!(out, " ({a:.6e},{b:.6e})");
        }
        let _ = writeln!(out, " }};\n\\addlegendentry{{{}}}", safe(&c.name));
    }
    Ok(out + "\\end{axis}\n\\end{tikzpicture}\n")
}

/// Regions of a state map, with the lines between them.
pub fn map_svg(m: &MapResult, title: &str) -> String {
    const FILLS: [&str; 10] =
        ["#a9c7ec", "#f2b6a8", "#a8d8c2", "#ecd28f", "#cdb7e3", "#9fd3da", "#e6b3cb", "#c9c9c9", "#d4dd9a", "#f0c6a0"];
    let n = m.x.values.len();
    let (left, top, side) = (78.0, 46.0, 420.0);
    let (x0, x1, y0, y1) = (m.x.values[0], m.x.values[n - 1], m.y.values[0], m.y.values[n - 1]);
    let px = |v: f64| left + side * (v - x0) / (x1 - x0);
    let py = |v: f64| top + side - side * (v - y0) / (y1 - y0);
    let total = top + side + 52.0;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 900 {total}\" {FONT} font-size=\"13\" fill=\"#222\">\n<rect width=\"900\" height=\"{total}\" fill=\"#fff\"/>\n<text x=\"{left}\" y=\"26\" font-size=\"16\" font-weight=\"600\">{}</text>\n<clipPath id=\"c\"><rect x=\"{left}\" y=\"{top}\" width=\"{side}\" height=\"{side}\"/></clipPath>\n<g clip-path=\"url(#c)\">\n",
        xml(title)
    );
    let cell = side / (n - 1) as f64;
    for j in 0..n {
        let mut i = 0;
        while i < n {
            let r = m.cells[j * n + i];
            let end = (i..n).find(|k| m.cells[j * n + k] != r).unwrap_or(n);
            let _ = writeln!(
                out,
                "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{}\"/>",
                left + cell * (i as f64 - 0.5),
                top + side - cell * (j as f64 + 0.5),
                cell * (end - i) as f64 + 0.3,
                cell + 0.3,
                FILLS[r % FILLS.len()]
            );
            i = end;
        }
    }
    for b in &m.borders {
        let _ = writeln!(out, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"1.6\"/>", px(b[0]), py(b[1]));
    }
    let _ = writeln!(out, "</g>\n<rect x=\"{left}\" y=\"{top}\" width=\"{side}\" height=\"{side}\" fill=\"none\" stroke=\"#222\"/>");
    for v in ticks(x0, x1, 6.0) {
        let _ = writeln!(out, "<path d=\"M{0:.1} {1}v5\" stroke=\"#222\"/><text x=\"{0:.1}\" y=\"{2}\" text-anchor=\"middle\">{3}</text>", px(v), top + side, top + side + 19.0, mark(v));
    }
    for v in ticks(y0, y1, 6.0) {
        let _ = writeln!(out, "<path d=\"M{left} {0:.1}h-5\" stroke=\"#222\"/><text x=\"{1}\" y=\"{2:.1}\" text-anchor=\"end\">{3}</text>", py(v), left - 9.0, py(v) + 4.5, mark(v));
    }
    let name = |s: &super::analysis::Series| if s.unit == "1" { s.name.to_string() } else { format!("{} [{}]", s.name, s.unit) };
    let _ = writeln!(out, "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{}</text>", left + side / 2.0, total - 10.0, xml(&name(&m.x)));
    let _ = writeln!(out, "<text transform=\"translate(18 {}) rotate(-90)\" text-anchor=\"middle\">{}</text>", top + side / 2.0, xml(&name(&m.y)));
    for (i, r) in m.regions.iter().enumerate().take(18) {
        let y = top + 12.0 + 22.0 * i as f64;
        let _ = writeln!(out, "<rect x=\"{}\" y=\"{}\" width=\"14\" height=\"14\" fill=\"{}\" stroke=\"#222\" stroke-width=\".5\"/><text x=\"{}\" y=\"{}\">{}</text>", left + side + 22.0, y - 11.0, FILLS[i % FILLS.len()], left + side + 44.0, y + 1.0, xml(&r.label));
    }
    out + "</svg>\n"
}
