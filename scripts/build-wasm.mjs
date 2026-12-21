#!/usr/bin/env node
// Builds the Rust engine for WebAssembly and generates JS bindings into
// web/src/wasm. Requires: rustup target wasm32-unknown-unknown, wasm-bindgen-cli
// (same version as the wasm-bindgen crate). Runs wasm-opt if it is installed.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { homedir } from 'node:os';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const out = join(root, 'web', 'src', 'wasm');
const cargoBin = join(homedir(), '.cargo', 'bin');
const env = { ...process.env, PATH: `${cargoBin}${process.platform === 'win32' ? ';' : ':'}${process.env.PATH}` };
const run = (cmd, args) => {
  console.log(`> ${cmd} ${args.join(' ')}`);
  execFileSync(cmd, args, { cwd: root, stdio: 'inherit', env });
};

run('cargo', ['build', '--release', '-p', 'chess-wasm', '--target', 'wasm32-unknown-unknown']);
mkdirSync(out, { recursive: true });
const wasm = join(root, 'target', 'wasm32-unknown-unknown', 'release', 'chess_wasm.wasm');
run('wasm-bindgen', ['--target', 'web', '--out-dir', out, '--out-name', 'chess_wasm', wasm]);

try {
  const bg = join(out, 'chess_wasm_bg.wasm');
  execFileSync('wasm-opt', ['--version'], { stdio: 'ignore', env });
  run('wasm-opt', ['-O3', '--enable-bulk-memory', '--enable-nontrapping-float-to-int', '-o', bg, bg]);
} catch {
  console.log('wasm-opt not found: skipping size optimisation (optional).');
}
if (!existsSync(join(out, 'chess_wasm.js'))) process.exit(1);
