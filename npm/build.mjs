// Compile the engine to WebAssembly: physiqz.wasm for programs, physiqz-cli.wasm for the command.
import { execFileSync } from "node:child_process";
import { copyFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const here = fileURLToPath(new URL(".", import.meta.url));
const target = "wasm32-unknown-unknown";
const cargo = process.env.CARGO ?? "cargo";

for (const [file, features] of [["physiqz.wasm", []], ["physiqz-cli.wasm", ["--features", "cli"]]]) {
  const args = ["build", "--locked", "--profile", "wasm", "-p", "physiqz-wasm", "--target", target];
  execFileSync(cargo, [...args, "--target-dir", `${root}target`, ...features], { cwd: root, stdio: "inherit" });
  copyFileSync(`${root}target/${target}/wasm/physiqz_wasm.wasm`, here + file);
}
copyFileSync(`${root}LICENSE`, `${here}LICENSE`);
