import { execSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin } from "vite";

// Nunito is built into the wasm, so its license goes out beside it.
function fontLicense(): Plugin {
  const ofl = join(dirname(fileURLToPath(import.meta.url)), "../pyrenity-app/assets/nunito-OFL.txt");
  return {
    name: "pyrenity-font-license",
    apply: "build",
    generateBundle() {
      this.emitFile({ type: "asset", fileName: "nunito-OFL.txt", source: readFileSync(ofl, "utf8") });
    },
  };
}

// Which build this is, as git names it. "dev" without git.
function buildName(): string {
  try {
    return execSync("git describe --tags --always", { encoding: "utf8" }).trim();
  } catch {
    return "dev";
  }
}

// One static page: index.html, a script bundle and the wasm file. `--mode lan` serves
// HTTPS with the self-signed certificate from scripts/lan-cert.mjs, for phones and
// tablets on the same network.
export default defineConfig(({ mode }) => {
  const cert = join(dirname(fileURLToPath(import.meta.url)), ".cert");
  const https =
    mode === "lan"
      ? { key: readFileSync(join(cert, "key.pem")), cert: readFileSync(join(cert, "cert.pem")) }
      : undefined;
  return {
    base: "./",
    define: { __BUILD__: JSON.stringify(buildName()) },
    server: { port: mode === "lan" ? 5444 : 5181, https },
    build: { target: "es2024", assetsInlineLimit: 0 },
    plugins: [fontLicense()],
  };
});
