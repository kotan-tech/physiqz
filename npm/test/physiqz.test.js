import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { load as loadInBrowser } from "../browser.js";
import { load } from "../node.js";

const pkg = JSON.parse(readFileSync(new URL("../package.json", import.meta.url)));
const engine = await load();
const cli = (...args) =>
  spawnSync(process.execPath, [fileURLToPath(new URL("../cli.js", import.meta.url)), ...args], { encoding: "utf8" });

test("version matches the package", () => {
  assert.equal(engine.version, pkg.version);
  assert.equal(cli("--version").stdout.trim(), `physiqz ${pkg.version}`);
});

test("every model passes validation in WebAssembly", () => {
  const checks = engine.validate();
  assert.ok(checks.length > 50);
  assert.deepEqual(checks.filter((c) => !c.passed), []);
});

test("run by name, text and object", () => {
  const r = engine.run("pendulum", { angle: "90 deg" });
  assert.ok(Math.abs(r.summary.measured_period / r.summary.small_angle_period - 1.1803406) < 1e-6);
  assert.ok(r.columns.theta instanceof Float64Array && r.columns.theta.length === 201);
  assert.equal(r.units.omega, "rad/s");
  assert.deepEqual(engine.run(engine.template("kepler")).columns, engine.run({ model: "kepler" }).columns);
  assert.deepEqual(engine.run(r.scenario).columns, r.columns);
});

test("sweep and uncertainty", () => {
  const s = engine.sweep("projectile", { over: "angle", from: "5 deg", to: "85 deg", steps: 81 });
  const best = s.columns.range.indexOf(Math.max(...s.columns.range));
  assert.ok(Math.abs(s.columns.angle[best] - Math.PI / 4) < 1e-12);
  const parameters = { speed: "20 +/- 0.1 m/s" };
  const u = engine.uncertainty("projectile", { samples: 5000, seed: 7, parameters });
  assert.ok(Math.abs(u.range.std_dev / (4 / 9.80665) - 1) < 0.05);
  assert.equal(u.range.count, 5000);
});

test("errors are exceptions and leave the engine usable", () => {
  assert.throws(() => engine.run("pendulm"), /did you mean 'pendulum'/);
  assert.throws(() => engine.run("projectile", { speed: "20 kg" }), /expected m s\^-1/);
  assert.equal(engine.convert("90 km/h", "m/s"), 25);
  assert.equal(engine.constants().c.value, 299792458);
});

test("setups", () => {
  const source = engine.template("setup");
  const r = engine.run(source);
  assert.ok(Math.abs(r.summary.end_time - 0.99926) < 1e-4);
  assert.equal(r.data.events.at(-1).kind, "stop");
  assert.ok(engine.cores().length >= 2 && engine.quantities().length > 30);
});

test("browser entry point", async () => {
  const bytes = readFileSync(new URL("../physiqz.wasm", import.meta.url));
  const original = globalThis.fetch;
  globalThis.fetch = async () => new Response(bytes);
  try {
    assert.equal((await loadInBrowser()).version, pkg.version);
    globalThis.fetch = async () => new Response("", { status: 404 });
    await assert.rejects(loadInBrowser("/x.wasm"), /HTTP 404/);
  } finally {
    globalThis.fetch = original;
  }
});

test("command line reads and writes files", () => {
  const dir = mkdtempSync(join(tmpdir(), "physiqz-ü-"));
  const [file, csv] = [join(dir, "a.toml"), join(dir, "a.csv")];
  assert.equal(cli("new", "kepler", "-o", file).status, 0);
  assert.match(cli("new", "kepler", "-o", file).stderr, /use --force/);
  const run = cli("run", file, "-o", csv);
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /measured_period/);
  assert.equal(readFileSync(csv, "utf8").split("\n")[0].split(",").length, 7);
  writeFileSync(file, Buffer.from([0xff, 0xfe]));
  assert.equal(cli("run", file).status, 1);
  assert.match(cli("run", join(dir, "none.toml")).stderr, /cannot read/);
  assert.equal(cli("run", "kepler", "-o", join(dir, "no", "a.csv")).status, 1);
  assert.equal(cli("nonsense").status, 2);
  assert.match(cli("--help").stdout, /Usage: physiqz/);
});
