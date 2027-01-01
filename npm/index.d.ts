/** A number without a unit, or a quantity such as "9.81 m/s^2" or "20 +/- 0.1 m/s". */
export type Quantity = number | string;

export type Parameters = Record<string, Quantity>;

export interface Scenario {
  format?: 1;
  title?: string;
  description?: string;
  model: string;
  parameters?: Parameters;
  /** Bodies, connections and surfaces of an assembly; see docs/setups.md. */
  setup?: Record<string, unknown>;
  solver?: {
    method?: "dopri5" | "rk4" | "verlet" | "yoshida4" | "radau";
    rtol?: number;
    step?: string;
    duration?: string;
    samples?: number;
  };
  sweep?: {
    parameter: string;
    from: Quantity;
    to: Quantity;
    steps: number;
    spacing?: "linear" | "log";
  };
  uncertainty?: { samples?: number; seed?: number };
  solve?: unknown;
  optimum?: unknown;
  map?: unknown;
  fit?: unknown;
  question?: unknown;
}

/** The name of a model, scenario text (TOML or JSON), or a scenario. */
export type Source = string | Scenario;

export interface Spread {
  unit: string;
  description: string;
  /** Result at the central parameter values; null if that run does not produce it. */
  nominal: number | null;
  mean: number;
  std_dev: number;
  /** 2.5 % quantile. */
  low: number;
  /** 97.5 % quantile. */
  high: number;
  count: number;
}

export interface Field {
  name: string;
  unit: string;
  description: string;
}

export interface ModelInfo {
  id: string;
  title: string;
  equations: string[];
  assumptions: string[];
  references: string[];
  parameters: (Field & { default: string; range: string })[];
  states: Field[];
  derived: Field[];
  events: string[];
}

export interface Constant {
  name: string;
  value: number;
  /** Standard uncertainty; 0 means exact. */
  uncertainty: number;
  unit: string;
  source: string;
}

export interface Core {
  id: string;
  title: string;
  role: "core" | "reference";
  /** Laws only this core implements. */
  owns: string[];
  /** Where its results hold. */
  validity: string[];
}

export interface QuantityInfo {
  name: string;
  unit: string;
  meaning: string;
}

export interface Check {
  model: string;
  case: string;
  against: string;
  error: number;
  tolerance: number;
  passed: boolean;
}

export class Result {
  /** Column name -> values. */
  readonly columns: Record<string, Float64Array>;
  /** Column name -> SI unit. */
  readonly units: Record<string, string>;
  /** Name -> value; empty for a sweep, whose summary values are the columns. */
  readonly summary: Record<string, number>;
  readonly scenario: Scenario;
  readonly warnings: string[];
  /** The complete result as plain data. */
  readonly data: any;
}

export class Engine {
  private constructor();
  readonly version: string;
  /** Simulate. Throws an Error if the scenario is not valid. */
  run(source: Source, parameters?: Parameters): Result;
  /** Vary one parameter: give `over`, `from` and `to`, or a scenario with a sweep. */
  sweep(
    source: Source,
    options?: {
      over?: string;
      from?: Quantity;
      to?: Quantity;
      steps?: number;
      spacing?: "linear" | "log";
      parameters?: Parameters;
    },
  ): Result;
  /** Propagate parameter uncertainties by Monte Carlo. */
  uncertainty(
    source: Source,
    options?: { samples?: number; seed?: number; parameters?: Parameters },
  ): Record<string, Spread>;
  /** All values of the unknowns that give the wanted results, in SI units. */
  solve(source: Source, options?: {
    find?: Record<string, [Quantity, Quantity]>;
    target?: Parameters;
    /** Conditions such as "rope.tension@max < 20 N". */
    require?: string[];
    points?: number;
    parameters?: Parameters;
  }): Record<string, number>[];
  /** The values of the unknowns that make a result greatest or smallest. */
  optimize(source: Source, options?: {
    find?: Record<string, [Quantity, Quantity]>;
    maximize?: string;
    minimize?: string;
    require?: string[];
    points?: number;
    parameters?: Parameters;
  }): Record<string, number>;
  /** What happens where over two parameters, each given as [name, from, to]. */
  stateMap(source: Source, options?: {
    x?: [string, Quantity, Quantity];
    y?: [string, Quantity, Quantity];
    steps?: number;
    quantity?: string;
    parameters?: Parameters;
  }): any;
  /** Fit unknowns to measured columns in SI units; `t` is the time. */
  fit(source: Source, options?: {
    data?: Record<string, ArrayLike<number>>;
    find?: Record<string, [Quantity, Quantity]>;
    parameters?: Parameters;
  }): any;
  /** Largest Lyapunov exponent: how fast neighbouring starts separate. */
  lyapunov(source: Source, parameters?: Parameters): any;
  /** Exercises with answers from a scenario with a `question` section. */
  questions(source: Source, parameters?: Parameters): any;
  /** Topics of textbook problems, all or those with the words in their name or quantities. */
  topics(words?: string): { id: string; title: Names; part: number; chapter: Names }[];
  /** Equations, quantities and examples of a topic. */
  topic(name: string): any;
  /** Solve a textbook problem with every step and every solution. */
  problem(ask: Ask): Solved;
  /** The solution written out. */
  worked(ask: Ask & { form?: "text" | "markdown" | "latex"; language?: "en" | "tr" }): string;
  /** The answers while one given goes from `from` to `to`, in its usual unit. */
  curve(ask: Ask & { over: string; from: number; to: number; points?: number }): { x: any; y: any; points: [number, number[]][] };
  /** An exercise with its solution; the same seed gives the same numbers. */
  practice(topic: string, seed?: number): any;
  /** The scenario as the text of a TOML file. */
  toToml(source: Source, parameters?: Parameters): string;
  /** Check a scenario without running it and return its normal form. */
  check(source: Source, parameters?: Parameters): Scenario;
  models(): ModelInfo[];
  model(name: string): ModelInfo;
  /** A scenario file, in TOML: every parameter of a model, or with "setup" an assembly. */
  template(name: string): string;
  /** Check every core against exact solutions, conservation laws and the other cores. */
  validate(): Check[];
  cores(): Core[];
  quantities(): QuantityInfo[];
  constants(): Record<string, Constant>;
  convert(quantity: string, unit: string): number;
}

export interface Names { en: string; tr: string }

export interface Ask {
  /** A topic, several joined with `+`, or nothing to look for one that fits. */
  topic?: string;
  given?: Record<string, Quantity>;
  find: string | string[];
  /** Your own equations, such as "F = m*a". */
  equations?: string[];
}

export interface Value { key: string; symbol: string; name: Names; unit: string; value: number; si: number; text: string; also: string | null }

export interface Solved {
  topics: { id: string; title: Names }[];
  given: Value[];
  assumed: Value[];
  dropped: Value[];
  unused: string[];
  solutions: { answers: Value[]; steps: any[] }[];
  conflicts: { equation: any; relative: number }[];
  others?: { id: string; title: Names }[];
}

/**
 * Load the engine. `source` replaces the bundled WebAssembly module: its bytes, a compiled
 * module or, in a browser, its URL.
 */
export function load(source?: BufferSource | WebAssembly.Module | string | URL): Promise<Engine>;
