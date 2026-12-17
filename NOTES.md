# OPDS browser: data layer notes

A log, oldest first: each dated part says what was true that day, and a later
part can overrule an earlier one. What the app does today is in README.md and
the code; the newest measurements and open questions are at the end.

What was decided, what was measured, and what is still open, for the data
layer (no UI yet). Measured 2026-12-08 on Rust 1.100.1 and the dessen runtime
in `dsn`, after an independent review and the changes it asked for. Estimates
are marked as estimates.

## Layout

| Where | What |
|---|---|
| `crates/opds/` | `no_std` + `alloc`, no xpui and no dessen. Tests run on the host: `cd crates/opds && cargo test` (its `.cargo/config.toml` picks the host target). |
| `crates/opds/src/json.rs` | Pull parser over a `Source` (`read_at(offset, out) -> Option<usize>`, None = a card error), read through a window of any size. Non-recursive skip; `\u` escapes, surrogate pairs, lone surrogates and invalid UTF-8 as U+FFFD. `Reader::error` tells `Storage` (the card) from `Malformed` (the document). |
| `crates/opds/src/url.rs` | Byte-level RFC 3986 resolution, percent-encoding. |
| `crates/opds/src/vocabulary.rs` | Link relations as bits, links (one rule for what a link allows: `Link::access`), language maps, contributor names. |
| `crates/opds/src/feed.rs` | A feed as one list of rows (navigation, group headings, publications), its pages chained by `next` read onto its end. `feed/chunks.rs`: the rows on the card, 16 to a chunk, one chunk in memory; `feed/reading.rs`: reading a page onto the list; `feed/parts.rs`: the runs of rows a screen shows; `feed/kept.rs`: the list's header on the card while its screen is covered, and back. |
| `crates/opds/src/publication.rs` | One publication's details, read again from its byte offset in the feed file; `summary`, `year`, `download`. |
| `crates/opds/src/pages.rs` | The navigation stack and the cache file of each page. |
| `crates/opds/src/download.rs` | Where a download goes (never over a file), its name as the firmware makes it. |
| `crates/opds/src/metadata.rs` | metadata.dev: lookup URLs, the fallback rule, the answer. |
| `crates/opds/src/catalogs.rs` | The saved catalog list (JSON), the built-in list, Add and Remove, a damaged file kept. |
| `crates/opds/src/text.rs` | HTML descriptions to plain paragraphs, cutting with an ellipsis, a date's year. |
| `crates/opds/src/lib.rs` | `Error`, dessen's error codes and what a failed fetch means. |
| `src/net.rs` | The one door to the device: it carries out what `opds` decides. A library module of the app (`src/lib.rs`), so the screens link only what they call. |
| `tests/fixtures/net/` | Saved answers, `dsn` `net=` layout. |

## Decisions

- **Parsing.** A hand-written pull parser reads the fetched file through a
  512-byte window on the stack (`net::WINDOW`; 1 KB until 2026-12-08, the
  half saves 512 B of stack for 2x the card reads). Nothing holds the
  document. No crate does this smaller (Memory, "JSON crates"). `peek` is
  inline with its refill out of line, and white space and skipped strings
  are scanned over the window's slice: about a quarter fewer instructions
  on every parse, for about 0.5 KB of code and no heap or stack.
- **Fetching.** Everything goes through `dsn_fetch_to_sd` into a file in the
  app's cache (`dsn_fs_folder`), then `dsn_fs_read_at`. Also for metadata.dev: the Dune ISBN
  answer is 656 bytes, but descriptions run to about 6,000 characters, and
  `net_request` would need the whole body in app memory. The device stages a
  fetch in `<dest>.part` and renames it only when complete (crosspoint-reader
  `HttpDownloader::downloadToFile`; the desktop runner the same), so a file
  under its name is always whole.
- **Navigation stack (`opds::pages`).** Levels 0 to 7 have two files each,
  `feed<level>a.json` and `feed<level>b.json`; levels 8 and deeper share
  `feed8a/b.json`. A page is fetched into the file the page on screen does
  not use (`Pages::take`), and becomes the page on screen only once indexed
  (`Pages::commit`): a failed fetch or a broken page leaves the shown page and
  its file alone. A file about to be written is taken from any page below
  that held it, so Back to that page says "fetch again" (`Back::Fetch`), never
  reads another page's file. Back re-reads its file without the network, and
  fetches again if the file is gone.
- **Long lists: the rows on the card (`feed/chunks.rs`).** A feed is one
  list, however many rows and pages it has. Its rows are written to the
  card as they are read, 16 to a chunk, each chunk two files beside the
  first page's feed file (`net::CardRows`, `<feed>.r<chunk>` for the rows,
  4 words each, and `.t<chunk>` for their text, written from memory as it
  is); one chunk at a time, the window, is in memory, written back when it
  changed and another is wanted (since 2026-12-13 the chunk it held before
  is kept too, while unchanged: see "Scrolling a long list"). Each rows
  file starts with an FNV-1a check over a format number, the chunk's
  number, the list's URL, its words and its text: a chunk that is
  missing, cut, damaged or another list's shows no rows, never a wrong
  one. The text is read back in 128-byte pieces
  through the stack onto the window's string (`utf8::push`, which carries
  a character cut by a piece's end), not through `String::from_utf8`.
  What a list holds in memory is the same for 32 rows as for 500 (the
  window, its rows' text, and 8 bytes a part): 946, 948 and 946 bytes on
  the host (`tests/data/chunks.rs`).
- **Infinite list.** A page's `next` is kept (where its href is in the
  file); the row three before the end (or the list of links holding it)
  carries XPUI's `on_appear`, and coming into sight it reads the next page
  onto the end of the same list (`Feed::append`): fetched to a file of its
  own (`<feed>.p<page>`), its URL kept as `.u<page>` for its rows' links to
  resolve against. Focus and scroll stay where they are; the bar's network
  sign shows while it is fetched. A failure leaves the list as it was and
  says why on the line under the content; the row comes into sight again
  as the reader comes back near the end, and that tries again. There is no
  Previous or Next: Back leaves the feed.
- **Covered list (`feed/kept.rs`).** When a feed's screen is covered (a row
  opened), its header (title, flags, count, page count, groups, the next
  link, the parts) is written beside its rows as `<feed>.h00` and the list
  lets go of all its memory; uncovered, it is read back from there
  (`Feed::load`) without parsing anything, or, when that fails, its first
  page is indexed again, or, when a deeper page took its file, fetched
  again. Opening a row first lets go of the window (`Feed::release`), so a
  publication or the next feed is never read with a chunk in memory; the
  header is written in `on_cover`, after XPUI has seen where focus was, so
  Back returns to the row that was opened.
- **Fetch v2 seam.** `net::Fetched { file, requested, status, final_url,
  content_type }`: today `status`, `final_url` and `content_type` are `None`.
  `Fetched::base()` is the final URL when known, else the requested one;
  every relative link resolves against it, and the stack keeps it.
- **Errors.** `opds::Error`: `NotOpds`, `Malformed`, `NeedsSignIn`,
  `WrongSignIn`, `Refused`, `NotFound`, `Network`, `TooLarge`, `Storage`, `BadUrl`, `Unavailable`,
  `NotABook`, `BadAnswer` (metadata.dev answered with something that is not a
  JSON object). `Error::from_fetch` maps dessen's codes (`opds::code`, checked
  against `dessen::DSN_ERR_*` at compile time in `net.rs`). A card error
  partway through a file is `Storage`, not `Malformed`.
- **Acquisitions.** Up to 3 per publication, hrefs up to 512 bytes; when they
  are full, a download takes the place of the last link that is not one (in
  place: the order may change).
- **Downloads.** Open-access EPUB only: the firmware reads EPUB, TXT, MD and
  XTC, not PDF. A generic `acquisition` link to an EPUB counts as
  downloadable, as the firmware's own catalog treats it. Buy and borrow
  (and subscribe) are `Access::Buy` and `Access::Borrow`, acted on as a
  download is (Round 3, below); a free LCP license, another indirect
  acquisition and a PDF are "not available here" (`Access::NotHere`); a
  sample is not the book (`Access::None`), but an EPUB one is offered.
- **Download folder and names.** The SD root, named `Author - Title.epub`:
  what the firmware's OPDS catalog does by default (`OpdsBookBrowserActivity::
  downloadDestination`, `SETTINGS.opdsDownloadFolder` = ""). An app cannot read
  that setting, so a user who changed it gets the root. The name is cleaned as
  `StringUtils::sanitizeFilename` does (100 bytes, `/\:*?"<>|` to `_`,
  controls dropped, leading and trailing spaces and dots trimmed, `book` when
  empty). **A download never replaces a file** (`download::target`): when
  the name holds an EPUB it is that book, already downloaded (`net::
  Started::Already`, the UI offers to open it); when it holds anything
  else, `Name (2).epub` up to `Name (9).epub` is used. A download that does not
  start with `PK\x03\x04` is deleted: only a file the app has just created.
  It runs in the background (`dsn_download_start`, `net::start`): the app
  runs on, and the publication screen shows "Downloading <title>" (cut as
  `words::opening` cuts) with a bar, "Loading" alone while the server gave
  no size; `Screen::tick` reads `dsn_download_status` after each
  `DSN_EV_DOWNLOAD`. The popup has no Cancel; the screen stays as it was,
  but its buttons and subjects start nothing while it runs (`update`
  drops them): a tap elsewhere changes nothing. One Back, the key, the bar's arrow
  or the swipe, stops it and leaves the screen (`on_key(Back)` claims it
  while it runs); leaving any other way stops it too (`on_exit`, and dessen
  on exit). Stopped, no file is
  kept and the book is as it was, with nothing said. The board draws nothing
  for it. More Info lookups and feed pages still block, under the app's own
  short popup ("Looking Up", "Opening ..."): Back stops them as well.
- **Descriptions.** Kept as written up to 2,048 bytes; `description_cut` says
  when the cap cut it. `Publication::summary(max)` and `Book::summary(max)`
  give plain paragraphs; for a cut text, a tag or entity the cut broke off is
  left out and the summary ends with an ellipsis.
