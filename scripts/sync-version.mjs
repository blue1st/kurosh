#!/usr/bin/env node
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

const version = process.argv[2]?.replace(/^v/, "").trim();
if (!version || !/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$/.test(version)) {
  console.error(`Usage: node scripts/sync-version.mjs <semver> (got: "${process.argv[2] ?? ""}")`);
  process.exit(1);
}

const root = process.cwd();

// 1. Sync src-tauri/tauri.conf.json
const tauriConfPath = resolve(root, "src-tauri/tauri.conf.json");
const tauriConf = JSON.parse(readFileSync(tauriConfPath, "utf8"));
tauriConf.version = version;
writeFileSync(tauriConfPath, `${JSON.stringify(tauriConf, null, 2)}\n`);

// 2. Sync src-tauri/Cargo.toml ([package] section version)
const cargoTomlPath = resolve(root, "src-tauri/Cargo.toml");
const cargoToml = readFileSync(cargoTomlPath, "utf8");
const updatedCargoToml = cargoToml.replace(
  /(\[package\][\s\S]*?^version\s*=\s*")([^"]+)(")/m,
  `$1${version}$3`
);
if (updatedCargoToml === cargoToml && !cargoToml.includes(`version = "${version}"`)) {
  console.error("Failed to update version in src-tauri/Cargo.toml");
  process.exit(1);
}
writeFileSync(cargoTomlPath, updatedCargoToml);

// 3. Sync src-tauri/Cargo.lock (kurosh package entry) without invoking a full cargo build
const cargoLockPath = resolve(root, "src-tauri/Cargo.lock");
const cargoLock = readFileSync(cargoLockPath, "utf8");
const updatedCargoLock = cargoLock.replace(
  /(\[\[package\]\]\nname = "kurosh"\nversion = ")([^"]+)(")/,
  `$1${version}$3`
);
if (updatedCargoLock === cargoLock && !cargoLock.includes(`name = "kurosh"\nversion = "${version}"`)) {
  console.error("Failed to update kurosh version in src-tauri/Cargo.lock");
  process.exit(1);
}
writeFileSync(cargoLockPath, updatedCargoLock);

console.log(`Synced version ${version} to tauri.conf.json, Cargo.toml, and Cargo.lock`);
