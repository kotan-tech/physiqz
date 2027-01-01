//! Command line: `physiqz` and its short name `pqz`.

use crate::api;
use crate::core::error::{err, Error, Result};
use crate::core::model::find;
use crate::core::ode::Method;
use crate::core::scenario::{Scenario, Spacing, Sweep, Uncertainty, Value as Param, FORMAT};
use crate::core::{analysis, constants, quantities};
use crate::models;
use clap::{Args, Parser, Subcommand, ValueEnum};
use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::Path;

#[derive(Parser)]
#[command(name = "physiqz", bin_name = "physiqz", version, about = "Physics simulation engine")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the models, or describe one
    Models { model: Option<String> },
    /// Write a scenario file with every parameter of a model, or an example setup
    New {
        /// Name of a model, or 'setup' for an assembly of parts
        model: String,
        /// File to create; printed if omitted
        #[arg(short, long)]
        output: Option<String>,
        /// Overwrite an existing file
        #[arg(long)]
        force: bool,
    },
    /// Check a scenario without running it
    Check { source: String },
    /// Simulate a scenario file or a model
    Run(Common),
    /// Vary one parameter over a range
    Sweep {
        #[command(flatten)]
        common: Common,
        /// Parameter to vary; replaces the [sweep] section
        #[arg(long, requires_all = ["from", "to"])]
        over: Option<String>,
        #[arg(long, requires = "over", allow_hyphen_values = true)]
        from: Option<String>,
        #[arg(long, requires = "over", allow_hyphen_values = true)]
        to: Option<String>,
        #[arg(long, requires = "over", default_value_t = 21)]
        steps: usize,
        /// Logarithmic spacing
        #[arg(long, requires = "over")]
        log: bool,
    },
    /// Propagate the uncertainties of the parameters (Monte Carlo)
    Uncertainty {
        #[command(flatten)]
        common: Common,
        /// Number of random draws
        #[arg(long)]
        draws: Option<usize>,
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Check every model against exact solutions and conservation laws
    Validate {
        /// Print a Markdown report
        #[arg(long)]
        markdown: bool,
    },
    /// The cores and the laws each of them owns
    Cores,
    /// The common dictionary of quantities, units and signs
    Quantities,
    /// Physical constants
    Constants { symbol: Option<String> },
    /// Convert a quantity, for example: convert "90 km/h" m/s
    Convert {
        #[arg(allow_hyphen_values = true)]
        quantity: String,
        unit: String,
    },
}

#[derive(Args)]
struct Common {
    /// Scenario file (.toml or .json), or the name of a model
    source: String,
    /// Change a parameter, for example --set angle="30 deg" (repeatable)
    #[arg(short, long = "set", value_name = "NAME=VALUE")]
    set: Vec<String>,
    /// Simulated time, for example "10 s"
    #[arg(long)]
    duration: Option<String>,
    /// Number of output rows
    #[arg(long)]
    samples: Option<usize>,
    #[arg(long, value_enum)]
    method: Option<MethodArg>,
    /// Relative tolerance of dopri5
    #[arg(long)]
    rtol: Option<f64>,
    /// Step of the fixed-step methods; greatest step of dopri5
    #[arg(long)]
    step: Option<String>,
    /// Save the data as .csv or .json
    #[arg(short, long)]
    output: Option<String>,
    /// Print the full result as JSON
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum MethodArg {
    Dopri5,
    Rk4,
    Verlet,
    Yoshida4,
}

/// Files and terminal of the machine the command line runs on. WebAssembly has none of its own.
pub trait Host {
    fn read(&self, path: &str) -> std::result::Result<String, String>;
    fn write(&self, path: &str, text: &str) -> std::result::Result<(), String>;
    fn is_file(&self, path: &str) -> bool;
    fn print(&self, text: &str);
    fn print_error(&self, text: &str);
    fn print_usage(&self, e: &clap::Error) {
        let text = e.render().to_string();
        if e.use_stderr() { self.print_error(&text) } else { self.print(&text) }
    }
}

struct Native;

impl Host for Native {
    fn read(&self, path: &str) -> std::result::Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| e.to_string())
    }
    fn write(&self, path: &str, text: &str) -> std::result::Result<(), String> {
        std::fs::write(path, text).map_err(|e| e.to_string())
    }
    fn is_file(&self, path: &str) -> bool {
        Path::new(path).is_file()
    }
    fn print(&self, text: &str) {
        use std::io::Write;
        // A closed pipe (`physiqz ... | head`) is not an error.
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
    }
    fn print_error(&self, text: &str) {
        eprint!("{text}");
    }
    fn print_usage(&self, e: &clap::Error) {
        let _ = e.print();
    }
}

