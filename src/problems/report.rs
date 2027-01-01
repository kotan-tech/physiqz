//! A solved problem as text for the terminal, as Markdown or as LaTeX, in English or Turkish.

use crate::core::error::{err, Result};
use serde_json::Value;
use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    Tr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Text,
    Markdown,
    Latex,
}

impl Language {
    pub fn new(code: &str) -> Result<Language> {
        match code.to_lowercase().split(['_', '-', '.']).next() {
            Some("en") => Ok(Language::En),
            Some("tr") => Ok(Language::Tr),
            _ => err(format!("the topics are written in en and tr, not in '{code}'")),
        }
    }

    pub fn of(self, name: &Value) -> &str {
        name[if self == Language::En { "en" } else { "tr" }].as_str().unwrap_or_default()
    }

    fn say(self, en: &'static str, tr: &'static str) -> &'static str {
        if self == Language::En { en } else { tr }
    }
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

/// Units such as `kg m^2/s` upright in LaTeX.
fn value(q: &Value, form: Form) -> String {
    let t = text(&q["text"]);
    let (number, unit) = t.split_once(' ').unwrap_or((t.trim_end_matches('°'), if t.ends_with('°') { "°" } else { "" }));
    if form == Form::Text {
        return t.replace('*', "·");
    }
    let number = match number.split_once('e') {
        Some((m, p)) => format!("{m} \\times 10^{{{p}}}"),
        None => number.into(),
    };
    let unit = latex_unit(unit);
    if unit.is_empty() { number } else { format!("{number}{unit}") }
}

pub fn latex_unit(unit: &str) -> String {
    match unit {
        "" => return String::new(),
        "°" => return "^{\\circ}".into(),
        _ => {}
    }
    let mut out = String::from("\\,\\mathrm{");
    let mut chars = unit.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' => out.push_str("\\,"),
            '%' => out.push_str("\\%"),
            'µ' | 'μ' => out.push_str("\\mu "),
            '^' => {
                out.push_str("^{");
                while let Some(d) = chars.next_if(|d| d.is_ascii_digit() || *d == '-') {
                    out.push(d);
                }
                out.push('}');
            }
            c => out.push(c),
        }
    }
    out.push('}');
    out.replace("ohm", "\\Omega")
}

/// The problem and its solutions; `solution` false leaves the steps and the answers out.
pub fn render(v: &Value, form: Form, language: Language, solution: bool) -> String {
    let l = language;
    let mut body = String::new();
    let math = |t: &str| match form {
        Form::Text => t.to_string(),
        _ => format!("${t}$"),
    };
    let head = |out: &mut String, level: usize, t: &str| {
        let _ = match form {
            Form::Text if level == 1 => writeln!(out, "{t}"),
            Form::Text => writeln!(out, "\n{t}"),
            Form::Markdown => writeln!(out, "{}{} {t}\n", if level == 1 { "" } else { "\n" }, "#".repeat(level)),
            Form::Latex => writeln!(out, "\n\\{}section*{{{t}}}", if level == 1 { "" } else { "sub" }),
        };
    };
    let item = |out: &mut String, t: &str| {
        let _ = match form {
            Form::Text => writeln!(out, "  {t}"),
            Form::Markdown => writeln!(out, "- {t}"),
            Form::Latex => writeln!(out, "\\item {t}"),
        };
    };
    let begin = |out: &mut String| if form == Form::Latex { out.push_str("\\begin{itemize}\n") };
    let end = |out: &mut String| if form == Form::Latex { out.push_str("\\end{itemize}\n") };
    let symbol = |q: &Value| if form == Form::Text { text(&q["key"]).to_string() } else { text(&q["symbol"]).to_string() };
    let quantity = |q: &Value| {
        let extra = if let (Some(a), Form::Text) = (q["also"].as_str(), form) { format!(" = {a}") } else { String::new() };
        format!("{}  {}", math(&format!("{} = {}{extra}", symbol(q), value(q, form))), l.of(&q["name"]))
    };
    let name = |f: &Value| text(&f[if form == Form::Text { "text" } else { "latex" }]).to_string();

    let titles: Vec<&str> = list(&v["topics"]).iter().map(|t| l.of(&t["title"])).collect();
    head(&mut body, 1, &if titles.is_empty() { l.say("Problem", "Soru").to_string() } else { titles.join(" + ") });
    head(&mut body, 2, l.say("Given", "Verilenler"));
    begin(&mut body);
    for q in list(&v["given"]) {
        item(&mut body, &quantity(q));
    }
    for q in list(&v["assumed"]) {
        item(&mut body, &format!("{} {}", quantity(q), l.say("(usual value)", "(alışılmış değer)")));
    }
    for q in list(&v["dropped"]) {
        item(&mut body, &format!("{} {}", quantity(q), l.say("(drops out: any value gives the same answer)", "(sadeleşir: hangi değer alınsa sonuç aynı)")));
    }
    end(&mut body);
    head(&mut body, 2, l.say("Asked", "İstenen"));
    begin(&mut body);
    for q in list(&v["solutions"][0]["answers"]) {
        item(&mut body, &format!("{}  {}", math(&symbol(q)), l.of(&q["name"])));
    }
    end(&mut body);
    if solution {
        let all = list(&v["solutions"]);
        for (n, s) in all.iter().enumerate() {
            let t = l.say("Solution", "Çözüm");
            head(&mut body, 2, &if all.len() > 1 { format!("{t} {}", n + 1) } else { t.into() });
            for (k, step) in list(&s["steps"]).iter().enumerate() {
                steps(&mut body, k + 1, step, form, l, &name, &symbol, &math);
            }
            let _ = writeln!(body);
            begin(&mut body);
            for q in list(&s["answers"]) {
                let extra = q["also"].as_str().map(|a| format!("  ({a})")).unwrap_or_default();
                let t = format!("{} = {}", symbol(q), value(q, form));
                item(&mut body, &match form {
                    Form::Text => format!("→ {t}{extra}"),
                    Form::Markdown => format!("**${t}$**{extra}"),
                    Form::Latex => format!("$\\boxed{{{t}}}$"),
                });
            }
            end(&mut body);
        }
        let mut remarks: Vec<String> = Vec::new();
        for c in list(&v["conflicts"]) {
            remarks.push(format!("{} {}", l.say("The givens contradict", "Verilenler şu denklemle çelişiyor:"), math(&name(&c["equation"]))));
        }
        let unused: Vec<&str> = list(&v["unused"]).iter().map(text).collect();
        if !unused.is_empty() {
            remarks.push(format!("{} {}", l.say("Not needed:", "Gerekmeyen veri:"), unused.join(", ")));
        }
        let others: Vec<&str> = list(&v["others"]).iter().map(|t| text(&t["id"])).collect();
        if !others.is_empty() {
            remarks.push(format!("{} {}", l.say("Other topics that fit:", "Uyan başka konular:"), others.join(", ")));
        }
        if !remarks.is_empty() && form != Form::Latex {
            head(&mut body, 2, l.say("Remarks", "Notlar"));
            remarks.iter().for_each(|r| item(&mut body, r));
        }
    }
    if form == Form::Latex {
        let babel = l.say("english", "turkish");
        return format!("\\documentclass{{article}}\n\\usepackage[{babel}]{{babel}}\n\\usepackage{{amsmath}}\n\\begin{{document}}\n{body}\n\\end{{document}}\n");
    }
    body
}

