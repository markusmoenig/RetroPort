import { build } from "esbuild";
import { execFileSync } from "node:child_process";
import { cp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const website = dirname(fileURLToPath(import.meta.url));
const repo = resolve(website, "..");
const output = join(website, "dist");
const wasm = join(output, "wasm");
const bindgen = process.env.WASM_BINDGEN || "wasm-bindgen";
const bindgenVersion = "0.2.129";

function run(command, args) {
  execFileSync(command, args, { cwd: repo, stdio: "inherit" });
}

const version = execFileSync(bindgen, ["--version"], { encoding: "utf8" }).trim();
if (version !== `wasm-bindgen ${bindgenVersion}`) {
  throw new Error(`Expected wasm-bindgen ${bindgenVersion}, found ${version}.`);
}
const metadata = JSON.parse(execFileSync("cargo", ["metadata", "--locked", "--no-deps", "--format-version", "1"], {
  cwd: repo,
  encoding: "utf8",
}));

run("cargo", ["build", "--locked", "--release", "-p", "retroport-web", "--target", "wasm32-unknown-unknown"]);
await rm(output, { recursive: true, force: true });
await mkdir(wasm, { recursive: true });
run(bindgen, [
  "--target", "web", "--no-typescript", "--out-dir", wasm,
  join(metadata.target_directory, "wasm32-unknown-unknown", "release", "retroport_web.wasm"),
]);
run("cargo", ["run", "--locked", "-p", "retroport-catalogue", "--", join(output, "catalog")]);

for (const name of ["mgba", "snes9x"]) {
  const emulator = join(website, "node_modules", "@wasm-gaming", `${name}-wasm`);
  await cp(join(emulator, "dist", name), join(output, name), { recursive: true });
}
const emulatorjs = join(website, "node_modules", "@emulatorjs");
const emulatorjsData = join(emulatorjs, "emulatorjs", "data");
const emulatorjsOut = join(output, "emulatorjs");
await mkdir(join(emulatorjsOut, "cores", "reports"), { recursive: true });
for (const name of ["loader.js", "version.json", "src", "compression"]) {
  await cp(join(emulatorjsData, name), join(emulatorjsOut, name), { recursive: true });
}
// Use the package's unmodified browser scripts in the order expected by its loader.
const emulatorScripts = ["emulator", "nipplejs", "shaders", "storage", "gamepad", "GameManager", "socket.io.min", "compression"];
const emulatorSources = await Promise.all(emulatorScripts.map((name) =>
  readFile(join(emulatorjsData, "src", `${name}.js`), "utf8")));
await writeFile(join(emulatorjsOut, "emulator.min.js"), emulatorSources.join("\n;\n"));
await cp(join(emulatorjsData, "emulator.css"), join(emulatorjsOut, "emulator.min.css"));
for (const core of ["puae", "vice_x64sc", "stella2014", "genesis_plus_gx"]) {
  const pkg = join(emulatorjs, `core-${core}`);
  for (const suffix of ["-wasm.data", "-legacy-wasm.data"]) {
    await cp(join(pkg, core + suffix), join(emulatorjsOut, "cores", core + suffix));
  }
  await cp(join(pkg, "reports", `${core}.json`), join(emulatorjsOut, "cores", "reports", `${core}.json`));
}
await mkdir(join(output, "licenses"), { recursive: true });
await cp(join(emulatorjs, "emulatorjs", "LICENSE"), join(output, "licenses", "EmulatorJS-GPL-3.0.txt"));
for (const notice of ["VICE-GPL-2.0.txt", "PUAE-GPL-2.0.txt", "Stella-GPL-2.0.txt", "Stella-Copyright.txt", "Genesis-Plus-GX.txt"]) {
  await cp(join(repo, "cores", "licenses", notice), join(output, "licenses", notice));
}
await cp(join(website, "node_modules", "jsnes", "LICENSE"), join(output, "licenses", "JSNES-Apache-2.0.txt"));
for (const filename of ["index.html", "retroport.svg", "THIRD-PARTY.html"]) {
  await cp(join(website, filename), join(output, filename));
}
await cp(join(website, "licenses"), join(output, "licenses"), { recursive: true });
await cp(join(repo, "library-ui", "fonts", "OFL.txt"), join(output, "licenses", "Inter-OFL.txt"));
await build({
  entryPoints: [join(website, "src", "app.jsx")],
  outdir: output,
  bundle: true,
  format: "esm",
  jsx: "automatic",
  minify: true,
  define: { "process.env.NODE_ENV": '"production"' },
  loader: { ".ttf": "file" },
});
console.log(`RetroPort website built in ${output}`);
