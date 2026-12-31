import { readFile } from "node:fs/promises";
import { Engine, Result } from "./engine.js";

export { Engine, Result };

/** Load the engine. `source` replaces the bundled module: its bytes, or a compiled module. */
export async function load(source) {
  source ??= await readFile(new URL("./physiqz.wasm", import.meta.url));
  const module = source instanceof WebAssembly.Module ? source : await WebAssembly.compile(source);
  return new Engine(await WebAssembly.instantiate(module, {}));
}
