// Shared by the Node and browser entry points: talks to the WebAssembly module.

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** Write `strings` to the input buffer of the module as a JSON list. */
export function send(wasm, strings) {
  const bytes = encoder.encode(JSON.stringify(strings));
  const at = wasm.input(bytes.length);
  new Uint8Array(wasm.memory.buffer, at, bytes.length).set(bytes);
}

/** Columns of numbers with their units, summary values, and the scenario they came from. */
export class Result {
  constructor(data) {
    this.data = data;
    const single = "columns" in data;
    const columns = single ? data.columns : [data.parameter, ...data.summary];
    this.columns = {};
    this.units = {};
    for (const c of columns) {
      this.columns[c.name] = Float64Array.from(c.values, (v) => v ?? NaN);
      this.units[c.name] = c.unit;
    }
    this.summary = single ? Object.fromEntries(data.summary.map((s) => [s.name, s.value])) : {};
    this.scenario = data.scenario;
    this.warnings = data.warnings;
  }
}

const unknowns = (find) =>
  Object.entries(find).map(([parameter, [from, to]]) => ({ parameter, from, to }));
const solutions = (result) =>
  result.solutions.map((s) => Object.fromEntries(s.parameters.map((p) => [p.name, p.value])));

export class Engine {
  #wasm;

  constructor(instance) {
    this.#wasm = instance.exports;
    this.version = this.#call("version");
  }

  #call(...request) {
    const wasm = this.#wasm;
    send(wasm, request);
    const failed = wasm.call() !== 0;
    const bytes = new Uint8Array(wasm.memory.buffer, wasm.output_ptr(), wasm.output_len());
    const text = decoder.decode(bytes);
    if (failed) throw new Error(text);
    return text;
  }

  #json(...request) {
    return JSON.parse(this.#call(...request));
  }

  /** The scenario object behind a model name, scenario text (TOML or JSON) or an object. */
  #scenario(source, parameters = {}) {
    let scenario;
    if (typeof source !== "string") {
      scenario = { format: 1, ...source };
    } else if (source.includes("\n") || source.trimStart().startsWith("{")) {
      scenario = this.#json("check", source);
    } else {
      scenario = { format: 1, model: source };
    }
    return { ...scenario, parameters: { ...scenario.parameters, ...parameters } };
  }

  run(source, parameters) {
    return new Result(this.#json("run", JSON.stringify(this.#scenario(source, parameters))));
  }

  sweep(source, { over, from, to, steps = 21, spacing = "linear", parameters } = {}) {
    const scenario = this.#scenario(source, parameters);
    if (over !== undefined) scenario.sweep = { parameter: over, from, to, steps, spacing };
    return new Result(this.#json("sweep", JSON.stringify(scenario)));
  }

  uncertainty(source, { samples, seed, parameters } = {}) {
    const scenario = this.#scenario(source, parameters);
    // JSON.stringify leaves out what is undefined, but a spread would still overwrite with it.
    scenario.uncertainty = { ...scenario.uncertainty };
    if (samples !== undefined) scenario.uncertainty.samples = samples;
    if (seed !== undefined) scenario.uncertainty.seed = seed;
    const { summary } = this.#json("uncertainty", JSON.stringify(scenario));
    return Object.fromEntries(summary.map(({ name, ...rest }) => [name, rest]));
  }

  #with(section, value, source, parameters) {
    const scenario = this.#scenario(source, parameters);
    if (value !== undefined) scenario[section] = value;
    return JSON.stringify(scenario);
  }

  solve(source, { find, target = {}, require = [], points = 48, parameters } = {}) {
    const section = find && {
      unknowns: unknowns(find),
      targets: Object.entries(target).map(([quantity, equals]) => ({ quantity, equals })),
      require,
      points,
    };
    return solutions(this.#json("solve", this.#with("solve", section, source, parameters)));
  }

  optimize(source, { find, maximize, minimize, require = [], points = 48, parameters } = {}) {
    const goal = maximize ? "maximize" : "minimize";
    const section = find && { goal, quantity: maximize ?? minimize, unknowns: unknowns(find), require, points };
    return solutions(this.#json("optimize", this.#with("optimum", section, source, parameters)))[0];
  }

  stateMap(source, { x, y, steps = 41, quantity, parameters } = {}) {
    const axis = ([parameter, from, to]) => ({ parameter, from, to });
    const section = x && y && { x: axis(x), y: axis(y), steps, quantity };
    return this.#json("map", this.#with("map", section, source, parameters));
  }

  fit(source, { data, find = {}, parameters } = {}) {
    const columns = data && Object.fromEntries(Object.entries(data).map(([k, v]) => [k, Array.from(v)]));
    return this.#json("fit", this.#with("fit", columns && { unknowns: unknowns(find), data: columns }, source, parameters));
  }

  lyapunov(source, parameters) {
    return this.#json("lyapunov", this.#with("", undefined, source, parameters));
  }

  questions(source, parameters) {
    return this.#json("questions", this.#with("", undefined, source, parameters));
  }

  topics(words = "") {
    return this.#json("topics", words);
  }

  topic(name) {
    return this.#json("topic", name);
  }

  problem({ topic = "", given = {}, find, equations = [] }) {
    return this.#json("problem", JSON.stringify({ topic, given, find, equations }));
  }

  worked({ topic = "", given = {}, find, equations = [], form = "text", language = "en" }) {
    return this.#call("worked", JSON.stringify({ topic, given, find, equations }), form, language);
  }

  curve({ topic = "", given = {}, find, equations = [], over, from, to, points = 100 }) {
    return this.#json("curve", JSON.stringify({ topic, given, find, equations }), over, String(from), String(to), String(points));
  }

  practice(topic, seed = 1) {
    return this.#json("practice", topic, String(seed));
  }

  toToml(source, parameters) {
    return this.#call("toml", this.#with("", undefined, source, parameters));
  }

  check(source, parameters) {
    return this.#json("check", JSON.stringify(this.#scenario(source, parameters)));
  }

  models() {
    return this.#json("models");
  }

  model(name) {
    return this.#json("model", name);
  }

  template(name) {
    return this.#call("template", name);
  }

  validate() {
    return this.#json("validate");
  }

  cores() {
    return this.#json("cores");
  }

  quantities() {
    return this.#json("quantities");
  }

  constants() {
    return Object.fromEntries(this.#json("constants").map(({ symbol, ...rest }) => [symbol, rest]));
  }

  convert(quantity, unit) {
    return Number(this.#call("convert", quantity, unit));
  }
}
