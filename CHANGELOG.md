# Changelog

## 0.4.0 — 2026-12-23

### Library
- **Imperfect metadata no longer refuses a book.** An invalid ISBN, a date such as "May 2011", an unknown language, a tag or a series number that cannot be used is left out and the book is added, whether it is uploaded, dropped in the watched folder or imported from Calibre. A book without an author is listed as "No author", and a file without a title takes its file name (`Author - Title.pdf` gives both). The catalog says which details to check after an upload, the upload API lists them in `fields_to_check`, the server log names them for the watched folder, and the Calibre report lists them in `warnings`. Titles, authors and descriptions over the length limits are still refused.
- The title, author and subject of a PDF come from its document information. Before, a PDF with bookmarks could be named after its last bookmark ("Index").
- Languages written out ("English", "français") are accepted in book files and in the book editor.
- **Watched folder.** Set `AUTO_IMPORT_PATH` and every EPUB or PDF put in that folder is imported like an upload once it stops changing, then deleted from the folder. A file that cannot be imported moves to `failed/` with a `.error.txt` file giving the reason.
- **Search online** for a book's details from the book editor: Open Library and Google Books are queried with the title and first author in the form (Google Books needs `GOOGLE_BOOKS_API_KEY`), and each answer is listed with its cover, publisher, date, ISBN and summary. **Use** fills the summary, publisher, date, languages and ISBN in the form and proposes the cover; nothing changes until **Save**, and the current cover can be kept. A service that is unreachable, too slow, answers an error or too much is named in the list. Covers are downloaded by the server and refused unless they decode as an image. `GET /api/metadata/lookup?title=&author=`, `GET /api/metadata/covers/{source}/{reference}` and `PUT /api/books/{id}/cover` (members).
- Covers are shown whole in the library grid, the book editor and the online search results. They were cropped to fit a 2:3 frame, so a wider or squarer cover lost its sides or its top and bottom.
- Deleting a book returns to the catalog as it was: the sort, filters, search and page are kept. Before, they were all reset. Pressing Enter in the search field keeps the sort and filters too.
- ISO 639-2 bibliographic language codes (`fre`, `ger`, …) are accepted as languages.

### Reader
- **Reading position.** Each account's place in an EPUB book is saved as it reads (chapter and position in the chapter, plus the share of the book read), and the reader reopens there on any device, in pages or scrolling mode. `GET/PUT /api/books/{file_id}/progress`; a save may carry only a `percentage`, which the reader maps back to a chapter.
- **Bookmarks.** The bookmark button in the reader header marks the open page (or removes its bookmark); bookmarks are named after the first words of the page and listed in a Bookmarks tab of the Contents panel, in reading order with their section and share of the book. They are private to each account, at most 500 per book, and go away with the account or the book file. `GET/POST /api/books/{file_id}/bookmarks`, `DELETE /api/bookmarks/{id}`.
- **Reading status.** Each account marks a book as Want to read, Reading, Read or Abandoned from the chips in the book details; pressing the selected chip clears it. Saving a reading position marks an unmarked or wanted book as Reading, and leaves Read and Abandoned as they are. `GET/PUT/DELETE /api/books/{id}/reading-status`.
- **Hardcover sync.** With `HARDCOVER_CLIENT_ID` set, each account can connect its Hardcover library from My account (a code to enter at hardcover.app/link, no password or token typed into Foxing) and its reading statuses are synced both ways every 5 minutes or on demand, matched by ISBN: Foxing's statuses are sent to Hardcover, and those changed on Hardcover are applied to the books of the library, the latest change winning. The sign-in is stored encrypted with `APP_SECRET`.
- Fixed in the paged layout: the page count shrank as pages were turned, so the reader could skip a chapter's last pages; taps on links inside a chapter no longer turn the page.

