import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

const containerXml = `<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>`;

const pixelPng = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64");

function packageXml(title, author, chapterCount, { language = "en", description, image = false }) {
  const chapters = Array.from({ length: chapterCount }, (_, index) => index + 1);
  const manifest = chapters.map((n) => `<item id="ch${n}" href="ch${n}.xhtml" media-type="application/xhtml+xml"/>`).join("");
  const spine = chapters.map((n) => `<itemref idref="ch${n}"/>`).join("");
  const summary = description ? `<dc:description>${description}</dc:description>` : "";
  const picture = image ? `<item id="img" href="pixel.png" media-type="image/png"/>` : "";
  return `<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>${title}</dc:title><dc:creator>${author}</dc:creator><dc:identifier id="id">${title}-${author}</dc:identifier><dc:language>${language}</dc:language>${summary}</metadata><manifest>${manifest}${picture}<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest><spine toc="ncx">${spine}</spine></package>`;
}

function ncxXml(title, chapterCount) {
  const points = Array.from({ length: chapterCount }, (_, index) => index + 1)
    .map((n) => `<navPoint id="p${n}" playOrder="${n}"><navLabel><text>Chapter ${n}</text></navLabel><content src="ch${n}.xhtml"/></navPoint>`)
    .join("");
  return `<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head/><docTitle><text>${title}</text></docTitle><navMap>${points}</navMap></ncx>`;
}

export function buildEpub(title, author, chapterCount = 1, firstChapter = undefined, options = {}) {
  const dir = mkdtempSync(join(tmpdir(), "foxing-epub-"));
  try {
    const files = {
      "mimetype": "application/epub+zip",
      "META-INF/container.xml": containerXml,
      "OEBPS/content.opf": packageXml(title, author, chapterCount, options),
      "OEBPS/toc.ncx": ncxXml(title, chapterCount),
    };
    for (let n = 1; n <= chapterCount; n += 1) {
      files[`OEBPS/ch${n}.xhtml`] = `<html xmlns="http://www.w3.org/1999/xhtml"><body><h1>${title} chapter ${n}</h1><p>Fixture chapter ${n} for ${title}.</p></body></html>`;
    }
    if (firstChapter !== undefined) files["OEBPS/ch1.xhtml"] = firstChapter;
    if (options.image) files["OEBPS/pixel.png"] = pixelPng;
    for (const [name, content] of Object.entries(files)) {
      mkdirSync(dirname(join(dir, name)), { recursive: true });
      writeFileSync(join(dir, name), content);
    }
    const target = join(dir, "book.epub");
    execFileSync("zip", ["-X0q", target, "mimetype"], { cwd: dir });
    execFileSync("zip", ["-Xrq", target, "META-INF", "OEBPS"], { cwd: dir });
    return readFileSync(target);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

export async function uploadEpub(baseUrl, sessionCookie, title, author, chapterCount = 1, firstChapter = undefined, options = {}) {
  const form = new FormData();
  form.append("file", new Blob([buildEpub(title, author, chapterCount, firstChapter, options)], { type: "application/epub+zip" }), `${title}.epub`);
  const response = await fetch(`${baseUrl}/api/books/upload`, {
    method: "POST",
    headers: { Cookie: `foxing_session=${sessionCookie}`, Accept: "application/json" },
    body: form,
  });
  if (response.status !== 201) throw new Error(`upload of ${title} failed with ${response.status}: ${await response.text()}`);
  return response.json();
}
