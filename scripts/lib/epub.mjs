import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

const containerXml = `<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>`;

function packageXml(title, author) {
  return `<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>${title}</dc:title><dc:creator>${author}</dc:creator><dc:identifier id="id">${title}-${author}</dc:identifier><dc:language>en</dc:language></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>`;
}

export function buildEpub(title, author) {
  const dir = mkdtempSync(join(tmpdir(), "calibre-epub-"));
  try {
    const files = {
      "mimetype": "application/epub+zip",
      "META-INF/container.xml": containerXml,
      "OEBPS/content.opf": packageXml(title, author),
      "OEBPS/ch1.xhtml": `<html xmlns="http://www.w3.org/1999/xhtml"><body><h1>${title}</h1><p>Fixture chapter for ${title}.</p></body></html>`,
    };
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

export async function uploadEpub(baseUrl, sessionCookie, title, author) {
  const form = new FormData();
  form.append("file", new Blob([buildEpub(title, author)], { type: "application/epub+zip" }), `${title}.epub`);
  const response = await fetch(`${baseUrl}/api/books/upload`, {
    method: "POST",
    headers: { Cookie: `calibre_session=${sessionCookie}`, Accept: "application/json" },
    body: form,
  });
  if (response.status !== 201) throw new Error(`upload of ${title} failed with ${response.status}: ${await response.text()}`);
  return response.json();
}