### E-readers
- **Send progress.** Sending a book to an e-reader closes the dialog at once and a notification in the corner follows the send: it says when the book has gone, or why it failed with a **Retry** button. The notification follows you to other pages, and the send now goes on even when you leave the page. Before, leaving the page before the mail server had accepted the message cancelled the send without a word. `POST /api/books/{file_id}/send-to-device` answers `202` with a `delivery_id`, and `GET /api/deliveries/{delivery_id}` gives its state (`sending`, `sent` or `failed` with the HTTP status of the failure) to the account that sent it, for 24 hours.
- **KOReader progress sync.** Foxing serves KOReader's progress sync protocol under `/kosync`: set it as the custom sync server in KOReader's Progress sync menu and log in with your username and an app password, and your KOReader devices resume each other's position. Registration from KOReader is refused (accounts are made in Foxing), and app passwords created before this release must be created again to log in to the sync.

### Interface
- English is the default language when the browser asks for neither English nor French. It was French.

### Deployment
- Each stable or pre-release version gets a GitHub Release with its changelog section.
- `compose.yaml` passes every variable of `.env` to the server. Before, only the ones it listed got through, so `DELIVERY_SENDS_PER_HOUR`, `RUST_LOG` and the online metadata URLs set in `.env` were ignored.

## 0.3.1 — 2026-12-16

### Interface
- New logo, a fox face drawn as an open book: browser tab icon (SVG, with `.ico` and Apple touch icon fallbacks), site header, sign-in page and documentation site.