- **metadata.dev.** On demand only. `metadata::lookups` gives the order: by
  ISBN (`urn:isbn:` or `isbn:` identifiers, 10 or 13 characters) when there is
  one, then by title and author; `metadata::falls_back` says when to try the
  next (a network failure or "not found": the device reports an unknown
  ISBN's 404 like any failure). No key. A `Book`'s text fields share one
  string, allocated once (3 KB).
- **Catalogs.** Built in: the OPDS test catalog. Add Catalog takes what is
  typed, adds `https://` without a scheme, encodes spaces, refuses anything
  but http(s) and anything over 256 bytes; Remove by index. Up to 16 catalogs
  in `catalogs.json`, read with the same parser; a saved URL that is too long
  is refused, not cut. **A damaged `catalogs.json` is kept**: the app shows
  the built-in list, `List::damaged` is set, and `net::save_catalogs` refuses
  (`Malformed`) rather than write over the user's catalogs. A missing or empty
  file is not damaged. (A file the card cannot read looks missing: dessen
  gives the same error for both.)
- **Media types** are compared on their first 48 bytes, so a long OPDS 1 type
  (`application/atom+xml;profile=opds-catalog;kind=navigation`, 55 bytes) is
  `RowKind::Other`, not Navigation.
- **Scope.** Facets and OPDS authentication documents are read past
  tolerantly: a feed's facets are skipped; an authentication document is
  `Error::NeedsSignIn`. Signing in is HTTP Basic only (see "Signing in").

### Caps

| Cap | Value | Past it |
|---|---|---|
| Rows a list keeps (`feed::ROWS_MAX`) | 512, on the card (32 in memory until 2026-12-11) | rows left out, `Feed::more` set; no further page is read |
| Pages read onto a list (`feed::PAGES_MAX`) | 16 | no further page is read |
| Parts (runs of rows under one heading, `feed::PARTS_MAX`) | 24 | rows past it left out, as past the row cap |
| Row title / authors line | 120 / 64 bytes | cut at a character boundary |
| Feed hrefs (navigation, pages) | 512 bytes (1,024 until 2026-12-08); kept as where they are in the file, read when followed | link dropped |
| Publication title / author names / name count | 256 / 96 bytes / 6 | cut / dropped |
| Description (OPDS and metadata.dev) | 2,048 bytes | cut, `description_cut` set |
| Acquisitions per publication | 3, hrefs 512 bytes (kept as where they are in the file) | dropped (a download replaces another kind) |
| Navigation levels with files of their own | 8 (deeper ones share a pair) | Back fetches again |
| Download names tried | 9 | `Error::Storage` |
| Catalogs | 16; URL 256 bytes, title 64 | Add refuses; a longer saved URL is skipped |

### Toolchain and lints

- `rust-toolchain.toml` raised from 1.97.1 to 1.100.1, with the dessen-tooling
  template's `-C llvm-args=-inline-threshold=23` (smaller images); 20 since
  the move to rv32imc ("RV32IMC" at the end).
- Lints as dessen-tooling: clippy pedantic, `min_ident_chars` with no
  exceptions, `unsafe_code = "forbid"`, `unused_qualifications`. No `allow`
  anywhere in the code.
- Clippy, every line 0 errors and 0 warnings with `-D warnings`:
  - app root (device target): `cargo clippy --all-targets`, with `--release`,
    `--features inspect`, `--all-features --release`;
  - `cargo clippy --workspace` (device, both crates' libraries), also
    `--release --all-features`;
  - `crates/opds` (host): `cargo clippy --all-targets`, `--release`,
    `--all-features`; from the root `cargo clippy -p opds --all-targets
    --target aarch64-apple-darwin`.
- **The one exception: `--workspace --all-targets` on the device target.** It
  builds the data layer's tests for riscv32imc-unknown-none-elf, which has no
  `test` crate (and no `std`), so it cannot compile there, whatever the code.
  No clean fix exists on stable: a target cannot opt out of `--all-targets`
  for one triple, `[lib] test = false` would stop `cargo test` on the host,
  and `required-features` would fail again under `--all-features`. The tests
  run on the host; the library itself is linted for the device by
  `cargo clippy --workspace`.
- CI (`.github/workflows/test.yml`): the `test` job runs the screen tests
  (`dessen-test`); the `data` job runs `cargo test` and clippy in
  `crates/opds`, clippy for the device from the root, and `cargo fmt --check`.

## Measurements

### Image

Bytes of the flat binary (`llvm-objcopy -O binary`), release. "Data layer" is
a scratch copy of the app whose button calls every `net` function (open a
catalog, the next page, Back, a publication's summary, year and thumbnail, a
download, a metadata.dev lookup, load, add, remove and save catalogs),
minus the app as it is (24,460 B). **That probe links with
`APP_MEM=131072` (128 KB)** so it links at all; it is not a build that fits.
About 1.3 KB of each probe figure is the probe's own calling code
(estimate).

| Step | Data layer | Change |
|---|---|---|
| First report (the review's harness) | 33,280 B | |
| The review's measured cuts (`cuts.diff`) | 31,676 B | −1,604 |
| Items 2 to 10 (bounds, stack, downloads, rules moved into `opds`, errors, catalogs; the probe also calls more) | 35,664 B | +3,988 |
| One key table per walker (estimated cut 1) | 35,416 B | −248, kept |
| `Book` text in one string with spans (estimated cut 2) | 35,192 B | −224, kept |
| `Publication` text in one string with spans (estimated cut 2) | 35,316 B | +124, **not kept** |
| Heap work (one `Link` per list, 512-byte hrefs), series position cleared, `Book` allocated once | **35,192 B** | final |

The app as it is: 24,460 B, asks 30,640 B; `dsn check` 0 problems,
`dsn test` 15 walks pass. Its `dessen::heap!(2048)` is the template's: the
data layer needs far more (below), so the heap must grow when the screens
come.

### Budget

What each part of the data layer costs, measured on the final build by
leaving it out of the probe (Cargo features of the scratch probe), against
35,192 B with everything:

| Left out | Data layer | Saves |
|---|---|---|
| nothing | 35,192 B | |
| Catalog list: load, Add, Remove, save, built-in list | 32,160 B | 3,032 |
| metadata.dev ("More Info") | 31,860 B | 3,332 |
| Download | 33,800 B | 1,392 |
| Search and the next/previous page | 34,112 B | 1,080 |
| Description text (summary, year) | 34,880 B | 312 |
| Row text accessors | 35,000 B | 192 |
| Cover choice (thumbnail) | 35,036 B | 156 |
| Catalogs and metadata.dev | 28,820 B | 6,372 |
| Catalogs, metadata.dev, download, search | **26,004 B** | 9,188 |
| Publication details altogether | 22,288 B | 12,904 |

The floor for browsing a catalog and seeing a publication (no Add Catalog,
no search, no download, no metadata.dev) is about 26 KB. With a 38 to 44 KB
UI (estimate), the image alone is 64 to 79 KB before heap and stack, so the
64 KB a dessen app gets does not hold any scope; see open question 1.

### Heap, stack and VM instructions

Plain dessen probes (the data layer alone) on the runtime in `dsn`,
`DESSEN_PAINT`, a 1 KB window on the stack; these link with a 64 KB heap so
nothing stops them. Heap peaks include the device heap's holes and block
headers; the host test `limits::a_publication_has_a_bounded_heap` counts what
is live.

| Run | Heap peak | Stack peak | Instructions |
|---|---|---|---|
| Baseline (read the file, nothing parsed) | | | 951 |
| Index publications.json (14 rows, 18 KB) | 6,672 B | 2,240 B | 1,218,480 |
| Index home.json (23 rows) | 6,696 B | 2,264 B | 908,701 |
| Index a 480 KB feed (1,000 publications; 30 kept) | 6,608 B | 2,240 B | 28,018,949 |
| Index publications.json + one publication's details | 8,448 B | 2,544 B | 1,498,073 |
| A publication with every field past its cap, alone | 12,200 B (7,584 B live on the host) | 2,292 B | 3,105,477 |
| Its feed + that publication | **18,752 B** (worst case) | 2,544 B | 4,326,354 |
| metadata.dev's answer for Dune, as a `Book` | 3,424 B | 1,688 B | 75,425 |
| Catalog list at its caps | about 5.5 KB (estimate: 16 × (256 + 64) + the list) | | |

About 67 instructions per byte of feed read.

### Squeeze, app side (2026-12-09)

Against frozen XPUI trees, every step measured with `dsn report
--against` and kept only if it saved:

| Step | Image | Heap peak |
|---|---|---|
| Before | 106,107 (100,044 + 6,063) | 16,632 (`caps`, its book) |
| A feed lets go of its index (`cover`) while a book it opened is read | +192 | 12,920 |
| A book's description dropped once it is cut into pieces | +8 | 11,960 |
| `get`/`split_at_checked` for slicing, `utf8::split` for `str::split` (no `slice_error_fail`, `CharIndices`, `char` searcher) | −1,128 | |
| The session leaked once (`&'static`) instead of an `Rc` | −368 | |
| `utf8::push` and `Reader::raw_text` for `from_utf8` (typed text, a kept index's text) | −412 | |
| `words::number` by recursion | −96 | |
| A navigation link and a search do not `cover` (the deep walk's heap grew at its later steps) | −96 | 11,952 |
| **After** | **104,207** (98,400 + 5,807) | **11,952** |

`heap!(15008)` and `stack!(4320)`: the test build's peaks (13,632 B,
3,924 B) plus `dsn check`'s 10 %; asks 123,840 B (−5,312). No step of the
old walks uses more heap or stack than before. Tried and not kept: a
leaner `Publication` for the book (+740 B for −960 B of heap); Catalogs
letting go of its list before a catalog is read (+252 B, heap 12,368);
`Vec::with_capacity` loops for `collect` (+0 to +28 B).

The walks "by keys alone" in the scenarios (21 since search was cut) go
through every screen and action with the keys only (X3/X4).

## Tests

`cd crates/opds && cargo test`: 101 tests, all pass (48 unit tests in the
modules, 53 in `tests/data/`, one binary: feeds 15, publications 9, kept 9,
limits 9, metadata 7, windows 4; counted 2026-12-09). They cover every edge case of the test catalog
(absolute, relative and 404 hrefs, groups with and without "see all",
language maps and the locale, authors as strings, objects and arrays,
contributors, buy, sample, subscribe, borrow), the 404 page, every window size
from 1 to 64 bytes over six feeds (index and every publication's details), a
feed over 200 KB, the caps, the worst-case publication heap, a card error
partway through a file, every cut of a document, 1,500 random damages,
malformed JSON, an Atom document, an error document, a sign-in document,
metadata.dev answers and the lookup order, the navigation stack's files,
downloads that never overwrite, a damaged catalogs file.

Mutants checked by hand (each applied, the tests run, the file restored), all
killed: the indirect-acquisition rule dropped, its object form ignored, any
value taken as indirect; the locale prefix boundary ("en" matching "eng");
a lone low surrogate decoded; a lone high surrogate
and one at a string's end dropped; a long media type classified as
Navigation; a cut tag kept in a summary; a download over an existing book; a
damaged catalogs file saved over; the stack not taking a file from the page
below.

### Fixtures

- `test.opds.io/2.0/{home,navigation,publications,404}.json`: fetched once
  from the OPDS test catalog; `404.json.status` says 404.
- `api.metadata.dev/books/9780441013593` and
  `api.metadata.dev/books%3Ftitle=The%20Hobbit&author=Tolkien`: fetched once.
- `api.metadata.dev/books/9780000000002` (+ `.status` 404): made by hand,
  the documented error answer.
- `opds.example/`: made by hand for what the test catalog lacks: pages
  (`paged/1.json`, `paged/2.json`, next after the publications, facets, a
  PDF, a loan; their first, last and search links are read past), a
  publication document (`dune.json`: language-map title, ISBN, LCP,
  open-access PDF, preview; its price and images are read past), a sign-in
  document, a cut download, a 500 error, Atom; and two books of their own
  (`nautilus.json`, `robur.json`, from `storage/coming`): Nautilus's cover
  is there, Robur's is not.

## Open questions

1. **Size (for the user).** The data layer costs 26 to 35 KB of image
   depending on scope (Budget above), and its heap needs 8.5 KB for a feed and
   a publication, 19 KB at worst. With a 38 to 44 KB UI (estimate) the app
   does not fit in 64 KB at any scope. CrossPoint lets an app ask for up to
   128 KB on boards without PSRAM (`dsn report`), but `dsn check` warns above
   64 KB. Choose: allow this app more memory (or require PSRAM, as covers
   already want), or cut scope and caps further.
2. **Covers**: the Book screen fetches the one cover image
   `publication.cover` names (`COVER_HEIGHT`) to the card, and the board
   draws it from there into the cover's box (`dsn_image_draw`, through
   `xpui_dessen::library::draw_image`): its pixels stay in the board's
   memory, and the app's heap holds only the file's path. The board keeps one
   picture, so a screen shows one cover. Anything that cannot be had or read
   keeps the drawn placeholder; the cover reports "Cover picture" once a
   file is fetched, read or not. The screen shows at once, the placeholder
   under XPUI's ring; the next frame fetches the cover (`dsn_fetch_to_sd`,
   from `tick`), the bar's network sign up while it blocks, then draws it.
   The fetch cannot be stopped while it runs, which the user accepted. A
   cover is asked for once: one that fails leaves the closed book.
3. **Download folder.** The firmware's setting is not readable by an app; a
   `dsn` call to read it, or always the root?
4. **metadata.dev 404.** `fetch_to_sd` reports it as a failure like any other,
   so "unknown ISBN" and "no network" both fall back to the title search.
   Fetch v2's status fixes this.
5. **Fetch v2.** Want `Accept: application/opds+json` and the content type
   (to tell an OPDS 1 Atom feed from a broken one), and the final URL.
6. **TLS** is not verified by the firmware today.
7. **Generic `acquisition`** links count as downloadable when they point at
   an EPUB, like the firmware. Some catalogs use it for paid books.
8. **An unreadable `catalogs.json`** looks missing (dessen gives one error
   for both) and would be saved over; a parse failure is kept.

## What the UI will need from XPUI

- A list with section headings (groups), rows with a title, a detail line
  and a state mark (download, not available here), and a "more" row.
- A detail screen: title, authors, a cover placeholder, a long
  description in paragraphs, facts (series, publisher, year, pages), one
  primary action (Download, or Open when already downloaded) and outlined
  secondary ones (More Info).
- Text input, for Add Catalog's URL; a way to remove a
  catalog.
- Status states: Connecting, Loading, Could Not Load, Not an OPDS Catalog,
  Needs Sign-In, Empty, Downloaded (and open it), Catalogs File Damaged.
- Long lists: lazy stacks, and `on_appear` to read the next page as the end comes into sight.
- Label truncation (`text_layout::cut`): the data layer does not cut labels.

# The screens

On the new XPUI API (`View` bodies, `Screen::body`), composed only: no
measuring, no coordinates, no `Renderer`, no `engine` feature. The cover is
`Canvas` art, the one place with `Rect::new`: the picture once it is
fetched, drawn by the board centred in the box, else a drawn book.

## Layout

| | |
|---|---|
| `src/screens/mod.rs` | `Msg`, the one message type of every screen (the runtime is built once per message type), and the swipe that turns a page. |
| `src/screens/catalogs.rs` | Catalogs, the root: the saved list, Add Catalog (a `+` in the bar; dessen's text input), Remove (an outlined button under the list: picker, then the host's confirmation dialog, Keep selected), the empty state. |
| `src/screens/feed.rs` | Feed: a catalog page. The list's own rows, then each group under its heading with See All, built only while in sight (book rows in a lazy stack, or links in one list that makes only the rows in sight); the next page read onto the end as it nears; Nothing Here; a problem with Retry. |
| `src/screens/publication.rs` | Book: cover, authors, the copy's state (badge: Downloaded solid, Not Here or the failure grey), facts, the description in pages; Download (primary) or Read once on the card, More Info outlined. |
| `src/screens/more_info.rs` | More Info, pushed: metadata.dev's facts and description, or why not, with Retry. |
| `src/components/` | `BookRow`, `FeedPart`, `Cover`, `Facts`, `Problem`: each a struct with a `body`. |
| `src/session.rs` | `Session` (the navigation stack, shared) and `Page` (a page a screen holds). |
| `crates/opds/src/words.rs` | What the screens say: an error's title, reason and whether Retry helps; a row's mark; facts as label and value; language names. Host-tested. |

New data-layer surface, each with host tests: `words`, `Feed::parts` (the
page's rows grouped as shown), `Feed::links_to`, `has_next`, `has_previous`,
`Feed::compact`, `Pages::top_has_file`, `text::pieces` (a description cut into
paragraphs that fit a page). In `src/net.rs`: `lookups`/`lookup`,
`downloaded`, `open_book`, `ask` (text input); `open`, `lookup` and
`download` join Wi-Fi first.

## Decisions

- **I/O happens in `update`, and blocks.** dessen has no timer: xpui-dessen's
  loop waits in `dsn_wait_event` and runs `tick` only on a frame that carries
  an event, so a screen cannot paint "Loading" and then start the request
  from a tick. A fetch, a download and a lookup run inside `update` (the VM
  parks on the network call), and the screen paints the result. The
  Connecting, Loading and Downloading states are therefore not drawn; the
  panel keeps the previous screen until the answer is in. Two things are drawn
  before a call blocks: "Connecting to Wi-Fi", a popup, the first time a run
  joins (`net::connect`), and XPUI's network sign in the bar, which
  xpui-dessen puts up round every network call. `net::connected` joins
  Wi-Fi before the screen's own popup ("Opening <title>", "Loading", ...)
  shows, so the two are never up at once; a title in "Opening" is cut to
  about 36 characters (`words::opening`).
- **Only the page on screen holds its index.** A feed screen keeps its
  `Page` (the fetched file and its index); when another screen covers it
  (XPUI's `on_cover`) it lets go of the index (`Session::cover`), and when it
  shows again (`on_uncover`) reads it again from its file, or fetches the page
  again when a deeper page took the file (`Session::uncover`). If that fails
  the page leaves the stack and the screen shows the problem with Retry.
  Leaving a screen (`on_exit`) steps the navigation stack back. Catalogs lets
  go of the saved list the same way (unless a change could not be saved), and
  Book lets go of its publication when it is left, before the page below is
  read again (XPUI drops a popped screen only after uncovering the one below).
  What a level still costs is the screen itself, about 256 B.
- **The description is paged** (`PagedView`, the bar shows 1/2), not
  scrolled: a `ScrollView` without focus stops does not scroll by swipe, and
  the footer's buttons take the keys. A swipe left or right turns the page;
  Confirm on the arrow does too.
- **Remove asks twice**: which catalog (picker), then the host's dialog
  ("Remove Paged Catalog?", Remove / Keep, Keep selected). Remove is a text
  action, so it is in the body, not the bar (decision-23): an outlined
  button centred under the list, which scrolls above it, so it stays in one
  place whatever the list holds (phase B).
- **Errors are words from `opds::words`**: Could Not Load (Retry), Could Not
  Read (Retry), Not an OPDS Catalog, Needs Sign-In, No Wi-Fi (Retry), Card
  Error (Retry), Not a Web Address. On a feed it is the page; on Book a
  failed download is the badge and the sentence under it.

## Memory: toward 62 KiB (phase A, 2026-12-08)

The app must run as one app on boards without PSRAM, asking for at most
**63,488 B** (62 KiB) in all. It asked 166,848 B on the base12 XPUI
snapshot before phase A (data layer, libraries, heap and stack); phase B
moves the screens onto the next XPUI.

Measured with dessen-tooling's `dsn` (working tree, Dec 8): `dsn report
--by crate,file,type` and `--against` for code, `dsn test --peaks` for every
heap and stack figure, `dsn check --budget`. Built against the frozen base12
XPUI snapshot (a copy, through `.cargo/local.toml`), Rust 1.100.1. **The
committed `.cargo/config.toml` still says `APP_MEM=65536`**: these builds
link at 192 KB through `.cargo/local.toml` (a later `--defsym`, git-ignored),
or they would not link at all.

### Where it stands

| | Before phase A | After phase A |
|---|---|---|
| Image (code + constants) | 109,131 (102,360 + 6,771) | **107,803** (101,272 + 6,531) |
| Heap (`dessen::heap!`) | 49,152 | **21,248** |
| Stack (`dessen::stack!`) | 8,192 | **5,056** |
| Other `.bss` | 348 | 360 |
| **Asks** (`dsn report`) | **166,848** | **134,480**, 70,992 over 63,488 |
| Heap / stack peak, worst walk (release) | 15,880 / 5,524 (heap grew 256 B to 1.5 KB a level) | 16,992 / 4,036 (`caps`: every cap at once; flat with depth) |

The image by crate after phase A (`.text`, each instruction charged to the
innermost frame outside core and alloc): xpui 43,148, opds 29,424, the app
11,376 (of it `net.rs` 3,288 and `session.rs` 984), core 7,464, alloc
2,976, xpui-dessen 2,528, xpui-chrome 2,116, dessen 1,692, memcpy/memset and
builtins 488; constants 6,531 (vtables 1,840, strings 2,515, jump tables
336, the rest 1,840). The data layer by file: feed 4,504, json 4,032, url
3,736, text 3,556, publication 3,312, net 3,288, vocabulary 2,384, catalogs
2,208, words 2,136, metadata 1,992, session 984, download 936, pages 536.

The inline-threshold figure below assumes `-inline-threshold=10`, measured
through `.cargo/local.toml`; **`.cargo/config.toml` still says 23** (asks
1,692 B more until it changes; open question 15).

### Phase A cuts, each measured

`dsn report --against` the build before it (image = code + constants; asks
also move with heap and stack). Heap figures are the `caps` walk's peak
step, from `dsn test --peaks`.

| Cut | Image | Asks | Heap, worst step |
|---|---|---|---|
| A covered feed screen lets go of its index and reads it again when uncovered (`Session::cover`/`uncover`, `Feed` screen hooks) | +948 | +944 | flat with depth: 12 levels 20,744 → 17,096, 24 levels about 21 KB → about 17 KB |
| `str::trim` → `trim_ascii` (language codes): no Unicode white-space table | −740 | −736 | |
| `-inline-threshold` 23 → 10 (swept 0 to 30: 7 to 10 are smallest, 107,647 B; 23 109,339; 26 to 30 109,979) | −1,692 | −1,696 | |
| Caps: rows 64 → 32, row text 4 KB → 2 KB (`feed::ROWS_MAX`, `TEXT_MAX`) | +4 | +16 | index 6.5 KB → 3.3 KB: opening the caps page 25,728 → 20,288 |
| Hrefs 1,024 → 512 (`vocabulary::HREF_MAX`) | 0 | 0 | 20,288 → 18,752; back to the page 26,744 → 24,440 |
| Catalogs lets go of the saved list while covered | +308 | +304 | 24,440 → 19,672 |
| Book lets go of its publication when left | +248 | +240 | 19,672 → 16,992 |
| `dessen::heap!` 49,152 → 21,248 and `stack!` 8,192 → 5,696, from the walks' peaks with `dsn check`'s margin | +28 | −30,368 | |
| Parse window 1,024 → 512 (`net::WINDOW`); stack 5,696 → 5,056 | 0 | −640 | stack peak 4,548 → 4,036 |
| `char` patterns in `split` → predicates (`text::pieces`, `words`) | −432 | −432 | |
| **Phase A** | **−1,328** | **−32,368** | **16,992** |

Not cut, with why:

- **Rows as spans into the cached file, streaming rows.** The row text
  (2 KB) would go, but every paint would read each visible row's title from
  the card (xpui rebuilds bodies on every event), and the screens' API
  changes (`&str` borrowed from the index): phase B, with XPUI's lazy list.
- **One table-driven member walker** for the four walkers (feed,
  publication, metadata.dev, catalogs): estimated −1 to −2 KB, a rewrite of
  every walker and its tests; next in line.
- **Publication text in one string with spans**: measured +124 B on
  2026-12-08 (above), not kept.
- **Drop glue and Vec element types**: core's `ptr` (drop glue) is 3,664 B,
  raw_vec 1,800 B; the types with strings (`Publication`, `Feed`, `Book`,
  `Fetched`) are where it comes from. Goes with spans, above.

### Heap and stack

(Phase A; phase B sets `heap!(18352)` and `stack!(4384)`: see "Phase B".)
`dessen::heap!(21248)` and `dessen::stack!(5056)` were the **test build's**
peaks plus 10 %: the screen tests run the `inspect` build in the same heap
and stack, and it needs about 2.3 KB more heap and 0.9 KB more stack than
the release build (whose peaks are 16,992 and 4,036). `dsn check`: 25 %
over each peak.

The `caps` walk is what the heap rests on: 16 saved catalogs at the URL
(256) and title (64) caps (`fixtures/storage/caps`), a page of 40 books
past the row and text caps with next and previous links of 506 to 500
bytes, and its first book past every cap (title and description 5,000
characters, 9 authors and languages of 200, the short fields 300, 8
acquisitions with 500-byte hrefs: the shape of
`limits::a_publication_has_a_bounded_heap`; its search link, subtitle,
subjects, prices and 8 covers are read past;
`fixtures/net/opds.example/caps.json`, written by a script). The walk opens
the page, the book, its More Info, and comes back. The first-fit heap's
peak moves with the shapes: the same caps with 2,100-character strings
peaked at 16,736 B instead.

Per step: Catalogs at its caps 9,216; the caps page 13,472; its book 16,992;
back to the page (re-indexed while the popped Book is still alive) 16,992.
The `deep` walk goes ten levels down (past the eight levels with files of
their own, so coming back to level 8 fetches its page again) and back, and
ends on the same screen as `catalog`.

### The budget for 63,488 B

Bytes. "Today" is after phase A on base12 (constants split by estimate:
vtables to XPUI, strings to the data layer and the app). Every part has to
shrink; with every feature kept, the data layer cannot reach its share by
code cuts alone (below).

| Part | Today | Target | What has to happen |
|---|---|---|---|
| XPUI: xpui, xpui-chrome, xpui-dessen, and their vtables | 49,632 | **18,432** | Per component, next table. Includes the screens' composition (`Page::walk`, `View::body`), which LTO charges to XPUI's files. |
| Data layer: `crates/opds`, `net.rs`, `session.rs` (code and strings, estimate) | 34,700 | 18,432 | Code cuts (walker, spans, drop glue, url and text slimmed): about −6 to −8 KB (estimate). The rest only by scope, the user's call: metadata.dev 3,332, catalog editing 3,032, download 1,392, search 1,080 (Budget table above, measured before the screens). |
| The app's own code: screens, components (code and strings, estimate) | 8,600 | 4,096 | Phase B on the new XPUI; one message type, fewer `Either`s. |
| core and alloc (with memcpy, memset, builtins) | 10,928 | 6,144 | Less drop glue and `Vec` element types; no `str` patterns or Unicode tables. |
| dessen SDK | 1,692 | 1,536 | |
| Other constants and unattributed code (jump tables, the rest) | 2,251 | 1,024 | |
| Other `.bss` | 360 | 360 | |
| Heap | 21,248 | 8,192 | XPUI: a list builds only the rows it shows (the caps page builds all 32), a popped screen is dropped before the one below is uncovered, and the `inspect` build needs no more heap than the release one (else `dsn check` asks for the test build's peak). Data: rows as spans into the file; a publication's long fields read from the file per page. |
| Stack | 5,064 | 3,072 | XPUI layout depth (the deepest step is a feed's layout, 4,036 B with a 512-byte window); the same parity for `inspect` (0.9 KB). |
| **Sum** | **134,475** | **61,288** | |
| Buffer | | **2,200** | at least 2,048 |
| **Asks** | **134,480** | **63,488** | |

XPUI's 18,432 B, per component the app uses (today = code charged to each
file group, base12):

| XPUI component | Today | Target |
|---|---|---|
| Screen stack and runtime (`App`, `Runtime`, routing, driver, navigator, input, touch, scroll, edit, cover) | 7,144 | 3,072 |
| `NavigationScreen` (bar, back arrow, hint, toolbar) | 4,592 | 1,792 |
| Stacks, `Either`, modifiers (frame, padding, overlay, focus ring, tappable, flexible) | 11,968 | 2,560 |
| View machinery (`View`/`Element`, mapped, trigger, interaction) | 2,892 | 1,024 |
| Text (`Text`, lines, join, text layout) | 3,872 | 1,792 |
| `List`, `ListRow`, `Section` | 1,452 | 1,024 |
| `PagedView`, `ContentUnavailable` | 2,960 | 1,280 |
| `Modal` (picker, confirm) | 764 | 512 |
| `PushButton`, `Badge`, `LabeledContent` | 812 | 512 |
| `Canvas` | 452 | 256 |
| Geometry (clamping, inlined) | 1,992 | 768 |
| Host glue (linked, shapes, clip, metrics) | 4,248 | 1,280 |
| xpui-chrome (painting) | 2,116 | 768 |
| xpui-dessen (backend) | 2,528 | 1,280 |
| `Node` vtables (constants) | 1,840 | 512 |
| **XPUI** | **49,632** | **18,432** |

And from XPUI for the heap and stack targets: a lazy list (rows built only
when shown), the popped screen dropped before `on_uncover` of the one below,
and an `inspect` build with the release build's heap and stack.

**The honest floor.** With every feature, the parts other than XPUI come to
about 50 KB at best (the data layer about 26 KB after code cuts, the rest at
target), which leaves XPUI about 11 KB with the buffer: under its 12 KB
floor in `hello`. 62 KiB as one app needs XPUI at its target **and** a
data layer at 18 KB, which needs scope decisions (open question 16).

### Libraries considered (measured)

Probes on riscv32im, opt-level z, the app's rustflags, mapping the same
OPDS fields from `publications.json` (26 KB) into the same model; every
variant that ran gave the same output. Image is the probe's flat binary
over a 4,893 B harness; heap and stack from `dsn test --peaks` (each probe
wrapped in a project of its own). Scripts and logs: the scratch
`research/` folder of this work (not kept in the repository).

**JSON crates**

| Crate | no_std | Image over the harness | Heap | Reads the card in windows | OPDS shapes |
|---|---|---|---|---|---|
| **`json.rs` (ours), 1 KB window** | yes | **+6,255** | 11,968 | **yes, any size**, with byte offsets | yes |
| picojson 0.3 StreamParser | yes | +15,058 | 9,584 | yes, but its buffer must hold the longest string (a 6,000-character description) | yes; 2.9x the instructions (5.5x on a 506 KB feed) |
| core-json 0.4 | yes | +29,067 | 11,968 | yes, no offsets | yes |
| microjson 0.1.6 | yes, **GPL-3.0-only** | +8,152 | 42,688 | no | yes |
| serde-json-core 0.7 + derive | yes | +11,436 (derive +11.1 KB over the parser alone) | | no | **no**: no untagged enums, fails on language-map titles |
| miniserde 0.1.46 | alloc | +23,242 | 124,232 | no | yes |
| lite-json 0.2 | alloc | +24,142 | over a 128 KB heap | no | |
| nanoserde 0.2.1 (tokenizer) | alloc | +34,317 | 40,776 | no | yes; its derive takes one shape per field |
| serde_json + derive | alloc | +71,979 | 47,128 | no | yes |
| tinyjson 2.5, json-event-parser 0.3 | **no** (std only) | | | | |

Every whole-document crate needs the feed in RAM: 30 KB of heap for a
26 KB page, impossible for a 480 KB one. **Kept: `json.rs`**, the smallest
that streams from the card, bounded, with the offsets a publication is read
again from. (It runs 28 % more instructions than the first bench parser,
likely its `dyn` sink; not measured.)

**reqwless 0.14** (no_std HTTP client; probe with a fake socket over dessen
calls and a no-op `block_on`)

| Probe | Image | RAM |
|---|---|---|
| Harness | 1,561 | |
| reqwless, plain HTTP | +27,599 | 2 KB header buffer + 1 KB body window; stack 5,024 at least |
| embedded-tls 0.19 alone, no certificate check, AES-128-GCM | +90,615 | 16,640 B read record + about 4 KB write; stack 31 KB at the handshake; 12.5 M instructions for the ClientHello |
| reqwless with its `embedded-tls` feature | 324,142 in all | |

It would replace nothing of ours: HTTP, TLS and redirects are in the
firmware, and the app's side is one `dsn_fetch_to_sd` call. It would need a
socket ABI in dessen (resolve, connect, read, write, close), a "call in
progress / resume" state that does not exist, a network permission model,
and TLS in the firmware all the same (it does not fit in an app). A socket
ABI would serve non-HTTP apps (MQTT, IMAP) once TLS is in the firmware, which
by then has HTTP. **Not adopted**: fetch v2 (status, final URL, content
type, `Accept`) gives what is missing at no cost to the app.

## Phase B: the screens on XPUI 0.2 (2026-12-08)

Built against a frozen snapshot of XPUI 0.2.0 (xpui, xpui-chrome,
xpui-backends: base16, a copy, through `.cargo/local.toml`), Rust 1.100.1,
dessen-tooling's `dsn` (working tree, Dec 8). Linked at 192 KB as in
phase A: the committed `APP_MEM=65536` does not link.

### What changed

- **XPUI 0.2's breaking changes**, applied as the XPUI work's patches, all
  four clean: `View<Msg>` with `fn body(self) -> impl View<Msg>` (no `type
  Message`, no `Element`); borrowed text (`Badge<'_>`, `List<'_, Msg>`,
  `Modal<'_, Msg>`); `BarButton` glyphs in the bar (Add Catalog `+`,
  Search, Previous `<`, Next `>`; `xpui-chrome` is now a dependency of its
  own, for `glyph`); the one `frame` (`NATURAL.width(..).height(..)` on
  the cover).
- **Remove left the bar** (a cross is not "Remove", and the bar holds
  icons only: decision-23). It is an outlined `PushButton` centred under
  the saved list, a control's spacing below it: the list scrolls above it,
  so Remove stays in one place, above the line under the content, at every
  size. It reaches a catalog as before: the picker, then the host's dialog
  with Keep selected. Shown while there are catalogs (the empty screen has
  Add Catalog only). Costs 340 B of image and 120 B at the heap peak.
- **Text built from state, in `body`**: the bar's "8 catalogs", the
  dialog's "Remove Paged Catalog?" and Book's sentence under the badge
  (`Book::said`, a `Cow`: borrowed words, or the path joined) are made
  where they are shown, from the screen's state, now that every widget
  takes owned or borrowed words. Three `String` fields and the code that
  kept them in step went: −868 B.
- Tried and not kept: the feed's three contents as nested `Either`s instead
  of an `AnyView`: +432 B.
- **Inline threshold**: swept 0 to 40 on XPUI 0.2: 23 and 25 are smallest
  (image 106,907 B); 20 +92, 15 +304, 7 and 10 +408, 26 and 30 +640, 0
  +1,704. Phase A's −1,692 B for 10 does not hold any more: the committed
  `.cargo/config.toml` keeps 23.
- **Heap and stack** sized again from `dsn test --peaks`: the test build
  (`inspect`) now peaks at 16,680 B of heap, 48 B over the release build
  (phase A: about 2.3 KB over), and no deeper on the stack. `heap!(18352)`
  and `stack!(4384)` are the peaks plus `dsn check`'s 10 %.
- **The budget table** (`[package.metadata.dessen.budget]` in Cargo.toml),
  written by `dsn report --update-budget`: asks 129,968, code 100,528,
  heap peak 16,632, stack peak 3,972, slack 256. `dsn check --budget`
  holds each of them (ok) and fails one thing: the asks over the 61,440 B
  ceiling of every board.

### Where it stands

| | After phase A | After phase B |
|---|---|---|
| Image (code + constants) | 107,803 (101,272 + 6,531) | **106,907** (100,528 + 6,379) |
| Heap (`dessen::heap!`) | 21,248 | **18,352** |
| Stack (`dessen::stack!`, in the image) | 5,056 (5,068) | **4,384** (4,396) |
| Other `.bss` | 360 | 292 |
| **Asks** (`dsn report`) | **134,480** | **129,968**, 66,480 over 63,488 |
| Heap / stack peak, worst walk (release) | 16,992 / 4,036 | 16,632 (`caps`) / 3,972 (`navigation`) |
| Heap peak, test build | about 19,300 | 16,680 |

(Phase A's 134,480 was measured with `-inline-threshold=10` through
`.cargo/local.toml`; phase B's figures are the committed 23.)

Code by crate (`dsn report --by crate`; LTO moves code between crates as
inlining changes, so read the totals first):

| Crate | Phase A | Phase B |
|---|---|---|
| xpui | 43,148 | 42,560 |
| opds | 29,424 | 30,292 |
| the app | 11,376 | 10,588 (screens 5,296, `net.rs` 3,432, `session.rs` 996, components 760) |
| core | 7,464 | 6,336 |
| alloc | 2,976 | 4,116 |
| xpui-dessen | 2,528 | 2,184 |
| xpui-chrome | 2,116 | 2,108 |
| dessen | 1,692 | 2,028 |
| memcpy, memset, builtins | 488 | 316 |

Constants 6,379: vtables 1,768 (`Node` 1,560), strings 2,508, jump tables
268, the rest 1,823. The largest functions are XPUI's runtime per screen
type: `page::lowered::<Feed>` 4,832, `<Book>` 2,508, `<Catalogs>` 2,380,
`Runtime::loop_` 1,952.

Heap and stack, the most one step used per screen (release build, `dsn
test --peaks`):

| Screen | Heap | Stack |
|---|---|---|
| Catalogs | 9,248 | 2,040 |
| OPDS 2.0 Test Catalog | 10,272 | 3,284 |
| OPDS 2.0 Test Navigation | 11,544 | **3,972** |
| OPDS 2.0 Test Publications | 9,248 | 3,904 |
| Paged Catalog | 7,936 | 3,216 |
| Empty Shelf, Library Card, Old Catalog, Broken Page | 5,152 | 2,612 to 3,092 |
| Server Error | 2,472 | 2,100 |
| Moby-Dick (Book) | 9,248 | 2,644 |
| Dune (Book, not here) | 5,152 | 3,092 |
| More Info | **16,632** (after `caps`) | 1,928 |
| Big (`caps` page) | **16,632** | 3,216 |

The `caps` walk, step by step: Catalogs at its caps 7,776 (phase A 9,216);
the caps page 11,576 (13,472); its book 16,632 (16,992); More Info and back
16,632. `deep` still grows 256 B a level (a pushed screen), 6,296 to 10,264
over ten levels, and comes back to 9,776.

### What's left toward 63,488

66,480 B over. The budget for 63,488 B (phase A, above) stands; against it:

| Part | Target | Phase B | What has to happen |
|---|---|---|---|
| XPUI: xpui, xpui-chrome, xpui-dessen, `Node` vtables | 18,432 | 48,620 | Per component (phase A's table). The runtime per screen type (`page::lowered`, 9.7 KB for three screens) and stacks/modifiers (`layout/` 10,788) first. |
| Data layer: `crates/opds`, `net.rs`, `session.rs` (code; strings by estimate) | 18,432 | 34,720 + about 2,000 | Code cuts (walker, spans, drop glue) and the user's scope decisions (open question 16). |
| The app's screens and components | 4,096 | 6,056 + strings | |
| core, alloc and builtins | 6,144 | 10,768 | Less drop glue and `Vec` element types. |
| Heap | 8,192 | 18,352 | XPUI's lazy list; rows as spans; a publication read per page. |
| Stack | 3,072 | 4,396 | XPUI's layout depth (`navigation`, a long list, 3,972). |

The inspect build's heap parity is done (XPUI); every other part is where
phase A left it or a little under.

### The walks

After the patches 44 of 111 runs failed: 33 tapped `@Remove`, which had
left the bar, and 11 more (some failing before the patches, on goldens
drawn when the bar crowded out the detail). Each cause:

| Walk | Cause | Before → after | Result |
|---|---|---|---|
| root, saved, damaged, add, add-not-web (all sizes) | Remove gone from the bar (bb2); the golden's bar was crowded | "Add Catalog" and "Remove" capsules, no detail → `+` glyph, "1 catalog" in the bar, Remove under the list | Remove in the body; blessed after opening |
| remove-which, remove-sure, removed, kept (all sizes) | `@Remove` found nothing | same dialogs over the new bar and the Remove button | fixed (Remove in the body); remove-which, remove-sure, removed blessed; kept passes on `saved` |
| leave (480x800), catalog-back, book-back (all sizes) | end on root / saved; catalog-back and book-back also check Remove | as root and saved | pass on the new goldens |
| paged, paged-previous, paged-next, caps (480x800) | text capsules in the bar became glyphs (bb2); focused first row's ring now whole under the bar | "Paged Catal…" with Search and Next capsules → title whole, magnifier and `>`; "Big" back in the bar | XPUI change; blessed |
| publications, search (480x800) | a focused first row's ring is drawn whole under the bar, 2 px clear of the rule (XPUI 0.2) | ring's top edge cut by the rule → whole | XPUI change; blessed |
| catalog, catalog-by-keys, navigation-back, navigation-back-key (800x480) | in landscape the group is below the fold, and XPUI no longer reports what the scroll view's clip hides, so `group is shown` and `badge is shown` cannot hold there | | walk fixed: these run at 480x800 and 1448x1072; a new `catalog-landscape` (800x480) goes down to French Classics by keys and checks the group, its badge and the focus in it |
| broken (800x480; new after Remove) | with Remove under the list, Broken Page is below the fold in landscape; a tap on its clipped words lands outside the scroll view | | walk fixed: by keys (`n`×6 `c`), `skip=text` as `not-opds` |

All 108 runs pass; `--coverage` 193 of 193.

### Gaps found in XPUI (for the foundation; not worked around here)

- **A focused row's ring is cut at a scroll view's edge.** Focus scrolls
  the least that brings the control into view, not its ring (7 px reach):
  only the first and last rows get the reach. `catalog-landscape` at
  800x480: the ring round French Classics' first book runs to y=447 under
  a clip that ends at 441, so its bottom edge is not drawn.
- **A report's rect is not clipped.** A report wholly hidden by a clip is
  dropped, but one partly shown keeps its whole rect: a scrolled `List`
  reports rows below the fold, so `check button "Remove" below list` cannot
  hold at 800x480 (the list "ends" at 480, Remove is at 391).
- **The runtime per screen type is the biggest cost**:
  `page::lowered::<Feed>` 4,832 B, `<Book>` 2,508, `<Catalogs>` 2,380 (9.7 KB
  for three screens), monomorphized per screen.
- **No cheap choice between three views**: nested `Either`s cost 432 B more
  than one `AnyView` (Feed's content), so the boxed form stays.
- **A footer replaces the hint.** A screen with a text action and a line
  under the content (Catalogs: Remove and "Choose a catalog…") composes the
  action into its content (`VStack` + `ScrollView::flexible`, 340 B).
- **A pushed screen still costs 256 B of heap** a level (`deep`).
- **The deepest stack is a long list's layout** (3,972 B, `navigation`).

dsn, seen on the way: `dsn check` warns that walks run only at sizes without
goldens (`book-large`, `more-info-landscape`, `catalog-landscape`) "have no
golden yet"; its text rule and `@Label` taps do not see clips (hence
`skip=text` and walks by keys); `dsn test --standards` lists `[bar]` findings
on every walk (34 px tall, starts at y=16, no back arrow or rule on pushed
screens), which XPUI 0.2's bar does have: the bar detector does not read it.

## Tests

`tests/opds-browser.scenarios`: 44 walks (108 runs over the three sizes;
phase B), every screen and state with `check` lines, `coverage = full`,
standards `taps actions`; 27 goldens at 480x800, each looked at. Book's walks run at
480x800 and 800x480 (two or three pages, with arrows) and at 1448x1072 apart
(one page, no arrows), since a check must hold at every size it runs at.

What the desktop runner does differently, and how the walks live with it:

- `fetch_to_sd` on the desktop ignores a fixture's `.status`: the 404 page is
  written and read as a page, so it shows Not an OPDS Catalog there, not
  Could Not Load. No walk goes to it; Could Not Load is a request with no
  fixture (`opds.example/gone.json`).
- The desktop font has ASCII only: "Mystère" shows a box.
- `skip=text` on walks through a long feed: the scroll view clips the row
  its edge cuts, and dsn's text rule does not see clips.
- The installed `dsn` (Dec 7, 01:54) does not know `fs=`; the walks ran with
  dessen-tooling's `target/release/dsn` (Dec 7, 21:00).

## Open questions (the screens)

9. **Depth** (answered 2026-12-08): a covered screen lets go of its page
   and reads it again when uncovered; a level costs about 256 B (its
   screen), so 24 levels are about 6 KB.
10. **Memory.** 134,480 B asked after phase A, 129,968 B after phase B,
    against 63,488: see "Memory: toward 62 KiB" and "Phase B".
11. **Loading states.** Connecting, Loading and Downloading cannot be drawn
    until dessen has a way to run a step after painting (an idle or timer
    event), or xpui-dessen paints before a blocking call.
12. **A catalog added by address is named by its host** ("opds.example").
    Rename it to the feed's title when it first opens?
13. **Downloaded marks in lists.** Rows show Free or Not Here; whether a
    book is on the card is checked only on its own screen (a file check per
    row costs a card read each).
14. **Download folder**: the card's root, until the firmware's setting can
    be read (question 3).
15. **Inline threshold** (answered by measuring, phase B): on XPUI 0.2,
    23 is the smallest again (10 is 408 B bigger), so `.cargo/config.toml`
    keeps 23. Sweep it again when XPUI or the toolchain moves.
16. **Scope for 62 KiB.** With every feature, the data layer comes to about
    26 KB after code cuts (estimate) against an 18 KB share. Which go:
    metadata.dev (3,332 B), editing the catalog list (3,032 B), download
    (1,392 B)? (Measured before the screens; each also drops its screen
    code.) Search went on 2026-12-09 (below).
17. **The caps** were halved for the heap (rows 32, row text 2 KB, hrefs
    512 B): a page with more than 32 rows shows its first 32 and says so;
    a link longer than 512 bytes is dropped. Keep, or trade heap back?
18. **Remove under the list** (phase B): an outlined button centred under
    the saved list, then the picker and the host's dialog. Or a Remove per
    row (a long press, or an edit mode), which would drop the picker?
19. **Previous and Next** stay as glyphs in the bar (the XPUI
    patch's choice, within decision-23's three); decision-23's consequences
    said they would move to the body. Keep them in the bar?

# Cut on 2026-12-09 by the user

The user cut two features to shrink the app. Their code, tests, fixture,
walks and goldens went with them; the measurement tables above are kept as
they were measured.

- **Search in catalogs**: the bar's Search glyph, the search screen and its
  text entry (`Msg::Search`), the feed's templated `search` link
  (`Feed::can_search`, `Feed::search`, the link's `templated` member), RFC
  6570 expansion (`url::expand`), the `search` and `search-by-keys` walks,
  the `search` golden and the `search%3Fquery=verne` fixture. `net::ask`
  stays: Add Catalog types an address with it.
- **Data no screen showed**: a publication's subtitle, subjects, covers
  (`images`, `Image`, `thumbnail`) and prices, the media type each
  acquisition and cover kept as text, a feed's first and last links and
  `numberOfItems`; with them the link members `height`, `width` and
  `price`, `Reader::boolean` and `Short::to_ascii_string`.
- **Kept, because a screen uses it**: a link's media type as it is read
  (`Link::media_type`). It decides whether a navigation row is an OPDS 2
  feed (Not Here otherwise) and whether an acquisition is an EPUB, so
  Download, Free and Not Here. Also `Acquisition::indirect` (the same
  rule).
- **The kept index is format 2**: no item count and no first, last or
  search link (6 header words, 4 strings). A format-1 `.i` file fails the
  check, and its feed is indexed again.
- Fixtures that are a catalog's answer keep what catalogs send (search,
  first and last links, prices, images): the parser reads past them.

Against the frozen XPUI trees (`dsn report --against`, `dsn test --peaks`;
the test build measured as the release one with `inspect` on):

| | Before | After |
|---|---|---|
| Image (code + constants) | 104,327 (98,516 + 5,811) | **99,655** (94,264 + 5,391), −4,672 |
| Asks | 123,968 | **116,704**, −7,264 |
| Heap peak, release / test build (`caps`) | 11,952 / 13,632 | 11,888 / 11,488 |
| Stack peak (`navigation`) | 3,908 | 3,316 |
| `heap!` / `stack!` (larger peak + 10 %) | 15,008 / 4,320 | 13,088 / 3,648 |
| Worst-case publication, live on the host | 7,576 | 5,216 |
| Walks (runs) / goldens | 66 (170) / 35 | 64 (164) / 34 |

Estimated beforehand: −1,608 B for search and −940 B for the data. The
stack peak falls with the feed screen's `update`, which no longer holds
the typed text's 512-byte buffer (likely; not traced). Pictures: `paged`,
`paged-previous-by-keys` and `caps` lose the bar's magnifier, and nothing
else moved; `paged-previous-by-keys` takes one key fewer (the bar has one
stop fewer). Every step of every walk uses as much heap and stack as before
or less, but for three: `deep`'s Back to levels 4, 3 and 2 peaks at 4,120 B
(4,104, 3,848 and 3,848 before), while its worst step falls 640 B. The
feed screen is 44 bytes smaller, which moves where the first-fit heap puts
things; padding it back to its old size gives the old figures exactly.

# RV32IMC: compressed instructions (2026-12-09)

dessen's VM now decodes the compressed (C) instructions, and apps build for
`riscv32imc-unknown-none-elf` by default (rv32im stays supported). The app
moved: `.cargo/config.toml`'s target and its `[target.…]` table,
`rust-toolchain.toml`'s `targets`. The image header's `api_version` word
carries dessen's `DSN_IMAGE_RVC` bit (0x80000001): firmware whose VM predates
RV32C, or was built with `DVM_RVC=0`, refuses the image at load, so firmware
and app go together.

Measured with dsn built from dessen-tooling with the decoder (dessen's
working tree compiled in), against the local XPUI trees (`.cargo/local.toml`),
Rust 1.100.1; peaks from `dsn test --peaks` (release image), the test
build's below them (`dsn check --budget` names none):

| | rv32im | rv32imc, threshold 23 | rv32imc, threshold 20 (kept) |
|---|---|---|---|
| Image (code + constants) | 98,895 (93,452 + 5,443) | 72,407 (66,956 + 5,451) | **72,351** (66,904 + 5,447), −26,544 (−26.8 %) |
| Asks | 115,952 | 89,472 | **89,392**, −26,560 |
| Heap peak (`caps`) | 11,888 | 11,888 | 11,888 |
| Stack peak (`navigation`) | 3,316 | 3,300 | 3,300 |
| `heap!` / `stack!` (peak + 10 %) | 13,088 / 3,648 | | **13,088 / 3,632** |
| VM instructions, all 164 runs | 139,782,154 | 139,938,781 | 142,767,311 (+2.1 %) |
| Most in one step (`caps`, c) | 2,354,432 | 2,394,618 | 2,400,482 |

- Walks: 164 runs pass at the default tolerance and at `--tolerance 0`:
  compressed code draws the same pictures. No golden changed.
- The budget (`dsn report --update-budget`): asks 89,392, code 66,904,
  heap peak 11,888, stack peak 3,300. Still over the 61,440 B ceiling
  (`dsn check`: 1 problem, as before).
- `-inline-threshold`, swept 0 to 40 on rv32imc (image bytes): 0 74,375;
  5 72,963; 8 and 10 72,907; 12 and 15 72,523; **16 to 20 72,351** (one
  and the same); 21 to 25 72,407; 26 and 30 72,739; 40 73,919. 20 is kept:
  56 B smaller than 23, the same heap and stack, 2.1 % more instructions.
- Speed: rv32imc runs about as many instructions, but each costs more on
  the device: on the X3 firmware in eink-qemu a compressed instruction was
  measured 18 to 30 % slower (expanded before it runs); rv32im apps run
  about 1 % faster on the new VM.
- `dsn report --by crate` (rv32imc): xpui 27,060, opds 21,644, the app
  7,806, core 3,164, alloc 2,312, xpui-dessen 1,738, xpui-chrome 1,426,
  dessen 1,404, no debug info 326, compiler-builtins 32.
- Clippy, every set under "Toolchain and lints": 0 errors, 0 warnings;
  `cargo fmt --all --check` clean; `crates/opds` host tests pass (48 + 53).

# Squeeze toward 61,440, app side (2026-12-09, rv32imc)

Against frozen copies of the XPUI trees, each change measured with `dsn
report --against` and `dsn test --peaks` (release and test builds) and kept
only if the asks fell:

| Change | Code | Heap peak, release / test |
|---|---|---|
| Before | 66,904 + 5,447 | 11,888 / 11,488 (`caps`, c) |
| Catalogs keeps only the catalog it opens while it is covered (`keep_only`; the list is read again on Back); `feed::open` stays its tail call | +88 | 10,160 / 10,336 |
| A feed's links (navigation rows, "see all", next and previous) kept as where their href is in the file, read again when followed (`Feed::href_of`, `next`, `previous` take the file): a row is 16 bytes, the row text 2,232 B, the kept index format 3 | +22 | 10,664 / 11,296 (placement) |
| `text::plain` allocates its result once, at about its size | +124 | 10,160 / 10,232 |
| A publication's acquisitions kept as where their href is (`Acquisition::href`; `Session::link` reads it from the page on screen at download); `Publication::read` takes no base | −188 | 8,952 / 10,232 (`deep`) |
| **After** | **66,772 + 5,447** | **8,952 / 10,232** |

`heap!(11264)` and `stack!(3568)` (the test build's 10,232 B and 3,236 B
plus 10 %): asks 87,376 B (−2,016). `caps`' open book fell from 11,888 B to
8,616 B. Tried and not kept: `feed::open` taking owned strings, or the
catalog held across it (the stack grew 3,300 → 3,380 to 3,632: the
catalogs screen's 592-byte frame stayed under the page read); no
`shrink_to_fit` after `keep_only` (heap 11,752); the index's text and rows
grown on demand (the kept index's buffer landed above them: `caps` ran out
of heap); the book holding its page's file (+64 B of stack in
`feed::open`).

Steps that use more than before, none of them a peak: 16 B more stack in
the feed screen's frame (`lowered::<Feed>` 864 → 880 B, register
allocation), on 223 release steps (the `n` steps of the walks that
scroll a feed, Back); 12 B on 12 Server Error steps; heap placement:
`catalog-back`'s Back 2,616 → 3,424 B (6 steps: a 64-byte block placed
above the smaller index), and in the test build
`deep`'s Back steps 4,176 → up to 7,872 B and one of its opens +112 B.
A new walk, `saved-back`, opens the fifth saved catalog and goes Back:
the whole list, in its order (it ends on the `saved` golden).


# The user's features (2026-12-10)

The user approved four features on 2026-12-10, knowing their cost: titles
that say where you are, Add and Edit Server, a tab bar (Downloaded, Servers,
Settings) and a splash. Each was measured at one fixed path with the dsn
from dessen-tooling's working tree: `dsn report`, `dsn test --peaks` on
the release build, and on the test build (the release one with `inspect`
on).

## 1. Titles that say where you are

Opening Third Link, Fourth Link and the rest showed pushed screens that all
looked alike: each leads to the catalog's first page, and the bar showed
the feed's own title, the same on every page of it. The bar now shows what
was opened: the link's title, or the catalog's as it is saved (so "OPDS
Test Catalog", not the feed's "OPDS 2.0 Test Catalog"), and the feed's own
title only when what opened it has none. A turn of page keeps the title.
`feed::open` loses its `named` flag: every caller names what it opens (a
subject tag already did).

| | Before | After |
|---|---|---|
| Image | 74,275 | 74,243 (−32) |
| Asks | 87,952 | 87,920 (−32) |
| Heap peak, release / test build | 8,952 (`deep`) / 9,360 (`deep`) | 9,032 (`third-link`) / 9,360 (`deep`) |
| Stack peak, release / test build | 2,724 / 2,740 | 2,724 / 2,740 |

The release heap peak is the new walk `third-link` (the catalog's first
page opened again from itself, two copies of the page on the stack of
screens), not a step that grew. Walks `third-link` and `third-link-by-keys`
are new; the goldens with a feed's title in the bar changed to the opened
title (catalog, navigation, publications, caps), and nothing else in them
moved.

## 2. Add Catalog and Edit Catalog

Add Catalog (the bar's "+") pushes a screen of two fields, Title and
Address, each a row that asks for its text with the firmware's keyboard,
and Save (primary). Edit under the list asks which catalog, then pushes
Edit Catalog: the same fields filled in, Remove (outlined) and Save. Remove
asks first, with the host's dialog, as before. Nothing is saved until Save;
Back leaves the list as it was. An address used by another catalog
replaces it (`catalogs::put`), so no address is listed twice. Remove
moved from the Catalogs screen into Edit Catalog; Catalogs' body keeps one
outlined text action, Edit.

| | Before | After |
|---|---|---|
| Image | 74,243 | 76,739 (+2,496) |
| Asks | 87,920 | 90,416 (+2,496) |
| Heap peak, release / test build | 9,032 / 9,360 | 9,016 / 9,344 |
| Stack peak, release / test build | 2,724 / 2,740 | 2,724 / 2,740 |

`crates/opds/src/catalogs.rs` passed 400 lines: its tests moved to
`catalogs/tests.rs` (0 B). After Save or a removal, the list under the
focus has another length when Catalogs shows again, and XPUI keeps the
focus at its place in the order, not on its control: after a removal the
ring is on the bar's "+", after a save on Edit. Fix C (approved, not
merged) keeps the control instead; no walk checks where focus is then.

## 3. A tab bar: Downloaded, Servers, Settings

The root screen became three tabs in a tab bar at the foot of the screen,
with the app's own 24 px icons (`screens/tab_icons.rs`: drawing a host
icon links them all, 1.5 KB):

- **Downloaded**: the books this app downloaded, the latest first;
  choosing one opens it in the reader. dessen can list a folder, but books
  go to the card's root beside every other book, so the app keeps its own
  record, `downloads.tsv` in its folder (`opds::downloads`: a line a book,
  at most 16, read in at most 4 KB; a book no longer on the card is left
  out). With none, it says where books come from, with Browse Servers.
- **Servers**: the saved catalogs, as Catalogs was, renamed for the tab:
  Add Server in the bar, Edit under the list, Add and Edit Server pushed.
- **Settings**: Add Server, and the app's name, version and what it does.

The tab bar is the screen's footer, which takes the hint's place, so the
line under the content is composed into it (Home's `footer`). It is in the
focus order on every board: by keys, n goes from Edit on to the tabs.

| | Before | After |
|---|---|---|
| Image | 76,739 | 84,687 (+7,948) |
| Asks | 90,416 | 98,368 (+7,952) |
| Heap peak, release / test build | 9,016 / 9,344 | 9,032 / 9,240 |
| Stack peak, release / test build | 2,724 / 2,740 | 2,740 / 2,740 |

Stack: the root screen is kept by value in the app's first frame
(`__xpui_dessen_app`), so Home, 16 B larger than Catalogs (the tab and the
record), adds 16 B to almost every step (96 → 112 B in that frame). Holding
the tabs' lists in one enum keeps Home at Catalogs' size, but the root's
paint frame (`lowered::<Home>`) grew 832 → 960 B, worse; not kept. First
measured, the book's `update` frame grew 176 → 288 B: the record's
strings, inlined into `net::download`, widened it for every message, and
a tag's opening of its feed peaked at 2,804 B. `note_download` is out of
line (`#[inline(never)]`): the frame is 192 B and that step 2,708 B (2,676 B before the tabs).
`heap!(10320)` and `stack!(3024)` hold in both builds (2,740 B + 10 % =
3,014 B).

## 4. A splash

XPUI has one: `App::splash(view, build)` paints `view` on a clear panel,
and xpui-dessen's `run` refreshes it before calling `App::load`, which
builds the first screen and swaps it in. dessen and the firmware need
nothing new. The app shows its name (`LoadingView::new("OPDS Browser")`,
centred) while `Home` reads the saved servers from the card. One more
refresh at start, before Home's; Home is quick to make (one small file
read), so on a device the splash is seen for about one refresh. No walk
sees it: `dsn test` starts a walk after the first screen is built, and no
picture changed.

| | Before | After |
|---|---|---|
| Image | 84,687 | 85,307 (+620) |
| Asks | 98,368 | 99,072 (+704: code +620, `heap!` +96, `stack!` −16, alignment +4) |
| Heap peak, release / test build | 9,032 / 9,240 (`third-link`) | 9,400 / 9,464 (`deep`) |
| Stack peak, release / test build | 2,740 / 2,740 | 2,724 / 2,724 |

The stack falls 16 B on most steps: built by the splash, the root screen
is no longer kept by value in the app's first frame (section 3). The heap
rises in one step only: `deep`'s tenth page, 8,888 → 9,400 B (9,464 B in
the test build); every other step is the same or within 80 B. The
splash's first blocks (its view, the closure that builds Home) are freed
when Home is in, and the small holes they leave move where that page
lands. Made inside the splash's closure, the session changes nothing; in
a scratch copy of XPUI, building the screen after the splash is dropped
changes nothing either. `heap!(10416)` and `stack!(3008)` are the test
build's peaks plus 10 %. The budget table in Cargo.toml is written again
with `dsn report --update-budget`; `dsn check` fails only on the 61,440 B
ceiling.

# Servers first (2026-12-11)

The user's redesign: no tab bar. The app opens on the saved servers, and
gets simpler and smaller on the way to 64 KB.

- **Servers is the root** (`screens/home.rs`). With none saved, the empty
  state offers Add Server (primary) in the middle and the bar has no "+";
  with some, the bar's "+" (`xpui_chrome::glyph::add`) adds one. A row
  opens its catalog; at its trailing edge a pencil (an app-local glyph,
  `components/server_row.rs`) opens Edit Server. The picker "Edit which
  server?" and the Edit button under the list are gone. A row is composed
  (`ServerRow`: the words, tappable, with the selection fill, and the
  pencil, a `Canvas` with `on_tap` and a circular focus fill, reported as
  an icon button "Edit <name>" in the test build), in a `LazyVStack`, so
  the list holds the rows in sight, not all of them. Each row is two stops
  for the keys: the row, then its pencil. XPUI's `ListRow` has no trailing
  button; composing one needed no new public name.
- **Add and Edit Server autosave** (`screens/editor.rs`): Server Name,
  Server URL, Username and Password, each typed with the firmware's
  keyboard and saved as soon as it is typed; no Save. A new server is
  written once it has an address (Back before that saves nothing), and
  from then on changed in its place (`catalogs::put` now says where).
  Typing nothing empties a field, but the address. The password row shows
  `********` (ASCII: the desktop fonts draw no bullet), never its length.
  What cannot be saved (a full list, a damaged file, a bad address) is not
  kept, and the line under the fields says why. Edit Server ends in a
  Section, "Danger Zone", with Delete (outlined), which asks with the
  host's dialog (Delete / Keep, Keep selected).
- **The catalogs file** keeps `username` and `password_obf` beside `title`
  and `url`, written only when set, so two-member files load as before and a
  list without sign-ins is written as before. The password is obfuscated
  with the reader's key, not kept as typed (2026-12-12, below). At most
  `ACCOUNT_MAX` (64) bytes each; a longer one typed is refused with a
  sentence.
- **Removed, parked** in `xpui-dev/backlog/parked/opds-tabs/`: the
  Downloaded and Settings tabs (`components/shelf.rs`,
  `components/settings.rs`, `screens/tab_icons.rs`), the record of
  downloads (`opds::downloads`, `net::downloads`, `note_download`: only
  Downloaded read it), the `shelf` fixture, the old Home, editor and
  `Msg`, the scenario file as it was, and the goldens of the removed
  screens. Downloading a book is as before; it just writes no record.
- **Every network wait shows a popup and the bar's network sign** (the
  sign comes from xpui-dessen's wrappers of `dsn_fetch_to_sd` and
  `dsn_wifi_connect`). Already there: Connecting to Wi-Fi, Opening <title>,
  Loading (a turn of page, Retry), Downloading. Added: Loading Cover (the
  cover, with the placeholder's ring), Looking Up (More Info and its
  Retry), and Loading when Back must fetch a page again because a deeper
  page took its file (`Session::refetched`).
- **One place for requests**: `net::request` is the only caller of
  `dsn_fetch_to_sd` (feeds, covers, books, metadata.dev), for the sign-in
  header to come. The network path is otherwise unchanged.
- **Opening a catalog lets go of the whole list** (`Home::open`, out of
  line): its title and address are taken out, the list dropped, then the
  page read. `keep_only` (which kept one entry) is gone: with the larger
  `Catalog` it cost 8 B of heap on every later step; out of line, `open`
  keeps the stack where it was.

Measured with `dsn report` and `dsn test --peaks` (release build), against
the local XPUI trees:

| | Before | After |
|---|---|---|
| Image (code + constants) | 94,065 (86,902 + 7,163) | **89,593** (83,014 + 6,579), −4,472 |
| Asks | 108,016 | **103,552**, −4,464 |
| Heap peak (`deep`) | 9,216 | 9,208 |
| Stack peak (`navigation`) | 2,724 | 2,708 |
| Walks / runs | 123 / 286 | 113 / 259, all pass |

`dsn report --by crate` after: xpui 38,162, opds 23,288, the app 10,088,
core 3,416, alloc 2,582, xpui-dessen 1,966, dessen 1,672, xpui-chrome
1,430. Still 42,112 B over the 61,440 B ceiling; the budget table in
Cargo.toml (asks 99,072, code 78,626) predates the covers and was not
written again.

# Signing in (2026-12-11)

A server's saved user name and password now sign its requests in.

- **Only to the catalog's own origin.** `net::request` is still the one
  place a request leaves the app. With a `SignIn` (the open catalog's,
  made when its username is not empty; the password may be) and an
  address on the same origin as the catalog's (`opds::url::same_origin`:
  scheme, user part, host and port, letters in any case), it sends
  `GET <url>` with `Authorization: Basic base64(username:password)`
  through `dsn_http_request_to_sd`. Anything else (no sign-in, another
  host, metadata.dev, a cover or book on a CDN) takes the plain
  `dsn_fetch_to_sd`, as before. A redirect the device follows is the
  firmware's business: the app never builds a signed request to another
  host.
- **The data layer** (`crates/opds/src/http.rs`): `push_base64` (RFC 4648,
  host-tested with its vectors), `authorization`, and `refused`, which
  reads the status line `dsn_http_response_head` keeps after
  `DSN_ERR_DENIED`: 403 is `Refused` ("This server refused access."); a
  401 is `WrongSignIn` ("Wrong username or password.") when one was sent,
  else `NeedsSignIn` ("This server needs a username and password.", which
  replaces "cannot do yet"). The head is read into 8 bytes, out of line:
  just the status line.
- **Edit Server from the problem.** On a catalog's page, Needs Sign-In and
  Could Not Sign In offer Edit Server (prominent) instead of Retry: it
  opens the editor of the catalog browsed (its place in the list, kept in
  the session, checked against the page's origin, since the list may have
  changed). Back from it, the session signs in as the server is saved now
  and the page is opened again. Access Refused offers nothing: no sign-in
  helps.
- **The session** keeps the sign-in boxed (`Cell<Option<Box<SignIn>>>`),
  taken while a request runs, and the catalog's index. To keep the session
  in its heap block, `locale` became a `Box<str>` (a word smaller).
- **Fixtures**: `storage/signed` has Members (ann/secret, opens), Wrong
  Password, Members Only (none) and Closed (403); `net/opds.example`
  has `private.json` (and `-2`, `-3`) with a `.require` of
  `Authorization: Basic YW5uOnNlY3JldA==`, and `forbidden.json` (403).

Measured with `dsn report` and `dsn test --peaks` (release build):

| | Before | After |
|---|---|---|
| Image (code + constants) | 89,593 (83,014 + 6,579) | **91,583** (84,792 + 6,791), +1,990 |
| Asks | 103,552 | **105,536**, +1,984 |
| Heap peak (`deep`) | 9,208 | 9,208 |
| Stack peak (`navigation`) | 2,708 | 2,708 |
| Walks / runs | 113 / 259 | 122 / 279, all pass |

The largest new code: `Session::sign_in` (410 B, with base64 and the
header), `net::request` (270), `Feed::catalog` (about 210).

# Round 3: options, settings rows, acquisitions (2026-12-11)

- **No pencil.** A tap on a server opens it; a long press (`on_long_press`,
  the outer region `accepting(InputMask::LONG_PRESS)` only, so the row's
  own tap and its focus stop win) shows its options, a `Modal` with
  `Scrim::Dim` given to `NavigationScreen::cover`: Open (first, so
  Confirm-Confirm opens), Edit, Delete. Delete asks "Delete <name>?",
  Delete / Keep, Keep selected, and lives only there: the editor's Danger
  Zone is gone. The hint says "Hold a server for its options."
  (`Choose a server for its options.` on a board without a touchscreen).
- **Keys.** The user's rule is that holding Confirm opens the options. dessen
  sends no held key (no long-Confirm event; `DSN_EV_LONG_PRESS` carries a
  point), and XPUI routes `LONG_PRESS` only by touch, so it cannot be done in
  the app. Until it can: on a board with no touchscreen, Confirm on a row
  shows the options (Open first); on a board with both, Confirm opens and the
  options are a long tap away. Once dessen and XPUI have a held Confirm,
  `ServerRow` loses its `Input::has_touchscreen()` branch.
  **Done since:** dessen marks a held Confirm (`DSN_EV_HELD`) and XPUI reads it
  (`Input::long_pressed`), so on every board Confirm opens and a held Confirm
  shows the options; `ServerRow` has no touchscreen branch, and the hint is
  "Hold a server for its options." everywhere.
- **Editor rows** are `ListRow`s with `value`: "Not Set" when empty,
  "******" for a password, the host for the address (the theme gives a
  value all the room it asks, so a whole URL cut "Server URL" to "…").
- **The bar** says "Servers", no count.
- **Acquisitions, a plain mapping** (`opds::publication::acquisition`, as
  CrossPoint's `acquireLabel`): the link's relation names the button. `buy`
  is Buy, `borrow`/`subscribe` Borrow, or Place Hold when no copy is free
  (`availability.state` unavailable, or 0 copies of some); open access and
  `acquisition` Download. Each fetches its link as Download does: signed on
  the catalog's own origin, kept only when it is an EPUB, else "Not a Book"
  (no purchase, loan or hold is ever taken for done). A link's
  `properties` (its offset kept in the `Link`, read when the book shows)
  give the facts Price ("6.99 EUR"), Copies ("2 of 5"), Holds and Your
  Place. A sample (`acquisition/sample`, `preview`) in EPUB adds Sample,
  outlined: fetched as "<title> (Sample)" and opened in the reader. A link
  to a publication document (`application/opds-publication+json`) opens it
  as a page, through `feed::open`: indirect resolution at the cost of a
  media-type test. Rows mark Buy and Borrow (outlined); the price and holds
  are not in the rows (each row would grow, and the page's rows are
  preallocated). The kept page index format is 4 (Access grew).
- **Fixtures**: `storage/shop` and `net/opds.example/shop.json` (Bought,
  Lent, Waiting, Sampled, Linked Book), `hold/waiting` (a JSON answer).
  Dune's buy link with its price is now a Buy.

| Step | Asks |
|---|---|
| Before | 105,536 |
| Long-press options, editor value rows | 105,360 |
| Danger Zone removed | 105,360 |
| `Modal` with `Scrim::Dim` for the options, not `confirmation_dialog` | 104,624 |
| Address shown as its host | 104,688 |
| Acquisitions (mapping, offers, Sample, documents) | 107,792 |
| Offer facts through `words::facts`; no access line for what acts | 107,248 |
| Offer read from the `properties` offset | 107,120 |
| clippy's `map_or_else` | **107,056** |

Image 93,116 (code 86,196 + constants 6,911), was 91,583. Heap peak 9,208
and stack peak 2,708, unchanged. 134 walks, 315 runs, all pass.


# Long lists (2026-12-11)

A feed of any length is one list: its rows on the card, a chunk in
memory, the next page read onto its end as the reader nears it, and no
Previous or Next (see "Long lists: the rows on the card", "Infinite list"
and "Covered list" under Decisions).

**Before**, on the fixtures of `tests/long-lists.scenarios`: no crash or
trap; a page of 150 books kept its first 32, and keys wrapped from the
32nd to the first, so "the 140th row" opened Book 013; a page of 120
links kept about 32 (the text cap) and Back put focus at the top; a feed
of five pages chained by `next` showed its first page only, behind Next.

**Caps chosen**: 512 rows (`ROWS_MAX`, the card's files are 16 rows each:
32 chunks), 16 pages (`PAGES_MAX`), 24 parts (`PARTS_MAX`), titles 120
and authors 64 bytes as before. Past a cap the list stops growing: no
further page is read.

**Memory.** What a list holds is the same for 32, 150 and 500 rows: on
the host 946, 948 and 946 bytes (`tests/data/chunks.rs`); on the device
the heap peak of the walks that scroll each to its end is 3,056 B for 32,
150 and 500 alike, and the stack 2,596 B. The links' list (120 rows in
lists of 16) peaks at 5,768 B. Opening the 500-row page costs 14.7 M
instructions (indexing it and writing 32 chunks); a step of scrolling,
about 0.2 M.

| | Before | After |
|---|---|---|
| Asks | 107,472 | 113,504 |
| Image (code + constants) | 93,524 (86,602 + 6,911) | 99,507 (92,392 + 7,115) |
| Heap peak (all walks) | 9,208 (deep, level 9) | 8,760 (caps) |
| Stack peak | 2,724 | 2,724 |

Both columns from one build path (the local XPUI checkouts), "before"
being the app as Round 3 left it. The squeeze: Previous and Next and the
turn code removed; one lazy stack for book rows and lists of links, not
two (1,904 B); chunk text read through `utf8::push` in pieces, not
`String::from_utf8` (624 B). The rest is the card store (`feed/chunks.rs`
and `feed/kept.rs`: 2.9 KB), reading pages onto one list and its parts,
the screens' cover and uncover, and `on_appear` with the lazy stack's
appearing rows in XPUI.

**Walks**: `tests/long-lists.scenarios`, 18 walks, every screen checked
(`coverage = full`): the 150, 120 and 5 × 30 lists to their end by keys
and by swipe, the 140th row (110th link) opened and Back to it, a next
page that fails (the reason on the line), and 32 and 500 rows to the end.
The paged walks of `opds-browser.scenarios` now show the feed's two pages
as one list (`paged`, `paged-third`).

# Calibre (2026-12-11)

From an end-to-end run against Calibre 9.20: Calibre serves OPDS 2 at
`/opds` only to a request whose `Accept` asks for it. A feed request sends
`Accept: application/opds+json` (`http::FEED_ACCEPT`); a publication's own
document `Accept: application/opds-publication+json,application/opds+json`
(`http::PUB_ACCEPT`); a cover, a book and metadata.dev send none. The line
is kept with the fetched page (`Fetched::accept`), so a page fetched again
asks the same way.

Every request goes through `dsn_http_request_to_sd`, signed or not: it
keeps the answer's head, where `dsn_fetch_to_sd` now gives a 401 or 403 as
a plain I/O error. So Needs Sign-In and Access Refused say why again, and a
signed request answered 400 (Calibre set to Digest) says "Sign-In Not
Supported · This server asks for a sign-in method the app can't use."
(`http::failed`, `Error::SignInUnsupported`). Digest is not implemented.
Credentials still go only to the catalog's own origin.

Fixtures: `net/calibre.example` (a feed and a publication document, each
answering 401 without its `Accept` line), `net/digest.example` (400 with a
Digest challenge), `storage/calibre`. Walks: `calibre`,
`calibre-document` (its year comes only from the document), and
`sign-in-not-supported`; `needs-sign-in` and `refused` now go through the
request call too. Asks 113,120 → 113,504; heap peak 8,416 → 8,760 (the
request line is on the heap), stack unchanged.

# PSRAM boards only (2026-12-11)

The user's decision: until TASK-163 (code run from outside RAM) the app runs
on PSRAM boards only. `app.json` `requires` `psram`; dsn holds such an app
to what a PSRAM board gives an app (4 MB, CrossPoint's `MAX_APP_MEMORY` on
every ESP32-S3) instead of the 61,440 B ceiling, and reports the X3 and X4
unsupported. The committed `.cargo/config.toml` links at 160 KB, in a
`target.'cfg(target_arch = "riscv32")'` table so `dsn test`'s own flags do not
drop it: 128 KB holds the release build but not the test build (15,040 B
over). `.cargo/local.toml` keeps only the local paths. `stack!` rose from
3,008 to 3,168 B (approved): `calibre-document`'s download reached 2,868 B in
one run, under the 10 % `dsn check` asks.

Measured with today's local xpui: asks 118,864 B (code 97,504, constants
7,215, `.bss` 10,960 with the heap's 10,432, stack 3,168); heap peak 8,344 B
(`caps`), stack peak 2,756 B (`calibre-document` `@Download`); 364 walks, 0
failed; `dsn check` 0 problems, 0 warnings. The budget table is
`dsn report --update-budget`'s.

# Passwords obfuscated, not plain (2026-12-12)

The user's decision: no password in plain text in `catalogs.json`. dessen's
`dsn_keystore` cannot hold it: it is write-only, made for LCP content keys
the firmware reads (CrossPoint's `keystore` writes a book key; nothing reads
one back to an app). So the app hides the password itself, as CrossPoint
hides its own OPDS passwords (`password_obf`, XOR with a device key), with
no dessen change.

**This is obfuscation, not encryption**, as CrossPoint's store is. It keeps
a password from being read off the card at a glance and from working on
another reader; anyone with this app on this reader, or who reads this code
and the reader's key, gets it back.

- The key is `dsn_device_id`: 32 bytes (64 hex digits) the firmware derives
  from the reader's secret and the app's name, so it differs per reader and
  per app (`net::saved::device_key`).
- `opds::catalogs::hidden`: the file keeps, in hex, four check bytes
  (`"OPDS"` XOR the key's first 4) and then the password, each byte XOR the
  key's last 28 in turn. The check tells this reader's key from another's:
  a card moved to another reader reads as no password (the server then asks
  for one), not as a wrong one. Hex, not base64: no base64 decoder to carry.
- Without a key (a board with no device id) the password is not saved.
- **Migration**: a `"password"` saved as typed is still read once; the list
  says so (`List::plain`) and `net::load_catalogs` saves it again at once,
  hidden. Fixture `storage/signed` keeps hidden passwords (the desktop
  runner's key), `storage/calibre` a typed one, so the walks go through both.
- A list saved on another reader loses the passwords it cannot read the
  next time it is saved here.

Tests: `catalogs::hidden` (keys from device ids, round trip, never shown,
another key or damage reveals nothing) and `catalogs::tests`
(`passwords_are_saved_hidden`, the on-card format pinned;
`a_typed_password_is_read_once_and_hidden`; `another_reader_reads_no_password`).
364 walks, 0 failed, no golden changed. Image 104,728 → 105,908 B
(+1,180: `load_catalogs` +646 with the revealing, `save_catalogs` +248 with
the hiding, `device_key` 164, the hex reader 76); asks 118,864 → 120,048 B;
heap peak 8,344 B and stack peak 2,756 B unchanged. The catalog I/O moved to
`src/net/saved.rs`, which keeps `net.rs` under 400 lines.

# Scrolling a long list (2026-12-13)

A swipe down a list of books cost 0.6 to 1.3 M instructions and about 74
card reads (each a file opened on the device): the screen walks the rows
in sight several times a frame (XPUI routed a swipe from two trees, landed
focus on a third, painted from a fourth, each building every row in
sight), the rows in sight straddle two chunks, and the one window read
both chunks again on every walk, at about 50 instructions a byte
(`utf8::push`, `String::push`, the check).

- **XPUI** (`screen/runtime/input.rs`, `swipe.rs`): a swipe is routed from
  one tree, the paging views' claim and the page asked of the same table;
  the tree focus lands in is walked with no focus, so a lazy list does not
  place the row the page left by measuring every row between. Rows built
  for a page of a 100-row lazy list: 103 to 75 (its tests
  `a_swipe_builds_the_tree_once`,
  `a_page_of_a_lazy_list_builds_only_the_rows_in_sight`).
- **Here** (`feed/chunks.rs`): the chunk the window held is kept before it
  while unchanged (inside the window's box: `Feed`, moved through the
  frames that read a page, keeps its size), and is the window again when
  asked for. One that changed is written back and let go of, so reading a
  page still holds one chunk. Tests in `tests/data/chunks.rs`:
  `rows_walked_again_across_two_chunks_are_not_read_again`,
  `a_changed_chunk_is_written_back_before_the_one_kept_shows_again`.

Per swipe, `dsn test --peaks`, 480x800, before and after: long-books 0.64
to 0.97 M and 0.37 to 0.42 M; five-hundred 0.63 to 0.97 M and 0.37 to 0.42
M; paged-shelf (between its pages) 0.62 to 0.80 M and 0.38 to 0.41 M;
many-links 0.27 to 0.49 M and 0.13 to 0.31 M; a 99-book page of long,
accented titles (a stand-in outside the repository) 0.88 to 1.31 M and
0.40 to 0.52 M, card reads about 74 to 4.5. On the emulated Picco
(eink-qemu), the swipe's release to the frame handed to the panel: 0.60
to 0.83 s and 0.29 to 0.36 s for that page; 0.37 to 0.46 s and 0.23 to
0.24 s for long-books; the panel then takes about 0.34 s.

Cost: what a list holds is 1,442, 1,444 and 1,442 bytes on the host for
32, 150 and 500 rows (was 946, 948, 946); the heap peak of a list walk
rises by about 0.7 to 1.2 KB, the app's peak (caps) 8,344 to 8,864 B of
10,416; stack peak unchanged (2,756 B); image +604 B. 366 walks, 0
failed, no golden changed.

# On dessen's app-side layer (2026-12-14)

decision-27 took dessen's firmware ABI back to its pull request's call set
(`fs_folder`, `text_input_with`, `http_request_to_sd`,
`http_response_head`, `download_start/status/cancel` and `image_draw` are
gone) and put what they did into the SDKs. The user: OPDS is mainly a
test of that layer, and losing features is fine. This supersedes what
the sections above say of downloads, covers, the folders and the request's
head.

What changed:

- **Target: RV32IM** (`riscv32im-unknown-none-elf`), what a device's VM
  runs by default (`DVM_RVC=0`). `.cargo/config.toml` and
  `rust-toolchain.toml`; `-inline-threshold=23` (21 to 25 give one and the
  same smallest image of 10 to 30 on Rust 1.100).
- **Requests**: every request is dessen's `http::Request::get(url)
  .header(..).save_to(path)` (`dsn_fetch_to_sd`), through `xpui_dessen`'s
  re-export (`src/net/request.rs`): feeds and publication documents with an
  `Accept` header, the catalog's `Authorization` only on its own origin,
  More Info's lookups, books. The app puts XPUI's network sign up round
  the call itself (`xpui::host::set_network_activity`), as the layer's
  calls are not `system`'s signed ones. Header values now (`FEED_ACCEPT`,
  `PUB_ACCEPT`, `http::authorization` give the value, not the line).
- **Why it failed** comes from the layer's `Error` alone (`code_of`, then
  `opds::http::failed(code, sent)`): DENIED is a sign-in wanted, or the
  wrong one when one was sent; CANCELLED (now -6) is said nowhere, and
  what was on screen stays, or the book's screen leaves (below); the rest
  as before. The response-head parsing is gone.
- **Downloads block**, under the app's own popup ("Downloading <title>",
  `Popup::show`, no bar, no Cancel) over the screen as it was, buttons
  and all; nothing reaches them while it blocks (`net::download`). Back or
  Home on the device (`b` in a walk) stops it in the firmware: nothing is
  kept, and the book's screen leaves, as one Back did while it downloaded
  in the background. Then the book's screen shows the result in place of
  the popup (Downloaded and Read, or the badge saying why). Background
  downloads, `Msg::Progress`, `Msg::LeaveDownload`, `on_key` and `tick` on
  the Book screen are gone.
- **Files**: `files::config` and `files::cache`, flat in the app's own
  folder (`<app folder>/catalogs.json`, `<app folder>/cache-feed0a.json`
  and its `.r12`, `.p1`... beside it, `cache-metadata.json`). The desktop
  runner's folder is `/app`: the storage fixtures moved from
  `.config/app/` to `app/`, and `new` and `downloaded` got an empty
  `app/` (no call makes a folder; on a device the app's folder holds the
  app).
- **Text**: plain `dsn_text_input`, which opens empty: the prompt says the
  value it replaces, "Username (now: ann)" (cut to 36 bytes; never the
  password). Cancel keeps the value, nothing typed empties the field (the
  address keeps its value), as before.
- **Covers**: a drawn closed book only (`components/cover.rs`); the cover
  fetch, "Loading Cover", `publication::cover` and its `images` reading are
  gone. (Back since: the last section.)

What was lost:

- Download progress (the bar, "Loading" without a size) and background
  downloads; the bar's arrow and a tap no longer reach the app while a
  download blocks (Back and Home do, through the firmware).
- Cover pictures.
- 403 told from 401 ("Access Refused"): both are Needs Sign-In (or Could
  Not Sign In when one was sent). Digest detection (a 400 to a signed
  request, "Sign-In Not Supported"): it is Could Not Load now.
- The keyboard starting from a field's value.

Sizes, `dsn report`, release build:

| | before (rv32imc) | after (rv32im) |
|---|---:|---:|
| app.bin | 108,768 B | 145,544 B |
| `.text` | 98,696 B (budget of 2026-12-12) | 138,536 B |
| asks | 122,896 B | 159,744 B |
| heap peak / heap! | 8,888 / 10,416 B | 8,864 / 10,416 B |
| stack peak / stack! | 2,948 / 3,168 B | 2,924 / 3,232 B |

RV32IM is the growth: the same code was about 141 KB of `.text` on
rv32im before (the phase 2 research), so the migration itself saves a
little. The link ceiling rose from 160 to 192 KB: the test build (`inspect`
and panic messages) is 192,521 B, 9 bytes past 188 KB. `stack!` rose 3,168
to 3,232 B, the 10 % over the peak `dsn check` asks: the peak is `caps`'s
More Info, with the layer's 256-byte request text on the stack; a
download's is 2,884 B. Slimming tried: dropping the cover's `images`
reading from the data layer, -644 B (kept); the inline threshold measured
again (23 kept); the layer's request text on the heap instead was not
tried (it is dessen's, not the app's).

Walks: the cover walks (`cover-*`, 10) and `downloading-no-size` and
`downloading-arrow` went; `sign-in-not-supported` is `calibre-digest`
(Could Not Load); `refused` shows Needs Sign-In; `downloading-back-home`
is new (Back stops the download, Back again reaches Servers). The
download walks check the popup alone: the frame that puts it up reports
only it, and the screen below is in the picture. 353 walk runs, 0
failed; data layer 67 + 55 tests (the two cover tests went).

# Covers back, and the bar's arrow while a call blocks (2026-12-16)

dessen gained two calls, `back_button` (29) and `image_convert` (55), and
XPUI and xpui-dessen use them. This supersedes what the section above says
of covers and of the arrow.

- **The arrow stops a blocking call.** After each paint that moves it, XPUI
  tells the host where a pushed screen's bar draws its way back, the arrow
  and the title (`InputSource::back_button`); xpui-dessen passes it to
  `dsn_back_button`, and the firmware takes a tap there as Back, also while
  a call blocks. A download, a cover, More Info and a feed page are
  stopped by the arrow as by Back. The app changes nothing for it.
- **Covers.** `publication.cover` names the image again (`COVER_HEIGHT`,
  `images` read as before), and `cover_png` says its type is PNG: the
  board picks its decoder by the file's name. The Book screen shows the
  drawn closed book first; its `tick` asks for the cover once
  (`Msg::Cover`): Wi-Fi, then the app's "Loading Cover" popup (no Cancel)
  over the screen, then `save_to` into `cache-cover.png` or `.jpg`, then
  `dsn_image_convert` into `cache-cover-<hash>.bmp` (FNV-1a of the URL and
  the height), as tall as the cover's box, and the picture deleted
  (`src/net/cover.rs`). The cover draws the BMP from the card through
  `xpui_dessen::library::draw_image`, centred in the box, 512 bytes of
  stack a strip, nothing on the heap. A book opened again finds its BMP and
  draws it in the first paint, without the network. Back, Home or the
  arrow while it loads stops it and leaves the book (`dismiss`); anything
  else (no Wi-Fi, a 404, a file the board cannot read) leaves the closed
  book. The ring over the placeholder is gone: the popup says it.
  Converted covers stay in the cache, one file of about 2 KB a book seen.
- **Fixtures.** The covers are back (`covers/first.png`, `nautilus.png`,
  `second.jpg`, `moby/small.jpg`, `robur.json`, `storage/coming`).
  `storage/stalled` has a book whose cover server goes silent
  (`covers/stalled.jpg.stall`) and `quiet.json`, a feed with a silent link;
  `storage/kept` holds that book's converted BMP, made by dessen's own
  converter at the 150 px the cover is at 480x800 in a walk. The empty
  `app/` of `new` and `downloaded` went: the runner makes the app's folder
  (`new/.keep` keeps the folder).
- **Walks.** The ten cover walks are back, as they were, and their goldens
  did not move. New: `cover-stalled` (the popup), `cover-stalled-back` and
  `cover-stalled-arrow` (Back and the arrow leave the book), `cover-kept`
  (the card's BMP, no network), `cover-again` (open, Back, open),
  `downloading-arrow` and `feed-silent-arrow` (the arrow stops a download
  and a feed page). A walk taps the arrow in pixels (`t30,32`) while the
  app waits: the frame on screen draws only the popup, and `@back` finds
  no bar to look in. 383 walk runs, 0 failed; data layer 67 + 58 tests.

Sizes, `dsn report`, release build:

| | before (2026-12-14) | after |
|---|---:|---:|
| app.bin | 145,544 B | 149,192 B |
| `.text` | 138,536 B | 142,048 B |
| asks | 159,744 B | 163,632 B |
| heap peak / heap! | 8,864 / 10,416 B | 8,864 / 10,416 B |
| stack peak / stack! | 2,924 / 3,232 B | 3,132 / 3,456 B |

Of the 3,648 B: XPUI's telling of the arrow, 368 B; dessen's BMP drawing,
1,148 B; the cover's fetch, conversion and cache, 1,092 B; the cover's
canvas, the `images` reading and the rest, about 1 KB. The ring over the
placeholder (about 860 B) and a second lookup of the cache (180 B) were cut.
The stack's peak is `indirect`, a cover drawn from the card under the
strip; `stack!` is the 10 % over it `dsn check` asks. The link ceiling rose
from 192 to 200 KB: the test build is under 1 KB past 192 KB.

# Covers in a bounded cache (2026-12-17)

This replaces the card's side of "Covers back" (2026-12-16): the converted
covers no longer grow without end, one `cache-cover-<hash>.bmp` per book.

- **Where.** dessen's `files::Cache` (the app-side layer, no firmware
  change): `cache-covers-<n>` beside `cache-covers.index`, in the app's
  folder. The index is a format byte, then one 5-byte entry (the key's
  FNV-1a hash, the slot) per cover, least recently shown first. A cover
  opened again is moved last; a new one takes a free slot, or the least
  recently shown one's.
- **Key.** `opds::publication::cover_key`: FNV-1a 32 of the cover's URL,
  then its height in pixels (little-endian), as 4 bytes. A unit test pins
  it (`a_cover_is_cached_by_its_address_and_height`).
- **Bound.** `COVER_SLOTS` = 32. The cover's box is 150 px tall at
  480x800 and at 1448x1072 alike (two and three bar heights; checked with
  `cover-kept` run at 1448x1072: a 97x150 BMP). A 1-bit BMP of a 2:3 cover
  is 2,462 B, a square one 3,062 B: at most about 100 KB on the card for 32
  covers no wider than tall. `image_convert` keeps the aspect and covers a
  box 0.6 of the height wide, so a cover wider than tall costs its width,
  and one narrower than 3:5 its extra height; a unit test checks the
  square bound
  (`the_cached_covers_fit_a_few_hundred_kilobytes`).
- **When.** The kept cover is looked up before the book is made
  (`publication::show` → `kept_cover`), so the first paint draws it; a
  missing one is fetched on the first tick, as before. A failed conversion
  drops its key (`Cache::remove`), so nothing broken is drawn again.
- **Fixture.** `storage/kept` holds `cache-covers-0` (the BMP) and
  `cache-covers.index` (`01 72 a4 6e 6b 00`: format 1, the key of
  `covers/stalled.jpg` at 150 px, slot 0), the index written by
  `files::Cache` itself.

The stack. A lookup returns a `Path` (256 B), and the index is read into
the lookup's frame, so made under the book's frame it put `cover-kept` at
3,468 B. `show` now reads the publication (`read`), looks the cover up
(`kept_cover`) and makes the book (`present_book`) in three calls of its
own, each gone before the next, and hands the publication read on whole:
the cover walks went from 3,068 to 2,820 B, `indirect` from 3,132 to
2,884 B, and the peak is `caps`, 2,924 B at More Info. Splitting `show`
in two (lookup, then the book) left the read under it: 3,764 B.

Gates: clippy (four forms and the data layer's two) 0 warnings; data
layer 67 + 60 tests; 383 walk runs, 0 failed, no golden moved; `dsn
check` 0 problems, 0 warnings.

Sizes, `dsn report`, release build, both built at one path:

| | before | after |
|---|---:|---:|
| app.bin | 149,232 B | 151,408 B |
| `.text` | 142,088 B | 144,268 B |
| asks | 164,816 B | 165,840 B |
| heap peak / heap! | 8,864 / 10,416 B | 8,864 / 10,416 B |
| stack peak / stack! | 3,132 / 3,456 B | 2,924 / 3,456 B |

Of the 2,180 B: dessen's cache, 1,428 B (`open` 1,152); `show` in three
calls, 320 B; the key, the lookup and the conversion into a slot, less the
hex name they replace, about 430 B. The budget in `Cargo.toml` was moved
with `dsn report --update-budget`. `stack!` stays at 3,456 B, 18 % over
the new peak.