#[allow(clippy::too_many_arguments)]
fn steps(
    out: &mut String,
    k: usize,
    step: &Value,
    form: Form,
    l: Language,
    name: &dyn Fn(&Value) -> String,
    symbol: &dyn Fn(&Value) -> String,
    math: &dyn Fn(&str) -> String,
) {
    let result = &step["result"];
    let what = l.of(&result["name"]);
    let uses = list(&step["equations"]);
    let answer = format!("{} = {}", symbol(result), value(result, form));
    let notes: Vec<&str> = uses.iter().map(|e| l.of(&e["note"])).filter(|n| !n.is_empty()).collect();
    let note = if notes.is_empty() { String::new() } else { format!(" ({})", notes.join("; ")) };
    let mut lines: Vec<String> = uses.iter().map(name).collect();
    for e in list(&step["eliminated"]) {
        let text = format!("{} = {}", if form == Form::Text { text(&e["key"]) } else { text(&e["symbol"]) }, name(e));
        if !lines.contains(&text) {
            lines.push(text);
        }
    }
    if !step["joined"].is_null() {
        lines.push(name(&step["joined"]));
    }
    if step["formula"].is_null() {
        if form == Form::Text {
            lines.push(answer.clone());
        }
    } else {
        let solved = format!("{} = {}", symbol(result), name(&step["formula"]));
        if !lines.contains(&solved) {
            lines.push(solved);
        }
        lines.push(format!("{} = {}", symbol(result), name(&step["numbers"])));
        lines.push(answer.clone());
    }
    let together = match (uses.len() > 1, step["formula"].is_null()) {
        (true, true) => l.say(": these hold together, solved numerically", ": bu denklemler birlikte, sayısal olarak çözülür"),
        (true, false) => l.say(": these hold together", ": bu denklemler birlikte çözülür"),
        (false, true) => l.say(": solved numerically", ": sayısal olarak çözülür"),
        _ => "",
    };
    let _ = match form {
        Form::Text => writeln!(out, "  {k}. {what}{note}{together}"),
        Form::Markdown => writeln!(out, "{k}. {what}{note}{together}\n"),
        Form::Latex => writeln!(out, "\\paragraph{{{k}.}} {what}{note}{together}"),
    };
    if form != Form::Text && step["formula"].is_null() {
        lines.push(answer);
    }
    for t in lines {
        let _ = match form {
            Form::Text => writeln!(out, "       {t}"),
            Form::Markdown => writeln!(out, "   {}\n", math(&t)),
            Form::Latex => writeln!(out, "\\[ {t} \\]"),
        };
    }
}
