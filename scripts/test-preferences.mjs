// Exercise the same preferences module without building the Tauri desktop shell.
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const temporary = mkdtempSync(join(tmpdir(), "restic-preferences-tests-"));
try {
  // Match the native dependencies already used by src-tauri/Cargo.toml.
  writeFileSync(
    join(temporary, "Cargo.toml"),
    `
[package]
name = "restic-preferences-tests"
version = "0.1.0"
edition = "2021"
[lib]
path = ${JSON.stringify(resolve(root, "src-tauri/src/preferences.rs"))}
[dependencies]
serde_json = "^1.0"
`,
  );
  const result = spawnSync(
    "cargo",
    ["test", "--manifest-path", join(temporary, "Cargo.toml"), ...process.argv.slice(2)],
    { stdio: "inherit" },
  );
  if (result.error) console.error(`Não foi possível executar o Cargo: ${result.error.message}`);
  process.exitCode = result.status ?? 1;
} finally {
  rmSync(temporary, { recursive: true, force: true });
}
