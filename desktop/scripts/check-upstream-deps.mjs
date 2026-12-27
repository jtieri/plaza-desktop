// The upstream UI is compiled from the submodule but resolves its packages from
// our node_modules, so every runtime dependency it declares has to be declared
// here too, at the same range. Run after bumping the submodule.

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

// Build-time packages the upstream sources import and we therefore need as well.
const SHARED_DEV = ['@vueuse/core', 'sass', 'typescript', 'vite', 'vue-tsc', '@vitejs/plugin-vue'];

const read = relative =>
  JSON.parse(readFileSync(fileURLToPath(new URL(relative, import.meta.url)), 'utf8'));

let upstream;
try {
  upstream = read('../upstream/package.json');
} catch {
  console.error('desktop/upstream is empty. Run: git submodule update --init');
  process.exit(1);
}
const ours = read('../package.json');

const wanted = {
  ...upstream.dependencies,
  ...Object.fromEntries(
    SHARED_DEV.filter(name => upstream.devDependencies?.[name]).map(name => [
      name,
      upstream.devDependencies[name],
    ]),
  ),
};
const have = { ...ours.dependencies, ...ours.devDependencies };

const problems = Object.entries(wanted)
  .filter(([name, range]) => have[name] !== range)
  .map(([name, range]) => `  ${name}: upstream wants ${range}, we have ${have[name] ?? 'nothing'}`);

if (problems.length > 0) {
  console.error(`package.json is out of step with desktop/upstream:\n${problems.join('\n')}`);
  process.exit(1);
}
console.log(`In step with upstream ${upstream.version} (${Object.keys(wanted).length} packages).`);
