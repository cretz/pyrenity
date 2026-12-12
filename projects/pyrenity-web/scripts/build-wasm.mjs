// Builds the wasm crate and generates JS bindings into pkg/. Wasm SIMD is on: every
// browser with WebGPU has it. The wasm-bindgen CLI must match the crate version exactly,
// so a matching CLI is installed into the cargo target dir when the one on PATH differs.
// PYRENITY_PROFILE picks the cargo profile: "web" (whole program, for publishing) or
// "release" (quicker to build, for trying things).
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const projects = join(here, "..", "..");
const profile = process.env.PYRENITY_PROFILE ?? "web";
const run = (cmd, args, opts = {}) => execFileSync(cmd, args, { stdio: "inherit", cwd: projects, ...opts });

run("cargo", ["build", "--profile", profile, "--target", "wasm32-unknown-unknown", "-p", "pyrenity-web"], {
  env: { ...process.env, RUSTFLAGS: "-C target-feature=+simd128" },
});

const lock = readFileSync(join(projects, "Cargo.lock"), "utf8");
const version = lock.match(/name = "wasm-bindgen"\r?\nversion = "([^"]+)"/)[1];
const toolRoot = join(projects, "target", "tools");
const exe = process.platform === "win32" ? "wasm-bindgen.exe" : "wasm-bindgen";
let bindgen = "wasm-bindgen";
const onPath = (() => {
  try {
    return execFileSync(bindgen, ["--version"], { encoding: "utf8" }).trim().split(" ")[1];
  } catch {
    return null;
  }
})();
if (onPath !== version) {
  bindgen = join(toolRoot, "bin", exe);
  const have = existsSync(bindgen)
    ? execFileSync(bindgen, ["--version"], { encoding: "utf8" }).trim().split(" ")[1]
    : null;
  if (have !== version) {
    run("cargo", ["install", "wasm-bindgen-cli", "--version", version, "--locked", "--root", toolRoot]);
  }
}
const wasm = join(projects, "target", "wasm32-unknown-unknown", profile, "pyrenity_web.wasm");
run(bindgen, ["--target", "web", "--out-dir", join(here, "..", "pkg"), wasm]);
