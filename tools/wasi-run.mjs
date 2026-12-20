// Runs a wasm32-wasip1 test binary in Node:
// CARGO_TARGET_WASM32_WASIP1_RUNNER="node tools/wasi-run.mjs" cargo test --release --target wasm32-wasip1 --test vectors
import { readFileSync } from 'node:fs';
import { WASI } from 'node:wasi';

const [file, ...args] = process.argv.slice(2);
const wasi = new WASI({ version: 'preview1', args: [file, ...args], preopens: { '.': '.' } });
const { instance } = await WebAssembly.instantiate(readFileSync(file), wasi.getImportObject());
wasi.start(instance);