### Library
- **Several authors per book**, in order. A Calibre import keeps every author of a book and its sort name ("Pratchett, Terry") instead of merging them into one "A, B" author. EPUB uploads read every `dc:creator` and `dc:contributor` with its role and `file-as`. A PDF Author entry is split on `;` and `&` (never on commas).
- Translators, illustrators, editors and other contributors are kept with their role, shown in the book details and listed as `<contributor>` in OPDS. The OPDS feed lists each author in its own `<author>` element.
- Edit several authors in the book details by separating them with `&`.
- The author sort uses each author's sort name (surname first), and search matches any author of a book.
- The metadata edit endpoint (`PATCH /api/books/{id}`) takes `authors` instead of `author_name`, and book JSON carries `contributors` instead of `author_name`.
- **Series and tags.** A Calibre import keeps each book's series, its number (1.5 stays 1.5) and its tags. EPUB uploads read the EPUB 3 series collection (`belongs-to-collection`), Calibre's `calibre:series` metadata and `dc:subject` tags. Edit the series, number and comma-separated tags in the book details.
- Filter the catalog by series (`?series=`) or tag (`?tag=`) from the links in the book details; a series lists its books in order (`sort=series`). Search also matches series and tag names. A series or tag disappears with its last book.
- **Publisher, publication date, languages and ISBN.** A Calibre import keeps the publisher, the publication date (Calibre's "undefined" date is left out), the languages in order, every identifier (ISBN, Goodreads, …, plus Calibre's book UUID as `calibre`) and the sort title. EPUB uploads read `dc:publisher`, `dc:date` (the publication event first), `dc:language`, `dc:identifier` and the title's `file-as`. Dates keep their precision (`1987`, `1987-11` or `1987-11-24`); languages are ISO 639 codes; ISBN-10 is stored as ISBN-13 after its check digit is verified. Edit them in the book details.
- Filter the catalog by language (`?language=fr`) or publisher (`?publisher=`). The title sort uses the sort title ("Huitième Couleur, La"). OPDS entries carry `dc:language`, `dc:publisher`, `dc:issued`, the ISBN as `dc:identifier` and tags as `<category>`.
- `PATCH /api/books/{id}` also takes `publisher`, `published`, `languages` (comma-separated) and `isbn`; leaving one out clears it.
- **Importing a Calibre library again updates the books already imported** (matched by file SHA-256) instead of skipping them, and the import report counts them as updated. This repairs books imported by 0.3 or earlier: an "A, B" author becomes two authors and the merged author is removed, and the series, tags and publication details are filled in. Calibre's added date becomes the book's added date, for new and updated books.
- **Shelves**. Shared shelves are visible to everyone and managed by admins; any account can keep private shelves that only it sees (another account's shelf answers 404). Names are unique among shared shelves and among one account's shelves, ignoring case. A book can sit on several shelves; deleting a shelf keeps its books, deleting a book or an account removes it from its shelves. `GET/POST /api/shelves`, `PATCH/DELETE /api/shelves/{id}`, `PUT/DELETE /api/shelves/{id}/books/{book_id}`; the catalog and `/api/books` filter with `?shelf=`; OPDS lists shelves under `/opds/shelves` with one feed per shelf.
- A signed-in reader picks a shelf from the **Shelf** menu above the catalog controls, grouped into shared shelves and their own, with each shelf's book count; "All shelves" clears it.
- **Browse by author and series.** Each author named on a book card links to their books (`?author=`, exact name, any role), shown as an "Author" chip like the other filters. OPDS gains `/opds/authors` and `/opds/series`: alphabetical navigation feeds with the number of books, 100 entries per page (`?page=`), each leading to the author's books by title or the series in its order.

### Reader
- **Contents** panel in the reader: EPUB books list their table of contents (EPUB 3 navigation document, or the EPUB 2 NCX) with nested sections, the current chapter highlighted, and a tap jumps to the chapter or section. PDF files with bookmarks get the same panel, which scrolls to the bookmarked page. It follows the reader theme; on phones it opens from the chapter counter in the bottom bar.
- **Pages or scrolling.** EPUB chapters are now laid out as pages by default: turn them with the arrows, the arrow keys, a swipe or a tap near the left or right edge, and a small counter shows the page within the chapter. Going back from a chapter's first page opens the previous chapter on its last page, and a section picked in the Contents opens on the page that holds it. The new **Aa** display panel switches between pages and continuous scrolling, and holds the theme and text size; the choice is remembered with the other reader preferences.

### Accounts
- **Settings → Users** page for admins: list accounts, create one with a role, change a role, reset a password (closes that account's sessions) and delete an account. The last admin cannot be demoted or deleted.
- **My account** page, linked from the account dialog: every user can change their own password, which closes their other sessions.
- **App passwords** for OPDS apps under **My account**: one per device, shown once, read-only, revocable, with the date of last use. They keep working while the account password is locked out.

### Single sign-on
- Optional trusted reverse-proxy sign-in (`TRUSTED_PROXY_AUTH`, off by default): behind an authenticating (forward-auth) reverse proxy, Foxing signs in the user named by `Remote-User`, creates the account on first sight and can map an admin list or group to the admin role. The proxy is recognised by its TCP address (`TRUSTED_PROXY_CIDRS`, required), never by `X-Forwarded-For`.
- The OPDS feed links covers and downloads under `/opds/covers/…` and `/opds/books/…/download`, so a proxy can leave only `/opds/*` outside its sign-in. The `/api/…` paths keep working.

### Security
- **Sending a book by email is limited.** A member can only send to an e-reader registered under **Settings > Devices** (any other address gets `403`); admins can still send to any address. Each account may send `DELIVERY_SENDS_PER_HOUR` books per hour (20 by default), then gets `429` with `Retry-After`. At most two sends run at once, the others wait their turn, and each send is logged with the account, the recipient's domain, the size and the result. A send of a large file holds one copy less in memory.
- HTTP Basic credentials only open read-only `GET` routes. Settings, account pages and every change (uploads, edits, deletions, sending to a device) now need a web session; a script that used Basic auth for those must sign in through `/api/auth/login` instead.

### Book import
- EPUB package files may use any HTML5 named character entity (`&euro;`, `&hearts;`…), not only the 24 accepted before.
- PDF titles, authors and descriptions read from XMP metadata now decode numeric character references (`&#233;`) and every HTML entity.

### Fixes
- Saving a plugin's settings form no longer wipes its stored configuration. The form shows the stored values, keeps a saved secret when its field is left empty (a box clears it), stores an unchecked box as `false`, a list as a list and refuses a number that does not parse.
- Dropping several ebooks on the catalog imports all of them instead of only the first. The page shows "Uploading N files" while they are sent, then how many books were added and how many files were refused and why; one refused file does not undo the others. The **Add book** picker accepts several files. With more than one file, `POST /api/books/upload` answers a list with one result per file; one file still gets `201` with the book.
- Signing in or out from the account dialog reloads the page, so nothing rendered for the previous session stays on screen. After signing out, a protected page goes to the sign-in page and back to it after signing in again. A failed sign-out now shows its error.
- A Calibre `metadata.db` with a missing title, folder or format, or a description that is not text, no longer breaks the import: that book is skipped with a reason in the report, the other books are imported and nothing is left behind.

### Container image
- Every push to `main` publishes a development image tagged `edge` (and `sha-<commit>`); `latest` still moves only on stable releases.
- Pre-release tags such as `v0.4.0-rc.1` publish their own image tag without moving `latest` or `X.Y`.

### Documentation
- Documentation site at <https://masselab.github.io/foxing/>, built with mdBook from the README, changelog, contributing guide and security policy.
- The README documents every environment variable the server reads, with its default for the binary and for the image, the accepted boolean values, the `.app_secret` file created when `APP_SECRET` is unset, and the exact environment a plugin receives.

## 0.3.0 — 2026-12-11

### Breaking changes
- On an empty database the server refuses to start unless `ADMIN_USERNAME` and `ADMIN_PASSWORD` are both set.
- The bundled Caddy reverse proxy, `Caddyfile`, `compose.public.yaml` and the `DOMAIN` setting are gone: put Foxing behind your own reverse proxy or tunnel and set `COOKIE_SECURE=true` behind HTTPS.
- Foxing no longer ships any plugin. Plugins live in the `foxing-data` volume: copy anything kept in `./plugins` into it.

### Security
- Every response sends a content security policy and `X-Content-Type-Options: nosniff`.
- The stylesheet link is versioned by its content hash.

### Plugins
- Plugin uploads work with Docker Compose: plugins are stored in the `foxing-data` volume instead of a read-only `./plugins` mount.

### Reader and interface
- PDF reader for phones and tablets: pages are rendered on the server as images.
- Swipe and the arrow keys turn pages on the chapter text; the chapter frame stays sandboxed without scripts.
- Previous and Next bar on touch tablets; the reader fits the dynamic viewport height.
- Account dialog buttons are no longer squeezed on small screens; keyboard hints are hidden on touch screens; mobile keyboards show a search key.
- A broken cover image falls back to the placeholder cover.
- The drop overlay appears only when files are dragged.

### Dependencies
- `zip` 9 and `lettre` 0.11.26 (fixes RUSTSEC-2026-0665 to RUSTSEC-2026-0669).

## 0.2.0 — 2026-11-15

### Interface
- New plain "ink on paper" look across the library, settings, e-reader page and book sheet, with the Epilogue interface font.
- One shared header and footer on every page; navigation fits 320 px phones.
- Translated error pages for browsers; HTML error page for unknown addresses.
- Forms mark refused fields, focus the first one and explain errors in the page language.
- Book details open from the keyboard; skip link from the grid to the pager.

### Catalog and OPDS
- Faster paging: pages are sought through sort-key indexes, and only the summaries of the page are loaded.
- OPDS acquisition feeds and the browser portal are paged; OPDS responses send `Vary` and a short private `Cache-Control`.
- An author is removed once their last book moves away or is deleted.

### Reader
- Parsed packages are cached per stored file; resources keep their manifest media type.
- The chapter counter follows links opened inside a chapter.
- A translated page is shown when a chapter cannot be read; a missing stored file answers 404.

### E-readers and email
- Delivery and SMTP test emails are written in the sender's language.
- The same e-reader address cannot be registered twice; long device names wrap.

### Plugins
- A plugin can convert an upload to another format (`output_format`) and set its own timeout (`timeout_secs`).

## 0.1.0 — 2026-10-12

First release.

- Upload EPUB and PDF; metadata from EPUB OPF and PDF Info/XMP; duplicate detection by SHA-256; metadata editing.
- Server-rendered catalog with live search, sort, format filter and paging; dark, light and black themes; English and French.
- In-browser EPUB reader with sandboxed content.
- OPDS 1.2 catalog, browser portal with a Kindle guide, send-to-device by email.
- Calibre library import.
- EPUB compression.
- Accounts with Argon2id, admin and member roles, sign-in lockout and CSRF checks.
- External process plugins, upload disabled by default.
- Docker image for linux/amd64 and linux/arm64, Compose with an optional Caddy profile.
