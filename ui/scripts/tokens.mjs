// Génère src/styles/tokens.css depuis replica/design/tokens.json.
// Les valeurs vont dans :root (--luma-*), Tailwind v4 les mappe via @theme inline :
// un rebrand ne change que tokens.json, jamais les composants.
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const src = resolve(here, "../../replica/design/tokens.json");
const out = resolve(here, "../src/styles/tokens.css");
const t = JSON.parse(readFileSync(src, "utf8"));

const hex = /^#[0-9a-fA-F]{6}$/;
const root = [];
const theme = [];

for (const [k, v] of Object.entries(t.color)) {
  if (!hex.test(v)) throw new Error(`couleur invalide ${k}: ${v}`);
  root.push(`  --luma-${k}: ${v};`);
  theme.push(`  --color-${k}: var(--luma-${k});`);
}
root.push(`  --luma-font-sans: ${t.font.sans};`, `  --luma-font-mono: ${t.font.mono};`);
theme.push(`  --font-sans: var(--luma-font-sans);`, `  --font-mono: var(--luma-font-mono);`);

for (const [k, v] of Object.entries(t.type)) {
  root.push(`  --luma-text-${k}: ${v.size}px;`, `  --luma-leading-${k}: ${v.line}px;`, `  --luma-weight-${k}: ${v.weight};`);
  theme.push(`  --text-${k}: var(--luma-text-${k});`, `  --text-${k}--line-height: var(--luma-leading-${k});`);
}
for (const [k, v] of Object.entries(t.radius)) {
  root.push(`  --luma-radius-${k}: ${v}px;`);
  theme.push(`  --radius-${k}: var(--luma-radius-${k});`);
}
for (const [k, v] of Object.entries(t.shadow)) {
  root.push(`  --luma-shadow-${k}: ${v};`);
  theme.push(`  --shadow-${k}: var(--luma-shadow-${k});`);
}
for (const [k, v] of Object.entries(t.motion)) root.push(`  --luma-motion-${k}: ${v};`);
for (const [k, v] of Object.entries(t.size)) root.push(`  --luma-size-${k}: ${v}px;`);

const css = `/* GÉNÉRÉ par scripts/tokens.mjs depuis replica/design/tokens.json : ne pas éditer à la main. */
:root {
${root.join("\n")}
}

@theme inline {
  --spacing: 4px;
${theme.join("\n")}
}
`;
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, css);
console.log(`tokens.css : ${Object.keys(t.color).length} couleurs, ${Object.keys(t.type).length} tailles de texte`);
