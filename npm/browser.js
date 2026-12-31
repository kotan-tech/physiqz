import { Engine, Result } from "./engine.js";

export { Engine, Result };

/** Load the engine. `source` replaces the bundled module: a URL, its bytes, or a compiled module. */
export async function load(source = new URL("./physiqz.wasm", import.meta.url)) {
  if (typeof source === "string" || source instanceof URL) {
    const response = await fetch(source);
    if (!response.ok) throw new Error(`cannot load ${source}: HTTP ${response.status}`);
    source = await response.arrayBuffer();
  }
  const module = source instanceof WebAssembly.Module ? source : await WebAssembly.compile(source);
  return new Engine(await WebAssembly.instantiate(module, {}));
}