/// Run the command line and return the exit code.
pub fn run(args: impl IntoIterator<Item = impl Into<OsString> + Clone>) -> i32 {
    run_on(&Native, args)
}

pub fn run_on(host: &dyn Host, args: impl IntoIterator<Item = impl Into<OsString> + Clone>) -> i32 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            host.print_usage(&e);
            return e.exit_code();
        }
    };
    match execute(host, cli.command) {
        Ok((text, ok)) => {
            host.print(&text);
            i32::from(!ok)
        }
        Err(e) => {
            host.print_error(&format!("error: {e}\n"));
            1
        }
    }
}

fn execute(host: &dyn Host, command: Command) -> Result<(String, bool)> {
    let text = match command {
        Command::Models { model: None } => {
            table(models().iter().map(|m| vec![m.info().id.into(), m.info().title.into()]).collect())
        }
        Command::Models { model: Some(id) } => describe(&id)?,
        Command::New { model, output, force } => {
            let text = api::template(&model)?;
            match output {
                None => text,
                Some(path) if host.is_file(&path) && !force => {
                    return err(format!("{path} exists; use --force to overwrite it"));
                }
                Some(path) => save(host, &path, &text)?,
            }
        }
        Command::Check { source } => {
            api::check(&read(host, &source)?)?;
            format!("{source}: OK\n")
        }
        Command::Run(common) => simulate(host, &common)?,
        Command::Sweep { common, over, from, to, steps, log } => {
            let mut scenario = common.scenario(host)?;
            if let (Some(parameter), Some(from), Some(to)) = (over, from, to) {
                let spacing = if log { Spacing::Log } else { Spacing::Linear };
                let (from, to) = (Param::Text(from), Param::Text(to));
                scenario.sweep = Some(Sweep { parameter, from, to, steps, spacing });
            }
            if scenario.sweep.is_none() {
                return err("nothing to vary: use --over NAME --from A --to B, or a [sweep] section");
            }
            sweep(host, &common, &scenario)?
        }
        Command::Uncertainty { common, draws, seed } => {
            let mut scenario = common.scenario(host)?;
            let mut spec = scenario.uncertainty.take().unwrap_or_default();
            spec = Uncertainty { samples: draws.unwrap_or(spec.samples), seed: seed.unwrap_or(spec.seed) };
            scenario.uncertainty = Some(spec);
            uncertainty(host, &common, &scenario)?
        }
        Command::Validate { markdown } => return validation(markdown),
        Command::Cores => list_cores(),
        Command::Quantities => table(
            quantities::QUANTITIES.iter().map(|q| vec![q.name.into(), unit(q.unit).into(), q.meaning.into()]).collect(),
        ),
        Command::Constants { symbol } => list_constants(symbol.as_deref())?,
        Command::Convert { quantity, unit } => {
            format!("{} {unit}\n", number(api::convert(&quantity, &unit)?))
        }
    };
    Ok((text, true))
}

fn read(host: &dyn Host, path: &str) -> Result<String> {
    host.read(path).map_err(|e| Error(format!("cannot read {path}: {e}")))
}

fn save(host: &dyn Host, path: &str, text: &str) -> Result<String> {
    host.write(path, text).map_err(|e| Error(format!("cannot write {path}: {e}")))?;
    Ok(format!("saved {path}\n"))
}

