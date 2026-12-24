// Removes peer dependencies from a CycloneDX SBOM that `pnpm sbom` wrote for
// this package, and everything reachable only through them.
//
// A peer dependency is provided by the app, not by the package that names it:
// SvelteKit lists Vite as one, yet Vite only builds the app and none of it
// ships. If the app does ship a peer (Svelte, say), it is one of the app's own
// dependencies and stays. pnpm's `--exclude-peers` should do this but, in
// pnpm 11.17, does not.
//
// Usage: node scripts/sbom-without-peers.mjs <in.cdx.json> <out.cdx.json>
// Run from the package the SBOM describes, after `pnpm install`.

import { existsSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import path from "node:path";

const [input, output] = process.argv.slice(2);
if (!input || !output) {
  console.error("usage: node scripts/sbom-without-peers.mjs <in.cdx.json> <out.cdx.json>");
  process.exit(2);
}

const bom = JSON.parse(readFileSync(input, "utf8"));
const root = bom.metadata.component["bom-ref"];
const components = new Map(bom.components.map((c) => [c["bom-ref"], c]));
const edges = new Map(bom.dependencies.map((d) => [d.ref, d.dependsOn ?? []]));

const npmName = (component) =>
  component.group ? `${component.group}/${component.name}` : component.name;

/** The folder of package `name` as Node would find it from `fromDir`. */
function packageDir(fromDir, name) {
  for (let dir = fromDir; ; dir = path.dirname(dir)) {
    const candidate = path.join(dir, "node_modules", name);
    if (existsSync(path.join(candidate, "package.json"))) return realpathSync(candidate);
    if (path.dirname(dir) === dir) throw new Error(`${name} not found from ${fromDir}`);
  }
}

const manifest = (dir) => JSON.parse(readFileSync(path.join(dir, "package.json"), "utf8"));

// Walk from the app, following every dependency except declared peers.
const dirs = new Map([[root, process.cwd()]]);
const kept = new Set([root]);
const queue = [root];
let dropped = 0;
while (queue.length > 0) {
  const ref = queue.shift();
  const dir = dirs.get(ref);
  const peers = new Set(Object.keys(manifest(dir).peerDependencies ?? {}));
  const next = [];
  for (const child of edges.get(ref) ?? []) {
    const component = components.get(child);
    if (!component) throw new Error(`${ref} depends on ${child}, which the SBOM does not list`);
    const name = npmName(component);
    if (peers.has(name)) {
      dropped += 1;
      continue;
    }
    next.push(child);
    if (kept.has(child)) continue;
    const childDir = packageDir(dir, name);
    const found = manifest(childDir).version;
    if (found !== component.version) {
      throw new Error(`${name}: the SBOM says ${component.version}, ${childDir} has ${found}`);
    }
    dirs.set(child, childDir);
    kept.add(child);
    queue.push(child);
  }
  edges.set(ref, next);
}

const before = bom.components.length;
bom.components = bom.components.filter((c) => kept.has(c["bom-ref"]));
bom.dependencies = bom.dependencies
  .filter((d) => kept.has(d.ref))
  .map((d) => ({ ...d, dependsOn: edges.get(d.ref) }));
writeFileSync(output, `${JSON.stringify(bom, null, 2)}\n`);
console.log(`${bom.components.length} of ${before} components kept; ${dropped} peer links removed`);
