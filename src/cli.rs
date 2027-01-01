//! Command line: `physiqz` and its short name `pqz`.

use crate::api;
use crate::core::error::{err, Error, Result};
use crate::core::model::find;
use crate::core::ode::Method;
use crate::core::scenario::{Scenario, Spacing, Sweep, Uncertainty, Value as Param, FORMAT};
use crate::core::{analysis, constants, draw, quantities, question, study};
use crate::models;
use crate::problems::report::{render, Form, Language};
use clap::{Args, Parser, Subcommand, ValueEnum};
use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::Path;

mod desktop;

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
    /// Write a scenario file with every parameter of a model, or an example of a setup or circuit
    New {
        /// Name of a model, 'setup' for an assembly of bodies, or 'circuit'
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
    /// Find the values that give a wanted result
    Solve {
        #[command(flatten)]
        common: Common,
        /// Unknown and where to look for it, for example "angle=0 deg..90 deg" (repeatable)
        #[arg(long, value_name = "NAME=A..B")]
        find: Vec<String>,
        /// Wanted result, for example "range=30 m" or "b.vy@end=-2 m/s" (repeatable)
        #[arg(long, value_name = "QUANTITY=VALUE")]
        target: Vec<String>,
        /// Condition a solution must meet, for example "rope.tension@max < 20 N" (repeatable)
        #[arg(long, value_name = "CONDITION")]
        require: Vec<String>,
        /// Places searched first
        #[arg(long)]
        points: Option<usize>,
    },
    /// Find the values that make a result greatest or smallest
    Optimize {
        #[command(flatten)]
        common: Common,
        #[arg(long, value_name = "QUANTITY", conflicts_with = "minimize")]
        maximize: Option<String>,
        #[arg(long, value_name = "QUANTITY")]
        minimize: Option<String>,
        /// Unknown and where to look for it, for example "angle=0 deg..90 deg" (repeatable)
        #[arg(long, value_name = "NAME=A..B")]
        find: Vec<String>,
        /// Condition to keep, for example "rope.tension@max < 20 N" (repeatable)
        #[arg(long, value_name = "CONDITION")]
        require: Vec<String>,
        /// Places searched first
        #[arg(long)]
        points: Option<usize>,
    },
    /// Show what happens where over two parameters; draws .svg
    Map {
        #[command(flatten)]
        common: Common,
        #[arg(long, value_name = "NAME=A..B")]
        x: Option<String>,
        #[arg(long, value_name = "NAME=A..B")]
        y: Option<String>,
        /// Cells in each direction
        #[arg(long)]
        steps: Option<usize>,
        /// A result whose sign also separates regions, for example "b.vy@end"
        #[arg(long)]
        quantity: Option<String>,
    },
    /// Fit parameters to measured data
    Fit {
        #[command(flatten)]
        common: Common,
        /// CSV file with a column t and columns named as in a run; units in brackets, "x [cm]"
        #[arg(long)]
        data: Option<String>,
        /// Unknown and where to look for it, for example "stiffness=1 N/m..100 N/m" (repeatable)
        #[arg(long, value_name = "NAME=A..B")]
        find: Vec<String>,
    },
    /// Measure chaos: how fast neighbouring starts separate
    Lyapunov(Common),
    /// Draw columns of a run as .svg or .tex
    Plot {
        #[command(flatten)]
        common: Common,
        /// Column on the horizontal axis; time if left out
        #[arg(long)]
        x: Option<String>,
        /// Column to draw (repeatable)
        #[arg(long)]
        y: Vec<String>,
    },
    /// Make exercises with random numbers and answers; saves .md, .tex or Moodle .xml
    Questions {
        #[command(flatten)]
        common: Common,
        /// Drawn parameter with its range and step, for example "speed=10 m/s..30 m/s..1 m/s"
        #[arg(long, value_name = "NAME=A..B..STEP")]
        vary: Vec<String>,
        /// Asked result, with its unit if it is not SI: "range" or "range:cm" (repeatable)
        #[arg(long, value_name = "QUANTITY")]
        ask: Vec<String>,
        #[arg(long)]
        count: Option<usize>,
        #[arg(long)]
        seed: Option<u64>,
        /// The exercise in your words; {speed} stands for the value of the parameter speed
        #[arg(long)]
        text: Option<String>,
        /// Accepted relative error
        #[arg(long)]
        tolerance: Option<f64>,
    },
    /// Topics of textbook problems: list them, search, or describe one
    Topics {
        /// Words to look for, or the name of a topic
        words: Vec<String>,
        /// en or tr
        #[arg(long)]
        lang: Option<String>,
    },
    /// Solve a textbook problem step by step; saves .md, .tex or .json
    Problem {
        /// Topic (see 'topics'), several joined with +; looked for if left out
        topic: Option<String>,
        /// What is given, for example "v0=20 m/s" (repeatable)
        #[arg(short, long, value_name = "NAME=VALUE")]
        given: Vec<String>,
        /// What is asked, for example t or "t in min" (repeatable)
        #[arg(short, long, value_name = "NAME", required = true)]
        find: Vec<String>,
        /// One more equation, for example "F = m*a" (repeatable)
        #[arg(short, long, value_name = "LEFT=RIGHT")]
        equation: Vec<String>,
        /// en or tr
        #[arg(long)]
        lang: Option<String>,
        #[arg(short, long)]
        output: Option<String>,
        /// Print the full result as JSON
        #[arg(long)]
        json: bool,
    },
    /// An exercise of a topic with new numbers
    Practice {
        topic: String,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Show the solution as well
        #[arg(short, long)]
        solution: bool,
        /// en or tr
        #[arg(long)]
        lang: Option<String>,
        #[arg(short, long)]
        output: Option<String>,
        /// Print the full result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Open Physiqz Lab, the app; 'pqz run' without anything else does the same
    #[command(visible_aliases = ["app", "gui"])]
    Lab {
        /// Scenario to open
        file: Option<String>,
        /// Install the app, or its newest version
        #[arg(long)]
        install: bool,
    },
    /// Create a shortcut in the menu and on the desktop: to Physiqz Lab if it is installed, otherwise to physiqz
    Shortcut {
        /// Take the shortcuts away again
        #[arg(long)]
        remove: bool,
    },
    /// Update physiqz, and Physiqz Lab if it is installed
    Update,
    /// Check every core against exact solutions and conservation laws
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
    /// Relative tolerance of dopri5 and radau
    #[arg(long)]
    rtol: Option<f64>,
    /// Step of the fixed-step methods; greatest step of dopri5 and radau
    #[arg(long)]
    step: Option<String>,
    /// Save the result; the ending chooses the format (.csv or .json, others where named)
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
    Radau,
}

/// Files and terminal of the machine the command line runs on. WebAssembly has none of its own.
pub trait Host {
    fn read(&self, path: &str) -> std::result::Result<String, String>;
    fn write(&self, path: &str, text: &str) -> std::result::Result<(), String>;
    fn is_file(&self, path: &str) -> bool;
    fn print(&self, text: &str);
    fn print_error(&self, text: &str);
    /// "linux", "windows", "macos" or another name.
    fn system(&self) -> String;
    fn variable(&self, name: &str) -> Option<String>;
    /// Path of this program with links resolved, or "npm" for the package of that name.
    fn program(&self) -> String;
    /// Run a program in this terminal and return its exit code, or only start it.
    fn start(&self, program: &str, arguments: &[&str], wait: bool) -> std::result::Result<i32, String>;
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
    fn system(&self) -> String {
        std::env::consts::OS.into()
    }
    fn variable(&self, name: &str) -> Option<String> {
        std::env::var(name).ok().filter(|v| !v.is_empty())
    }
    fn program(&self) -> String {
        let path = std::env::current_exe().and_then(|p| p.canonicalize());
        path.map(|p| p.display().to_string()).unwrap_or_default()
    }
    fn start(&self, program: &str, arguments: &[&str], wait: bool) -> std::result::Result<i32, String> {
        let mut command = std::process::Command::new(program);
        command.args(arguments);
        if wait {
            return command.status().map(|s| s.code().unwrap_or(1)).map_err(|e| e.to_string());
        }
        #[cfg(windows)]
        {
            // A window of its own, which outlives this one.
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x10);
        }
        #[cfg(not(windows))]
        command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        command.spawn().map(|_| 0).map_err(|e| e.to_string())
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
    let mut args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    if args.len() == 2 && args[1] == "run" {
        args[1] = "lab".into();
    }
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
        Command::Solve { common, find, target, require, points } => {
            let mut s = common.scenario(host)?;
            if !find.is_empty() || !target.is_empty() {
                s.solve = Some(study::Solve {
                    unknowns: unknowns(&find)?,
                    targets: target.iter().map(|t| {
                        let (quantity, equals) = pair(t, "QUANTITY=VALUE")?;
                        Ok(study::Target { quantity, equals: Param::Text(equals) })
                    }).collect::<Result<_>>()?,
                    require,
                    points: points.unwrap_or(48),
                });
            } else if s.solve.is_none() {
                return err("say what to find: --find \"angle=0 deg..90 deg\" --target \"range=30 m\", or use a [solve] section");
            }
            let problem = crate::problem(&s)?;
            let r = study::solve(problem.as_ref(), &s)?;
            let names = s.solve.iter().flat_map(|x| &x.targets).map(|t| t.quantity.clone()).collect::<Vec<_>>();
            solutions(host, &common, &s, problem.title(), &r, &names, api::solve)?
        }
        Command::Optimize { common, maximize, minimize, find, require, points } => {
            let mut s = common.scenario(host)?;
            let goal = match (maximize, minimize) {
                (Some(q), _) => Some((study::Goal::Maximize, q)),
                (_, Some(q)) => Some((study::Goal::Minimize, q)),
                _ => None,
            };
            if let Some((goal, quantity)) = goal {
                s.optimum = Some(study::Optimum { goal, quantity, unknowns: unknowns(&find)?, require, points: points.unwrap_or(48) });
            } else if s.optimum.is_none() {
                return err("say what is best: --maximize range --find \"angle=0 deg..90 deg\", or use an [optimum] section");
            }
            let problem = crate::problem(&s)?;
            let r = study::optimize(problem.as_ref(), &s)?;
            let names: Vec<String> = s.optimum.iter().map(|o| o.quantity.clone()).collect();
            solutions(host, &common, &s, problem.title(), &r, &names, api::optimize)?
        }
        Command::Map { common, x, y, steps, quantity } => {
            let mut s = common.scenario(host)?;
            if let (Some(x), Some(y)) = (&x, &y) {
                s.map = Some(study::Map { x: unknown(x)?, y: unknown(y)?, steps: 41, quantity: None });
            }
            let Some(m) = &mut s.map else {
                return err("give both axes: --x \"load=1 kg..3 kg\" --y \"friction=0..1\", or use a [map] section");
            };
            m.steps = steps.unwrap_or(m.steps);
            m.quantity = quantity.or(m.quantity.take());
            state_map(host, &common, &s)?
        }
        Command::Fit { common, data, find } => {
            let mut s = common.scenario(host)?;
            if let Some(path) = &data {
                let data = measured(&read(host, path)?).map_err(|e| Error(format!("{path}: {e}")))?;
                s.fit = Some(study::Fit { unknowns: unknowns(&find)?, data });
            } else if s.fit.is_none() {
                return err("give the data: --data file.csv --find \"stiffness=1 N/m..100 N/m\", or use a [fit] section");
            }
            fitted(host, &common, &s)?
        }
        Command::Lyapunov(common) => chaos(host, &common)?,
        Command::Plot { common, x, y } => {
            let s = common.scenario(host)?;
            let problem = crate::problem(&s)?;
            let run = problem.run(&problem.values(), &s.settings()?)?;
            let title = s.title.clone().unwrap_or_else(|| problem.title().into());
            let Some(path) = &common.output else { return err("name the figure: -o figure.svg or -o figure.tex") };
            let picture = match ending(path).as_str() {
                "svg" => draw::svg(&run, &title, x.as_deref(), &y)?,
                "tex" => draw::latex(&run, &title, x.as_deref(), &y)?,
                _ => return err("a figure must end in .svg or .tex"),
            };
            save(host, path, &picture)?
        }
        Command::Questions { common, vary, ask, count, seed, text, tolerance } => {
            let mut s = common.scenario(host)?;
            if !vary.is_empty() || !ask.is_empty() {
                let mut ranges = Vec::new();
                for v in &vary {
                    let (parameter, range) = pair(v, "NAME=A..B..STEP")?;
                    let parts: Vec<&str> = range.split("..").map(str::trim).collect();
                    let [a, b, step] = parts[..] else { return err(format!("'{v}' is not NAME=A..B..STEP")) };
                    let text = |x: &str| Param::Text(x.into());
                    ranges.push(question::Vary { parameter, from: text(a), to: text(b), step: text(step) });
                }
                let ask = ask.iter().map(|a| match a.rsplit_once(':') {
                    Some((q, u)) => question::Ask { quantity: q.trim().into(), unit: Some(u.trim().into()) },
                    None => question::Ask { quantity: a.clone(), unit: None },
                });
                s.question = Some(question::Question { text: None, vary: ranges, ask: ask.collect(), count: 10, seed: 1, tolerance: 0.02 });
            }
            let Some(q) = &mut s.question else {
                return err("say what changes and what is asked: --vary \"speed=10 m/s..30 m/s..1 m/s\" --ask range, or use a [question] section");
            };
            q.count = count.unwrap_or(q.count);
            q.seed = seed.unwrap_or(q.seed);
            q.tolerance = tolerance.unwrap_or(q.tolerance);
            q.text = text.or(q.text.take());
            let problem = crate::problem(&s)?;
            let paper = question::paper(problem.as_ref(), &s)?;
            match &common.output {
                None if common.json => pretty(&api::questions(&json_text(&s)?)?)?,
                None => paper.markdown(),
                Some(path) => save(host, path, &match ending(path).as_str() {
                    "md" => paper.markdown(),
                    "tex" => paper.latex(),
                    "xml" => paper.moodle(),
                    "json" => pretty(&api::questions(&json_text(&s)?)?)?,
                    _ => return err("the exercises must end in .md, .tex, .xml (Moodle) or .json"),
                })?,
            }
        }
        Command::Topics { words, lang } => topics(&words.join(" "), language(host, lang.as_deref())?)?,
        Command::Problem { topic, given, find, equation, lang, output, json } => {
            let given: serde_json::Map<String, serde_json::Value> = given
                .iter()
                .map(|g| pair(g, "NAME=VALUE").map(|(k, v)| (k, v.into())))
                .collect::<Result<_>>()?;
            let ask = serde_json::json!({"topic": topic.unwrap_or_default(), "given": given, "find": find, "equations": equation});
            let solved = api::problem(&ask.to_string())?;
            written(host, &solved, &solved, true, output.as_deref(), json, language(host, lang.as_deref())?)?
        }
        Command::Practice { topic, seed, solution, lang, output, json } => {
            let p = api::practice(&topic, seed)?;
            written(host, &p, &p["solution"], solution, output.as_deref(), json, language(host, lang.as_deref())?)?
        }
        Command::Lab { file, install } => desktop::lab(host, file.as_deref(), install)?,
        Command::Shortcut { remove } => desktop::shortcut(host, remove)?,
        Command::Update => desktop::update(host)?,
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

/// Language of the topics: as asked, else as the terminal, else English.
fn language(host: &dyn Host, code: Option<&str>) -> Result<Language> {
    match code {
        Some(c) => Language::new(c),
        None => Ok(["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| host.variable(v)).and_then(|v| Language::new(&v).ok()).unwrap_or(Language::En)),
    }
}

fn topics(words: &str, l: Language) -> Result<String> {
    if let (false, Ok(t)) = (words.is_empty(), api::topic(words)) {
        return Ok(describe_topic(&t, l));
    }
    let found = api::topics(words);
    let list = found.as_array().map_or(&[][..], Vec::as_slice);
    if list.is_empty() {
        return err(format!("no topic has '{words}' in its name or quantities; 'topics' lists them all"));
    }
    let mut out = String::new();
    let mut part = "";
    let width = list.iter().filter_map(|t| t["id"].as_str()).map(str::len).max().unwrap_or(0);
    for t in list {
        if l.of(&t["chapter"]) != part {
            part = l.of(&t["chapter"]);
            let _ = writeln!(out, "{}{part}", if out.is_empty() { "" } else { "\n" });
        }
        let _ = writeln!(out, "  {:width$}  {}", t["id"].as_str().unwrap_or_default(), l.of(&t["title"]));
    }
    Ok(out)
}

fn describe_topic(t: &serde_json::Value, l: Language) -> String {
    let list = |v: &serde_json::Value| v.as_array().cloned().unwrap_or_default();
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    let mut out = format!("{}\n{}\n\n", text(&t["id"]), l.of(&t["title"]));
    out += &table(list(&t["equations"]).iter().map(|e| vec![text(&e["text"]), l.of(&e["note"]).into()]).collect());
    out.push('\n');
    out += &table(
        list(&t["quantities"])
            .iter()
            .map(|q| vec![text(&q["key"]), text(&q["unit"]), l.of(&q["name"]).into(), q["usual"].as_f64().map_or(String::new(), |x| format!("= {}", number(x)))])
            .collect(),
    );
    for e in list(&t["examples"]) {
        let given: String = e["given"].as_object().into_iter().flatten().map(|(k, v)| format!(" -g \"{k}={}\"", text(v))).collect();
        let _ = writeln!(out, "\npqz problem {}{given} -f {}", text(&t["id"]), text(&e["find"]));
    }
    out
}

/// A solved problem in the format the file or the caller wants.
fn written(
    host: &dyn Host,
    whole: &serde_json::Value,
    solved: &serde_json::Value,
    solution: bool,
    output: Option<&str>,
    json: bool,
    l: Language,
) -> Result<String> {
    let Some(path) = output else {
        return if json { pretty(whole) } else { Ok(render(solved, Form::Text, l, solution)) };
    };
    save(host, path, &match ending(path).as_str() {
        "md" => render(solved, Form::Markdown, l, solution),
        "tex" => render(solved, Form::Latex, l, solution),
        "json" => pretty(whole)?,
        _ => return err("the solution must end in .md, .tex or .json"),
    })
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
                MethodArg::Radau => Method::Radau,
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

fn ending(path: &str) -> String {
    Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

fn pretty(v: &serde_json::Value) -> Result<String> {
    serde_json::to_string_pretty(v).map(|s| s + "\n").map_err(|e| Error(e.to_string()))
}

fn pair(text: &str, form: &str) -> Result<(String, String)> {
    let Some((a, b)) = text.split_once('=') else { return err(format!("'{text}' is not {form}")) };
    Ok((a.trim().into(), b.trim().into()))
}

fn unknown(text: &str) -> Result<study::Unknown> {
    let (parameter, range) = pair(text, "NAME=A..B")?;
    let Some((a, b)) = range.split_once("..") else { return err(format!("'{text}' is not NAME=A..B")) };
    Ok(study::Unknown { parameter, from: Param::Text(a.trim().into()), to: Param::Text(b.trim().into()) })
}

fn unknowns(texts: &[String]) -> Result<Vec<study::Unknown>> {
    texts.iter().map(|t| unknown(t)).collect()
}

/// Columns of a CSV file in SI units. Separated by commas, semicolons (then also with decimal
/// commas) or tabs; an empty cell is a gap.
fn measured(text: &str) -> Result<std::collections::BTreeMap<String, Vec<f64>>> {
    let mut lines = text.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#'));
    let Some(head) = lines.next() else { return err("the file is empty") };
    let sign = ['\t', ';', ','].into_iter().find(|c| head.contains(*c)).unwrap_or(',');
    let mut names = Vec::new();
    for h in head.split(sign) {
        let h = h.trim().trim_matches('"');
        let (name, unit) = match h.split_once('[') {
            Some((n, u)) => (n.trim(), u.trim_end_matches(']').trim()),
            None => (h, ""),
        };
        names.push((name.to_string(), crate::core::units::parse_unit(unit)?.factor));
    }
    let mut out: Vec<Vec<f64>> = vec![Vec::new(); names.len()];
    for (k, line) in lines.enumerate() {
        let cells: Vec<&str> = line.split(sign).map(str::trim).collect();
        if cells.len() != names.len() {
            return err(format!("row {} has {} cells, the first one {}", k + 2, cells.len(), names.len()));
        }
        for ((cell, column), (_, factor)) in cells.iter().zip(&mut out).zip(&names) {
            let cell = if sign == ',' { cell.to_string() } else { cell.replace(',', ".") };
            column.push(match cell.as_str() {
                "" => f64::NAN,
                c => c.parse::<f64>().map_err(|_| Error(format!("'{c}' in row {} is not a number", k + 2)))? * factor,
            });
        }
    }
    Ok(names.into_iter().map(|n| n.0).zip(out).collect())
}

fn solutions(
    host: &dyn Host,
    common: &Common,
    s: &Scenario,
    title: &str,
    r: &study::SolveResult,
    names: &[String],
    json: fn(&str) -> Result<serde_json::Value>,
) -> Result<String> {
    let mut rows = Vec::new();
    if let Some(first) = r.solutions.first() {
        let head = first.parameters.iter().map(|p| if p.unit == "1" { p.name.to_string() } else { format!("{} [{}]", p.name, p.unit) });
        rows.push(head.chain(names.iter().cloned()).collect::<Vec<_>>());
    }
    for x in &r.solutions {
        rows.push(x.parameters.iter().map(|p| p.value).chain(x.reached.iter().copied()).map(number).collect());
    }
    let mut out = heading(s, title);
    if r.solutions.is_empty() {
        out += "  no solution\n";
    }
    // Angles are easier to judge in degrees.
    let mut degrees = Vec::new();
    for x in &r.solutions {
        for p in x.parameters.iter().filter(|p| p.unit == "rad") {
            degrees.push(vec![p.name.to_string(), format!("{} deg", number(p.value.to_degrees()))]);
        }
    }
    out += &table(rows.clone());
    if !degrees.is_empty() {
        out += "\n";
        out += &table(degrees);
    }
    if !r.notes.is_empty() {
        let _ = write!(out, "\nNotes\n{}", r.notes.iter().map(|n| format!("  {n}\n")).collect::<String>());
    }
    let text = json_text(s)?;
    common.finish(host, out, || json(&text), || rows.iter().map(|r| r.join(",") + "\n").collect())
}

fn state_map(host: &dyn Host, common: &Common, s: &Scenario) -> Result<String> {
    let problem = crate::problem(s)?;
    let r = study::map(problem.as_ref(), s)?;
    let title = s.title.as_deref().unwrap_or(problem.title());
    let signs: Vec<char> = ('A'..='Z').chain('a'..='z').collect();
    let sign = |k: usize| signs.get(k).copied().unwrap_or('?');
    let n = r.x.values.len();
    let mut out = heading(s, problem.title());
    let _ = writeln!(out, "  {} [{}] upwards from {} to {}", r.y.name, r.y.unit, number(r.y.values[0]), number(r.y.values[n - 1]));
    let _ = writeln!(out, "  {} [{}] to the right from {} to {}\n", r.x.name, r.x.unit, number(r.x.values[0]), number(r.x.values[n - 1]));
    if n <= 61 {
        for j in (0..n).rev() {
            let _ = writeln!(out, "  {}", (0..n).map(|i| sign(r.cells[j * n + i])).collect::<String>());
        }
        out.push('\n');
    }
    out += &table(r.regions.iter().enumerate().map(|(i, g)| vec![sign(i).to_string(), format!("{:.1} %", 100.0 * g.share), g.label.clone()]).collect());
    if let (Some(path), false) = (&common.output, common.json) {
        if ending(path) == "svg" {
            return Ok(out + "\n" + &save(host, path, &draw::map_svg(&r, title))?);
        }
    }
    let text = json_text(s)?;
    common.finish(host, out, || api::map(&text), || {
        let mut out = format!("{} [{}],{} [{}],region", r.x.name, r.x.unit, r.y.name, r.y.unit);
        if let Some(q) = &r.quantity {
            let _ = write!(out, ",{} [{}]", q.name, q.unit);
        }
        out.push('\n');
        for (k, c) in r.cells.iter().enumerate() {
            let _ = write!(out, "{},{},\"{}\"", r.x.values[k % n], r.y.values[k / n], r.regions[*c].label.replace('"', "'"));
            if let Some(q) = &r.quantity {
                let _ = write!(out, ",{}", q.values[k]);
            }
            out.push('\n');
        }
        out
    })
}

fn fitted(host: &dyn Host, common: &Common, s: &Scenario) -> Result<String> {
    let problem = crate::problem(s)?;
    let r = study::fit(problem.as_ref(), s)?;
    let rows: Vec<Vec<String>> = r
        .parameters
        .iter()
        .map(|p| vec![p.name.to_string(), number(p.value), format!("+/- {}", p.error.map_or("?".into(), |e| format!("{e:.1e}"))), unit(&p.unit).into(), p.description.to_string()])
        .collect();
    let mut out = heading(s, problem.title()) + &table(rows);
    let _ = writeln!(out, "\nR^2 = {:.6}", r.r_squared);
    out += &table(r.residuals.iter().map(|c| vec![format!("typical distance of {}", c.name), format!("{} {}", number(c.values[0]), unit(&c.unit))]).collect());
    out += &r.notes.iter().map(|n| format!("  {n}\n")).collect::<String>();
    let text = json_text(s)?;
    common.finish(host, out, || api::fit(&text), || {
        let head = "parameter,value,standard_error,unit\n".to_string();
        head + &r.parameters.iter().map(|p| format!("{},{},{},{}\n", p.name, p.value, p.error.unwrap_or(f64::NAN), p.unit)).collect::<String>()
    })
}

fn chaos(host: &dyn Host, common: &Common) -> Result<String> {
    let s = common.scenario(host)?;
    let problem = crate::problem(&s)?;
    let r = problem.lyapunov(&problem.values(), &s.settings()?)?;
    let mut out = heading(&s, problem.title());
    let _ = writeln!(out, "  largest Lyapunov exponent  {} +/- {:.1e}  1/s", number(r.exponent), r.error);
    out += &match r.tenfold_time {
        Some(t) => format!("  chaotic: a small difference grows tenfold in about {} s\n", number(t)),
        None => "  no sign of chaos: small differences do not grow exponentially\n".into(),
    };
    let text = json_text(&s)?;
    common.finish(host, out, || api::lyapunov(&text), || {
        csv(vec![("t", "s", r.t.as_slice()), ("estimate", "1/s", r.estimate.as_slice())])
    })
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
