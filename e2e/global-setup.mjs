import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { uploadEpub } from "./epub.mjs";
import { baseUrl, password, seededBooks, seededFilesPath, sessionCookieFor, username } from "./fixtures.mjs";
import { seedUiCheck } from "./ui-check-fixtures.mjs";

async function seedIslands() {
  const sessionCookie = await sessionCookieFor(username, password);
  const seededFiles = {};
  for (const book of seededBooks) {
    const created = await uploadEpub(baseUrl, sessionCookie, book.title, book.author, book.chapters ?? 1, book.firstChapter);
    seededFiles[book.title] = created.file_ids[0];
  }
  writeFileSync(seededFilesPath, JSON.stringify(seededFiles));
}

export default async function seedLibraries() {
  mkdirSync(dirname(seededFilesPath), { recursive: true });
  await seedIslands();
  await seedUiCheck();
}
