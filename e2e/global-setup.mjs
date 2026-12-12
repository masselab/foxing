import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { uploadEpub } from "../scripts/lib/epub.mjs";
import { baseUrl, password, seededBooks, seededFilesPath, sessionCookieFor, username } from "./fixtures.mjs";

export default async function seedLibrary() {
  if (!username || !password) throw new Error("set ISLANDS_E2E_USERNAME and ISLANDS_E2E_PASSWORD (or ADMIN_USERNAME and ADMIN_PASSWORD)");
  const sessionCookie = await sessionCookieFor(username, password);
  const seededFiles = {};
  for (const book of seededBooks) {
    const created = await uploadEpub(baseUrl, sessionCookie, book.title, book.author, book.chapters ?? 1, book.firstChapter);
    seededFiles[book.title] = created.file_ids[0];
  }
  mkdirSync(dirname(seededFilesPath), { recursive: true });
  writeFileSync(seededFilesPath, JSON.stringify(seededFiles));
}
