// Exercise the same recovery module without building the Tauri desktop shell.
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const temporary = mkdtempSync(join(tmpdir(), "restic-recovery-tests-"));
try {
  // Match the native dependencies already used by src-tauri/Cargo.toml.
  writeFileSync(
    join(temporary, "Cargo.toml"),
    `
[package]
name = "restic-recovery-tests"
version = "0.1.0"
edition = "2021"
[lib]
path = ${JSON.stringify(resolve(root, "src-tauri/src/recovery.rs"))}
[dev-dependencies]
serde_json = "^1.0"
[target.'cfg(not(target_os = "windows"))'.dependencies]
nix = "^0.30"
[target.'cfg(target_os = "windows")'.dependencies]
windows-sys = { version = "^0.61", features = ["Win32_Storage_FileSystem"] }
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
