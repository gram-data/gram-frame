// Builds dist/gram_frame.wasm (cargo, target wasm32-wasip1).
//
// The grammar's C code is compiled for wasm too, so the build needs a clang that can target wasm and the wasi-libc
// headers. On Linux, `.cargo/config.toml` points at the Debian/Ubuntu package path. On macOS Apple's clang cannot
// target wasm; this script finds Homebrew's `llvm` and `wasi-libc` (brew install llvm wasi-libc) and sets the
// variables the `cc` crate reads. Anything already set in the environment is left alone, so any layout can be
// supported by exporting CC_wasm32_wasip1, AR_wasm32_wasip1 and CFLAGS_wasm32_wasip1 before running the build.

import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const env = { ...process.env };

function fail(message) {
  console.error(`build-wasm: ${message}`);
  process.exit(1);
}

function brewPrefix(formula) {
  const r = spawnSync("brew", ["--prefix", formula], { encoding: "utf8" });
  const prefix = r.status === 0 ? r.stdout.trim() : "";
  return prefix && existsSync(prefix) ? prefix : null;
}

function configureMacOS() {
  const needCc = !env.CC_wasm32_wasip1;
  const needAr = !env.AR_wasm32_wasip1;
  const needFlags = !env.CFLAGS_wasm32_wasip1;
  if (!(needCc || needAr || needFlags)) return;

  const llvm = brewPrefix("llvm");
  const wasi = brewPrefix("wasi-libc");
  if (!llvm || !wasi) {
    fail(
      "on macOS the build needs Homebrew's llvm (Apple's clang cannot target wasm) and wasi-libc.\n" +
        "  brew install llvm wasi-libc\n" +
        "or export CC_wasm32_wasip1, AR_wasm32_wasip1 and CFLAGS_wasm32_wasip1 yourself.",
    );
  }
  if (needCc) env.CC_wasm32_wasip1 = join(llvm, "bin", "clang");
  if (needAr) env.AR_wasm32_wasip1 = join(llvm, "bin", "llvm-ar");
  if (needFlags) {
    const sysroot = join(wasi, "share", "wasi-sysroot", "include");
    const dir = ["wasm32-wasip1", "wasm32-wasi", "."]
      .map((d) => join(sysroot, d))
      .find((d) => existsSync(join(d, "stdio.h")));
    if (!dir) {
      fail(`no wasi-libc headers (stdio.h) found under ${sysroot}; set CFLAGS_wasm32_wasip1 to the include directory.`);
    }
    env.CFLAGS_wasm32_wasip1 = `-I${dir}`;
  }
}

if (process.platform === "darwin") configureMacOS();

const cargo = spawnSync("cargo", ["build", "--release", "--target", "wasm32-wasip1"], {
  cwd: root,
  env,
  stdio: "inherit",
});
if (cargo.error) fail(`could not run cargo: ${cargo.error.message}`);
if (cargo.status !== 0) {
  console.error(
    "build-wasm: cargo failed. If the error says the `wasm32-wasip1` target may not be installed:\n" +
      "  rustup target add wasm32-wasip1",
  );
  process.exit(cargo.status ?? 1);
}

mkdirSync(join(root, "dist"), { recursive: true });
copyFileSync(
  join(root, "target", "wasm32-wasip1", "release", "gram_frame_wasm.wasm"),
  join(root, "dist", "gram_frame.wasm"),
);