impl Common {
    fn scenario(&self, host: &dyn Host) -> Result<Scenario> {
        let is_file = host.is_file(&self.source)
            || self.source.ends_with(".toml")
            || self.source.ends_with(".json");
        let mut s = if is_file {
            Scenario::parse(&read(host, &self.source)?).map_err(|e| Error(format!("{}: {e}", self.source)))?
        } else {
            Scenario::parse(&format!("format = {FORMAT}\nmodel = {:?}", self.source))?
        };
        s.model = crate::problem(&s)?.id().into();
        for pair in &self.set {
            let Some((name, value)) = pair.split_once('=') else {
                return err(format!("'{pair}' is not NAME=VALUE"));
            };
            s.parameters.insert(name.trim().into(), Param::Text(value.trim().into()));
        }
        if self.duration.is_some() {
            s.solver.duration.clone_from(&self.duration);
        }
        if self.step.is_some() {
            s.solver.step.clone_from(&self.step);
        }
        if let Some(n) = self.samples {
            s.solver.samples = n;
        }
        if let Some(r) = self.rtol {
            s.solver.rtol = r;
        }
        if let Some(m) = self.method {
            s.solver.method = match m {
                MethodArg::Dopri5 => Method::Dopri5,
                MethodArg::Rk4 => Method::Rk4,
                MethodArg::Verlet => Method::Verlet,
                MethodArg::Yoshida4 => Method::Yoshida4,
            };
        }
        Ok(s)
    }

    /// Print `text`, or JSON with --json, and write the output file if one is wanted.
    fn finish(
        &self,
        host: &dyn Host,
        text: String,
        json: impl Fn() -> Result<serde_json::Value>,
        csv: impl Fn() -> String,
    ) -> Result<String> {
        let pretty = || -> Result<String> {
            serde_json::to_string_pretty(&json()?).map(|s| s + "\n").map_err(|e| Error(e.to_string()))
        };
        let mut note = String::new();
        if let Some(path) = &self.output {
            let extension = Path::new(path).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
            note = save(host, path, &match extension.as_deref() {
                Some("csv") => csv(),
                Some("json") => pretty()?,
                _ => return err("the output file must end in .csv or .json"),
            })?;
        }
        if self.json {
            host.print_error(&note);
            return pretty();
        }
        Ok(if note.is_empty() { text } else { format!("{text}\n{note}") })
    }
}

fn simulate(host: &dyn Host, common: &Common) -> Result<String> {
    let scenario = common.scenario(host)?;
    let problem = crate::problem(&scenario)?;
    let r = problem.run(&problem.values(), &scenario.settings()?)?;

    let mut out = heading(&scenario, problem.title());
    out += &table(
        r.summary
            .iter()
            .map(|s| vec![s.name.to_string(), number(s.value), unit(&s.unit).into(), s.description.to_string()])
            .collect(),
    );
    out += "\nChecks\n";
    let mut checks: Vec<Vec<String>> = Vec::new();
    if let Some(e) = r.checks.exact_solution_error {
        checks.push(vec!["difference from exact solution".into(), format!("{e:.1e}")]);
    }
    for d in &r.checks.conserved {
        checks.push(vec![format!("drift of {}", d.name), format!("{:.1e}", d.max_relative_drift)]);
    }
    if checks.is_empty() {
        out += "  no exact solution or conserved quantity for these parameters\n";
    }
    out += &table(checks);
    out += &notes(&r.warnings);
    let end = r.columns[0].values.last().copied().unwrap_or(0.0);
    let _ = writeln!(
        out,
        "\n{} rows up to t = {} s, {} steps, {} evaluations",
        r.columns[0].values.len(),
        number(end),
        r.solver.steps,
        r.solver.evaluations
    );
    let text = json_text(&scenario)?;
    common.finish(host, out, || api::run(&text), || {
        csv(r.columns.iter().map(|c| (c.name.as_ref(), c.unit.as_ref(), c.values.as_slice())).collect())
    })
}

