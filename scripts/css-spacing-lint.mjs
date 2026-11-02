import { readFileSync, writeFileSync, existsSync } from "node:fs";

const spacingProperty = /^(padding|margin)(-(top|right|bottom|left|inline|block)(-(start|end))?)?$|^(gap|row-gap|column-gap)$/;
const lengthToken = /^-?(\d*\.?\d+)(px|rem|em)$/;

function parseArguments(argv) {
  const options = { scale: [0, 1, 2, 4, 8, 12, 16, 24, 32, 48, 64], baseline: null, update: false, rootFontPx: 16, files: [] };
  for (let i = 0; i < argv.length; i++) {
    const argument = argv[i];
    if (argument === "--scale") options.scale = argv[++i].split(",").map(Number);
    else if (argument === "--baseline") options.baseline = argv[++i];
    else if (argument === "--root-font") options.rootFontPx = Number(argv[++i]);
    else if (argument === "--update-baseline") options.update = true;
    else options.files.push(argument);
  }
  if (options.files.length === 0) {
    console.error("usage: css-spacing-lint.mjs [--scale 0,4,8,...] [--baseline file] [--update-baseline] [--root-font 16] <css files>");
    process.exit(2);
  }
  return options;
}

function splitValue(value) {
  const tokens = [];
  let depth = 0;
  let current = "";
  for (const character of value.trim()) {
    if (character === "(") depth++;
    if (character === ")") depth--;
    if (/\s/.test(character) && depth === 0) {
      if (current) tokens.push(current);
      current = "";
    } else {
      current += character;
    }
  }
  if (current) tokens.push(current);
  return tokens;
}

function toPixels(token, rootFontPx) {
  const match = lengthToken.exec(token);
  if (!match) return null;
  const amount = Number(match[1]);
  return Math.round((match[2] === "px" ? amount : amount * rootFontPx) * 100) / 100;
}

export function findOffScale(source, file, scale, rootFontPx = 16) {
  const withoutComments = source.replace(/\/\*[\s\S]*?\*\//g, (comment) => comment.replace(/[^\n]/g, " "));
  const findings = [];
  withoutComments.split("\n").forEach((line, index) => {
    for (const declaration of line.split(";")) {
      const colon = declaration.indexOf(":");
      if (colon === -1) continue;
      const property = declaration.slice(0, colon).split("{").pop().replace(/[}\s]/g, "");
      if (!spacingProperty.test(property)) continue;
      for (const token of splitValue(declaration.slice(colon + 1).replace(/!important/g, "").replace(/}/g, " "))) {
        const pixels = toPixels(token, rootFontPx);
        if (pixels === null) continue;
        if (!scale.includes(Math.abs(pixels))) findings.push({ file, line: index + 1, property, value: token, pixels });
      }
    }
  });
  return findings;
}

function keyOf(finding) {
  return `${finding.file}|${finding.property}|${finding.value}`;
}

function main() {
  const options = parseArguments(process.argv.slice(2));
  const findings = options.files.flatMap((file) => findOffScale(readFileSync(file, "utf8"), file, options.scale, options.rootFontPx));
  const counts = {};
  findings.forEach((finding) => { counts[keyOf(finding)] = (counts[keyOf(finding)] ?? 0) + 1; });

  if (options.update) {
    if (!options.baseline) { console.error("--update-baseline needs --baseline <file>"); process.exit(2); }
    writeFileSync(options.baseline, JSON.stringify(counts, Object.keys(counts).sort(), 2) + "\n");
    console.log(`baseline written: ${findings.length} off-scale values in ${Object.keys(counts).length} distinct entries`);
    return;
  }

  const baseline = options.baseline && existsSync(options.baseline) ? JSON.parse(readFileSync(options.baseline, "utf8")) : {};
  const seen = {};
  const added = findings.filter((finding) => {
    const key = keyOf(finding);
    seen[key] = (seen[key] ?? 0) + 1;
    return seen[key] > (baseline[key] ?? 0);
  });
  const scaleText = options.scale.join(", ");
  added.forEach((finding) => console.error(`${finding.file}:${finding.line}: ${finding.property}: ${finding.value} (${finding.pixels}px) is not on the spacing scale [${scaleText}]`));
  const remaining = findings.length - added.length;
  if (added.length) {
    console.error(`spacing lint failed: ${added.length} new off-scale value(s)`);
    process.exit(1);
  }
  console.log(`spacing lint ok (${remaining} legacy off-scale value(s) still in the baseline)`);
}

if (import.meta.url === `file://${process.argv[1]}`) main();
