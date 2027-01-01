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
    method?: "dopri5" | "rk4" | "verlet" | "yoshida4";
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

/**
 * Load the engine. `source` replaces the bundled WebAssembly module: its bytes, a compiled
 * module or, in a browser, its URL.
 */
export function load(source?: BufferSource | WebAssembly.Module | string | URL): Promise<Engine>;