fn sweep(host: &dyn Host, common: &Common, scenario: &Scenario) -> Result<String> {
    let problem = crate::problem(scenario)?;
    let r = analysis::sweep(problem.as_ref(), scenario)?;
    let series: Vec<&analysis::Series> = std::iter::once(&r.parameter).chain(&r.summary).collect();
    let mut rows = vec![series.iter().map(|s| format!("{} [{}]", s.name, s.unit)).collect::<Vec<_>>()];
    rows.extend(
        (0..r.parameter.values.len()).map(|k| series.iter().map(|s| number(s.values[k])).collect()),
    );
    let out = heading(scenario, problem.title()) + &table(rows) + &notes(&r.warnings);
    let text = json_text(scenario)?;
    common.finish(host, out, || api::sweep(&text), || {
        csv(series.iter().map(|s| (s.name.as_ref(), s.unit.as_ref(), s.values.as_slice())).collect())
    })
}

fn uncertainty(host: &dyn Host, common: &Common, scenario: &Scenario) -> Result<String> {
    let problem = crate::problem(scenario)?;
    let r = analysis::uncertainty(problem.as_ref(), scenario)?;
    let header = ["quantity", "nominal", "mean", "std_dev", "2.5 %", "97.5 %", "unit"];
    let mut rows = vec![header.map(String::from).to_vec()];
    rows.extend(r.summary.iter().map(|s| {
        let mut row = vec![s.name.to_string()];
        row.extend([s.nominal, s.mean, s.std_dev, s.low, s.high].map(number));
        row.push(s.unit.to_string());
        row
    }));
    let mut out = heading(scenario, problem.title()) + &table(rows.clone()) + &notes(&r.warnings);
    let _ = writeln!(out, "\n{} draws, seed {}", r.samples, r.seed);
    let text = json_text(scenario)?;
    common.finish(host, out, || api::uncertainty(&text), || {
        rows.iter().map(|row| row.join(",") + "\n").collect()
    })
}

fn json_text(scenario: &Scenario) -> Result<String> {
    serde_json::to_string(scenario).map_err(|e| Error(e.to_string()))
}

fn validation(markdown: bool) -> Result<(String, bool)> {
    let checks = crate::validate()?;
    let failed = checks.iter().filter(|c| !c.passed).count();
    let mut out = String::new();
    if markdown {
        let _ = writeln!(
            out,
            "# Validation report\n\nphysiqz {}, dopri5, rtol 1e-9. Errors are relative.\n\n\
             | Model | Case | Checked against | Error | Tolerance | Result |\n|---|---|---|---|---|---|",
            crate::VERSION
        );
    }
    let mut rows = Vec::new();
    for c in &checks {
        let row = vec![
            c.model.to_string(),
            c.case.to_string(),
            c.against.to_string(),
            format!("{:.1e}", c.error),
            format!("{:.0e}", c.tolerance),
            if c.passed { "pass" } else { "FAIL" }.into(),
        ];
        if markdown {
            let _ = writeln!(out, "| {} |", row.join(" | "));
        } else {
            rows.push(row);
        }
    }
    out += &table(rows);
    let _ = writeln!(out, "\n{} checks, {failed} failed", checks.len());
    Ok((out, failed == 0))
}

fn list_cores() -> String {
    let mut out = String::new();
    for c in crate::cores() {
        let _ = writeln!(out, "{}  {}", c.id, c.title);
        for law in c.owns {
            let _ = writeln!(out, "  owns: {law}");
        }
        for v in c.validity {
            let _ = writeln!(out, "  valid for: {v}");
        }
    }
    out
}

