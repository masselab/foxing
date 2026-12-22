import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { uploadEpub } from "./epub.mjs";
import { sessionCookieFor, uiCheckServer } from "./fixtures.mjs";

export const longTitle = "Donaudampfschifffahrtsgesellschaftskapitänswitwenrentenversicherungsanstaltsdirektorenstellvertreter";
export const longAuthor = "Rindfleischetikettierungsüberwachungsaufgabenübertragungsgesetzbeauftragter";
export const longSeries = "Weltraumabenteuerromanreihenfortsetzungsgeschichtensammlung";
export const longTag = "Wissenschaftlichefantastischeabenteuerliteratur";
export const longPublisher = "Verlagsgesellschaftfürwissenschaftlicheunterhaltungsliteratur";
export const longDeviceName = "Liseuse_du_salon_de_la_bibliotheque_principale_avec_un_nom_sans_aucune_espace_pour_couper";

const fixturesPath = join(import.meta.dirname, "test-results", "ui-check-fixtures.json");
const chapter = '<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head><body><p>Chapitre de contrôle.</p><img src="pixel.png" alt="pixel"/></body></html>';
const book = { language: "fr", description: "Livre de contrôle visuel.", image: true };

async function send(method, path, cookie, body) {
  const response = await fetch(`${uiCheckServer.url}${path}`, {
    method,
    headers: { "Content-Type": "application/json", Cookie: `foxing_session=${cookie}` },
    body: body && JSON.stringify(body),
  });
  if (!response.ok) throw new Error(`${method} ${path} failed with ${response.status}: ${await response.text()}`);
  return response.json();
}

export async function seedUiCheck() {
  const { url, username, password } = uiCheckServer;
  const cookie = await sessionCookieFor(username, password, url);
  await uploadEpub(url, cookie, "UI Fixture", "UI Check", 1, chapter, book);
  const long = await uploadEpub(url, cookie, longTitle, longAuthor, 1, chapter, book);
  const books = await send("GET", "/api/books", cookie);
  const longBook = books.find((entry) => entry.title === longTitle);
  await send("PATCH", `/api/books/${longBook.id}`, cookie, {
    title: longTitle,
    authors: longAuthor,
    series: longSeries,
    series_index: "12.5",
    tags: `${longTag}, SF, Classique`,
    publisher: longPublisher,
    published: "1987-11-24",
    languages: "de, fr, en",
    isbn: "0-441-01359-7",
  });
  await send("POST", "/api/devices", cookie, { name: longDeviceName, email: "camille.martin_paperwhite_signature_edition@kindle.com", kind: "Kindle" });
  writeFileSync(fixturesPath, JSON.stringify({ readerFileId: long.file_ids[0] }));
}

export const readUiCheckFixtures = () => JSON.parse(readFileSync(fixturesPath, "utf8"));
