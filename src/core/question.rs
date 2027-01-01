//! Exercises with random numbers and worked-out answers, from any scenario.

use super::error::{err, Error, Result};
use super::problem::Problem;
use super::rng::Rng;
use super::scenario::{Scenario, Value};
use super::study::read;
use super::units::{parse_quantity, parse_unit};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vary {
    pub parameter: String,
    pub from: Value,
    pub to: Value,
    /// Drawn values are multiples of this above `from`.
    pub step: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    /// As for [`read`]: a value of the summary, or `column@end`.
    pub quantity: String,
    /// Unit of the answer; SI if left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    /// The exercise in any language; `{name}` stands for the drawn value of a parameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub vary: Vec<Vary>,
    pub ask: Vec<Ask>,
    #[serde(default = "ten")]
    pub count: usize,
    #[serde(default = "one")]
    pub seed: u64,
    /// Accepted relative error of an answer.
    #[serde(default = "two_percent")]
    pub tolerance: f64,
}

fn ten() -> usize {
    10
}
fn one() -> u64 {
    1
}
fn two_percent() -> f64 {
    0.02
}

#[derive(Debug, Clone, Serialize)]
pub struct Answer {
    pub quantity: String,
    pub description: String,
    /// In `unit`.
    pub value: f64,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Exercise {
    pub text: String,
    pub given: Vec<(String, String)>,
    pub answers: Vec<Answer>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Paper {
    pub model: &'static str,
    pub title: String,
    pub tolerance: f64,
    pub exercises: Vec<Exercise>,
}

/// The unit a quantity was written in, as text.
fn unit_of(text: &str) -> &str {
    let end = text.find(|c: char| !(c.is_ascii_digit() || "+-.eE ".contains(c))).unwrap_or(text.len());
    text[end..].trim()
}

pub fn paper(problem: &dyn Problem, scenario: &Scenario) -> Result<Paper> {
    let Some(q) = &scenario.question else { return err("the scenario has no [question] section") };
    if !(1..=1000).contains(&q.count) {
        return err("question 'count' must be from 1 to 1000");
    }
    if q.ask.is_empty() {
        return err("say what to ask for, for example ask = [{ quantity = \"range\" }]");
    }
    let settings = scenario.settings()?;
    let mut drawn = Vec::new();
    for v in &q.vary {
        let index = problem.index(&v.parameter)?;
        let spec = &problem.parameters()[index];
        let unit = unit_of(&v.from.text()).to_string();
        let factor = parse_unit(&unit)?.factor;
        let si = |x: &Value| -> Result<f64> {
            let q = parse_quantity(&x.text())?;
            if q.dim != spec.dim {
                return err(format!("'{}' for '{}' has the dimension {}, expected {}", x.text(), spec.name, q.dim.si(), spec.dim.si()));
            }
            Ok(q.value)
        };
        let (from, to, step) = (si(&v.from)?, si(&v.to)?, si(&v.step)?);
        if !(step > 0.0 && to >= from) {
            return err(format!("the range of '{}' must go upwards in steps greater than 0", spec.name));
        }
        drawn.push((index, from, ((to - from) / step + 1e-9).floor() as u64, step, unit, factor));
    }
    let mut exercises = Vec::new();
    for k in 0..q.count {
        let mut rng = Rng::new(q.seed, k as u64);
        let mut last = None;
        // Values that give no answer, or that cannot be run, are drawn again.
        let made = (0..200).find_map(|_| {
            let mut p = problem.values();
            let mut given = Vec::new();
            for (index, from, most, step, unit, factor) in &drawn {
                let v = from + step * (rng.next_u64() % (most + 1)) as f64;
                p[*index] = v;
                let name = problem.parameters()[*index].name.to_string();
                given.push((name, format!("{} {unit}", digits(v / factor, 6)).trim().to_string()));
            }
            let run = problem.check(&p).and_then(|()| problem.run(&p, &settings));
            let answers = run.and_then(|run| {
                q.ask
                    .iter()
                    .map(|a| {
                        let (value, si) = read(&run, &a.quantity)?;
                        if !value.is_finite() {
                            return err(format!("the run gives no '{}'", a.quantity));
                        }
                        let unit = a.unit.clone().unwrap_or_else(|| if si == "1" { String::new() } else { si.clone() });
                        let (to, from) = (parse_unit(&unit)?, parse_unit(&si)?);
                        if to.dim != from.dim {
                            return err(format!("'{}' is not measured in {unit}", a.quantity));
                        }
                        let about = run.summary.iter().find(|s| s.name == a.quantity);
                        Ok(Answer {
                            quantity: a.quantity.clone(),
                            description: about.map_or(a.quantity.clone(), |s| s.description.to_string()),
                            value: value / to.factor,
                            unit,
                        })
                    })
                    .collect::<Result<Vec<_>>>()
            });
            match answers {
                Ok(answers) => Some((given, answers)),
                Err(e) => {
                    last = Some(e);
                    None
                }
            }
        });
        let Some((given, answers)) = made else {
            return Err(last.unwrap_or_else(|| Error("no exercise could be made".into())));
        };
        let text = match &q.text {
            Some(t) => given.iter().fold(t.clone(), |t, (n, v)| t.replace(&format!("{{{n}}}"), v)),
            None => {
                let list: Vec<String> = given
                    .iter()
                    .map(|(n, v)| {
                        let about = problem.parameters().iter().find(|p| p.name == n.as_str()).map_or("", |p| p.doc.as_ref());
                        format!("{} = {v}", if about.is_empty() { n } else { about })
                    })
                    .collect();
                let find: Vec<&str> = answers.iter().map(|a| a.description.as_str()).collect();
                format!("{}. Given: {}. Find: {}.", problem.title(), list.join("; "), find.join("; "))
            }
        };
        exercises.push(Exercise { text, given, answers });
    }
    Ok(Paper {
        model: problem.id(),
        title: scenario.title.clone().unwrap_or_else(|| problem.title().into()),
        tolerance: q.tolerance,
        exercises,
    })
}

/// `x` with at most `n` significant digits, without an exponent where that is readable.
fn digits(x: f64, n: usize) -> String {
    let rounded: f64 = format!("{:.*e}", n - 1, x).parse().unwrap_or(x);
    if rounded != 0.0 && !(1e-4..1e7).contains(&rounded.abs()) { format!("{rounded:e}") } else { format!("{rounded}") }
}

impl Paper {
    pub fn markdown(&self) -> String {
        let mut out = format!("# {}\n\n", self.title);
        for (i, e) in self.exercises.iter().enumerate() {
            let _ = writeln!(out, "{}. {}", i + 1, e.text);
        }
        out += "\n---\n\n";
        for (i, e) in self.exercises.iter().enumerate() {
            let _ = writeln!(out, "{}. {}", i + 1, e.answer());
        }
        out
    }

    pub fn latex(&self) -> String {
        let mut out = String::from(
            "\\documentclass[11pt,a4paper]{article}\n\\usepackage{fontspec} % compile with lualatex or xelatex\n\\usepackage[margin=25mm]{geometry}\n\\begin{document}\n",
        );
        let _ = writeln!(out, "\\section*{{{}}}\n\\begin{{enumerate}}", tex(&self.title));
        for e in &self.exercises {
            let _ = writeln!(out, "\\item {}", tex(&e.text));
        }
        out += "\\end{enumerate}\n\\newpage\n\\begin{enumerate}\n";
        for e in &self.exercises {
            let _ = writeln!(out, "\\item {}", tex(&e.answer()));
        }
        out + "\\end{enumerate}\n\\end{document}\n"
    }

    /// Numerical questions in the XML format that Moodle imports.
    pub fn moodle(&self) -> String {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<quiz>\n");
        for (i, e) in self.exercises.iter().enumerate() {
            for a in &e.answers {
                let ask = if e.answers.len() > 1 { format!(" ({})", a.description) } else { String::new() };
                let unit = if a.unit.is_empty() { String::new() } else { format!(" [{}]", a.unit) };
                let _ = writeln!(
                    out,
                    "  <question type=\"numerical\">\n    <name><text>{} {}{}</text></name>\n    <questiontext format=\"plain_text\"><text>{}{}{}</text></questiontext>\n    <defaultgrade>1</defaultgrade>\n    <answer fraction=\"100\"><text>{}</text><tolerance>{:e}</tolerance></answer>\n  </question>",
                    xml(&self.title), i + 1, xml(&ask), xml(&e.text), xml(&ask), xml(&unit), digits(a.value, 8), (a.value * self.tolerance).abs().max(1e-9)
                );
            }
        }
        out + "</quiz>\n"
    }
}

impl Exercise {
    fn answer(&self) -> String {
        let one = |a: &Answer| format!("{} = {} {}", a.description, digits(a.value, 4), a.unit).trim().to_string();
        self.answers.iter().map(one).collect::<Vec<_>>().join("; ")
    }
}

pub(crate) fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn tex(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out += "\\textbackslash{}",
            '^' => out += "\\^{}",
            '~' => out += "\\~{}",
            '#' | '$' | '%' | '&' | '_' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}