fn list_constants(symbol: Option<&str>) -> Result<String> {
    let list: Vec<_> = match symbol {
        None => constants::CONSTANTS.iter().collect(),
        Some(s) => match constants::find(s) {
            Some(c) => vec![c],
            None => return err(format!("unknown constant '{s}'; run 'physiqz constants' for the list")),
        },
    };
    Ok(table(
        list.into_iter()
            .map(|c| {
                let sigma = if c.uncertainty == 0.0 {
                    "exact".into()
                } else {
                    format!("+/- {:.1e}", c.uncertainty)
                };
                vec![c.symbol.into(), format!("{:e}", c.value), sigma, unit(c.unit).into(), c.name.into(), c.source.into()]
            })
            .collect(),
    ))
}

fn describe(id: &str) -> Result<String> {
    let model = find(&models(), id)?;
    let i = model.info();
    let mut out = format!("{}\n{}\n", i.id, i.title);
    let mut section = |title: &str, body: String| {
        if !body.is_empty() {
            let _ = write!(out, "\n{title}\n{body}");
        }
    };
    let lines = |list: &[&str]| list.iter().map(|l| format!("  {l}\n")).collect::<String>();
    section("Equations", lines(i.equations));
    section(
        "Parameters (name, default, allowed, meaning)",
        table(
            i.params
                .iter()
                .map(|p| vec![p.name.into(), p.default.into(), p.range.describe(), p.doc.into()])
                .collect(),
        ),
    );
    let columns = i.states.iter().chain(i.derived);
    section(
        "Columns",
        table(columns.map(|f| vec![f.0.into(), unit(f.1).into(), f.2.into()]).collect()),
    );
    section("Events", lines(model.events()));
    section("Assumptions", lines(i.assumptions));
    section("References", lines(i.references));
    Ok(out)
}

fn heading(scenario: &Scenario, title: &str) -> String {
    format!("{}  ({})\n\n", scenario.title.as_deref().unwrap_or(title), scenario.model)
}

fn notes(warnings: &[String]) -> String {
    if warnings.is_empty() {
        return String::new();
    }
    format!("\nWarnings\n{}", warnings.iter().map(|w| format!("  {w}\n")).collect::<String>())
}

fn unit(u: &str) -> &str {
    if u == "1" { "" } else { u }
}

/// Eight significant digits, without trailing zeros.
fn number(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    if !x.is_finite() {
        return "-".into();
    }
    let trim = |s: &str| {
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.into() }
    };
    let scientific = format!("{x:.7e}");
    let (mantissa, exponent) = scientific.split_once('e').expect("scientific notation");
    let e: i32 = exponent.parse().expect("an exponent");
    if (-4..8).contains(&e) {
        trim(&format!("{x:.*}", (7 - e) as usize))
    } else {
        format!("{}e{e}", trim(mantissa))
    }
}

fn table(rows: Vec<Vec<String>>) -> String {
    let mut widths: Vec<usize> = Vec::new();
    for row in &rows {
        for (i, cell) in row.iter().enumerate() {
            let n = cell.chars().count();
            if i < widths.len() { widths[i] = widths[i].max(n) } else { widths.push(n) }
        }
    }
    rows.iter()
        .map(|row| {
            let line: String =
                row.iter().zip(&widths).map(|(c, w)| format!("  {c:<w$}")).collect();
            line.trim_end().to_string() + "\n"
        })
        .collect()
}

/// Full precision: every number reads back to the same value.
fn csv(columns: Vec<(&str, &str, &[f64])>) -> String {
    let header: Vec<String> = columns.iter().map(|(n, u, _)| format!("{n} [{u}]")).collect();
    let mut out = header.join(",") + "\n";
    for k in 0..columns.first().map_or(0, |c| c.2.len()) {
        for (i, (_, _, v)) in columns.iter().enumerate() {
            let x = v[k];
            let sep = if i == 0 { "" } else { "," };
            let _ = if !x.is_finite() {
                write!(out, "{sep}")
            } else if x == 0.0 || (1e-4..1e15).contains(&x.abs()) {
                write!(out, "{sep}{x}")
            } else {
                write!(out, "{sep}{x:e}")
            };
        }
        out.push('\n');
    }
    out
}
