#!/usr/bin/env node
import { readFileSync, statSync, writeFileSync, writeSync } from "node:fs";
import { send } from "./engine.js";

const decoder = new TextDecoder();
let wasm;
let pending = new Uint8Array();

const text = (at, len) => decoder.decode(new Uint8Array(wasm.memory.buffer, at, len));

// Hand a text to the module: its length now, its bytes when the module calls `take`.
function hold(bytes, failed) {
  pending = bytes;
  return failed ? -1 - bytes.length : bytes.length;
}

function attempt(action) {
  try {
    return action();
  } catch (e) {
    return hold(new TextEncoder().encode(e.message), true);
  }
}

function writeAll(stream, bytes) {
  for (let done = 0; done < bytes.length; ) {
    try {
      done += writeSync(stream, bytes, done);
    } catch (e) {
      if (e.code === "EPIPE" || e.code === "EOF") return; // `physiqz ... | head` is not an error
      if (e.code !== "EAGAIN") throw e;
    }
  }
}

const host = {
  read: (path, n) => attempt(() => hold(readFileSync(text(path, n)), false)),
  write: (path, n, data, len) =>
    attempt(() => {
      writeFileSync(text(path, n), new Uint8Array(wasm.memory.buffer, data, len));
      return 0;
    }),
  is_file: (path, n) => Number(statSync(text(path, n), { throwIfNoEntry: false })?.isFile() ?? false),
  print: (stream, at, len) => writeAll(stream, new Uint8Array(wasm.memory.buffer, at, len)),
  take: (to) => new Uint8Array(wasm.memory.buffer, to, pending.length).set(pending),
};

const module = new WebAssembly.Module(readFileSync(new URL("./physiqz-cli.wasm", import.meta.url)));
wasm = new WebAssembly.Instance(module, { host }).exports;
send(wasm, ["physiqz", ...process.argv.slice(2)]);
process.exitCode = wasm.cli();
