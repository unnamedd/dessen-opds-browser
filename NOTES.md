# OPDS browser: data layer notes

What was decided, what was measured, and what is still open, for the data
layer (no UI yet). Measured 2026-12-08 on Rust 1.100.1 and the dessen runtime
in `dsn`, after an independent review and the changes it asked for. Estimates
are marked as estimates.

## Layout

| Where | What |
|---|---|
| `crates/opds/` | `no_std` + `alloc`, no xpui and no dessen. Tests run on the host: `cd crates/opds && cargo test` (its `.cargo/config.toml` picks the host target). |
| `crates/opds/src/json.rs` | Pull parser over a `Source` (`read_at(offset, out) -> Option<usize>`, None = a card error), read through a window of any size. Non-recursive skip; `\u` escapes, surrogate pairs, lone surrogates and invalid UTF-8 as U+FFFD. `Reader::error` tells `Storage` (the card) from `Malformed` (the document). |
| `crates/opds/src/url.rs` | Byte-level RFC 3986 resolution, percent-encoding, RFC 6570 expansion (`query`, `searchTerms`). |
| `crates/opds/src/vocabulary.rs` | Link relations as bits, links (one rule for what a link allows: `Link::access`), language maps, contributor names. |
| `crates/opds/src/feed.rs` | One feed page as an index of rows (navigation, group headings, publications), with its links (next, previous, first, last, search). |
| `crates/opds/src/publication.rs` | One publication's details, read again from its byte offset in the feed file; `summary`, `year`, `thumbnail`, `download`. |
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
  document. No crate does this smaller (Memory, "JSON crates").
- **Fetching.** Everything goes through `dsn_fetch_to_sd` into a file in the
  app's folder, then `dsn_fs_read_at`. Also for metadata.dev: the Dune ISBN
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
- **Fetch v2 seam.** `net::Fetched { file, requested, status, final_url,
  content_type }`: today `status`, `final_url` and `content_type` are `None`.
  `Fetched::base()` is the final URL when known, else the requested one;
  every relative link resolves against it, and the stack keeps it.
- **Errors.** `opds::Error`: `NotOpds`, `Malformed`, `NeedsSignIn`,
  `NotFound`, `Network`, `TooLarge`, `Storage`, `BadUrl`, `Unavailable`,
  `NotABook`, `BadAnswer` (metadata.dev answered with something that is not a
  JSON object). `Error::from_fetch` maps dessen's codes (`opds::code`, checked
  against `dessen::DSN_ERR_*` at compile time in `net.rs`). A card error
  partway through a file is `Storage`, not `Malformed`.
- **Covers.** A publication keeps the first 2 images the firmware can decode
  (JPEG, PNG, GIF, BMP by media type; by the href's extension when there is
  no type), hrefs up to 512 bytes, with their declared size.
  `Publication::thumbnail(height)` picks the smallest at least that tall,
  else the tallest; images without a size come last. Rows in a list keep no
  image (see open questions).
- **Acquisitions.** Up to 3 per publication, hrefs up to 512 bytes; when they
  are full, a download takes the place of the last link that is not one (in
  place: the order may change).
- **Downloads.** Open-access EPUB only: the firmware reads EPUB, TXT, MD and
  XTC, not PDF. A generic `acquisition` link to an EPUB counts as
  downloadable, as the firmware's own catalog treats it. Buy, borrow,
  subscribe, LCP, indirect acquisitions (`properties.indirectAcquisition` an
  array or an object) and PDFs are "not available here" (`Access::NotHere`);
  a sample is not the book (`Access::None`).
- **Download folder and names.** The SD root, named `Author - Title.epub`:
  what the firmware's OPDS catalog does by default (`OpdsBookBrowserActivity::
  downloadDestination`, `SETTINGS.opdsDownloadFolder` = ""). An app cannot read
  that setting, so a user who changed it gets the root. The name is cleaned as
  `StringUtils::sanitizeFilename` does (100 bytes, `/\:*?"<>|` to `_`,
  controls dropped, leading and trailing spaces and dots trimmed, `book` when
  empty). **A download never replaces a file** (`download::target`): when
  the name holds an EPUB it is that book, already downloaded (`net::
  Downloaded::Already`, the UI offers to open it); when it holds anything
  else, `Name (2).epub` up to `Name (9).epub` is used. A download that does not
  start with `PK\x03\x04` is deleted: only a file the app has just created.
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
  `Error::NeedsSignIn`.

### Caps

| Cap | Value | Past it |
|---|---|---|
| Rows a page keeps (`feed::ROWS_MAX`) | 32 (64 until 2026-12-08) | rows left out, `Feed::more` set; the feed's links still read |
| Row text (`feed::TEXT_MAX`) | 2 KB (4 KB until 2026-12-08; allocated once: 2,680 B with the longest row) | same |
| Row title / authors line | 120 / 64 bytes | cut at a character boundary |
| Feed hrefs (navigation, pages, search) | 512 bytes (1,024 until 2026-12-08) | link dropped |
| Publication title, subtitle / names / name count | 256 / 96 bytes / 6 | cut / dropped |
| Description (OPDS and metadata.dev) | 2,048 bytes | cut, `description_cut` set |
| Acquisitions / covers per publication | 3 / 2, hrefs 512 bytes | dropped (a download replaces another kind) |
| Navigation levels with files of their own | 8 (deeper ones share a pair) | Back fetches again |
| Download names tried | 9 | `Error::Storage` |
| Catalogs | 16; URL 256 bytes, title 64 | Add refuses; a longer saved URL is skipped |

### Toolchain and lints

- `rust-toolchain.toml` raised from 1.97.1 to 1.100.1, with the dessen-tooling
  template's `-C llvm-args=-inline-threshold=23` (smaller images).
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
  builds the data layer's tests for riscv32im-unknown-none-elf, which has no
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

## Tests

`cd crates/opds && cargo test`: 93 tests, all pass (47 unit tests in the
modules, 46 in `tests/data/`, one binary: feeds 17, publications 11, limits 9,
metadata 7, windows 2). They cover every edge case of the test catalog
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
XML search links allowed; a lone low surrogate decoded; a lone high surrogate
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
  (`paged/1.json`, `paged/2.json`, next after the publications, first, last,
  facets, a PDF, a loan), a templated search and its result
  (`search%3Fquery=verne`), a publication document (`dune.json`: language-map
  title, ISBN, price, LCP, open-access PDF, preview, three images), a sign-in
  document, a cut download, a 500 error, Atom.

## Open questions

1. **Size (for the user).** The data layer costs 26 to 35 KB of image
   depending on scope (Budget above), and its heap needs 8.5 KB for a feed and
   a publication, 19 KB at worst. With a 38 to 44 KB UI (estimate) the app
   does not fit in 64 KB at any scope. CrossPoint lets an app ask for up to
   128 KB on boards without PSRAM (`dsn report`), but `dsn check` warns above
   64 KB. Choose: allow this app more memory (or require PSRAM, as covers
   already want), or cut scope and caps further.
2. **Covers in lists.** Rows keep no image href today (memory per row). Add
   one href per row when the decode call lands, if lists should show covers.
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
- A detail screen: title, authors, a cover image or placeholder, a long
  description in paragraphs, facts (series, publisher, year, pages), one
  primary action (Download, or Open when already downloaded) and outlined
  secondary ones (More Info).
- Text input, for search and for Add Catalog's URL; a way to remove a
  catalog.
- Status states: Connecting, Loading, Could Not Load, Not an OPDS Catalog,
  Needs Sign-In, Empty, Downloaded (and open it), Catalogs File Damaged.
- Pages: Next and Previous on the toolbar.
- A cover image view, when dessen's image decode exists.
- Label truncation (`text_layout::cut`): the data layer does not cut labels.

# The screens

On the new XPUI API (`View` bodies, `Screen::body`), composed only: no
measuring, no coordinates, no `Renderer`, no `engine` feature. The cover is
`Canvas` art, the one place with `Rect::new`.

## Layout

| | |
|---|---|
| `src/screens/mod.rs` | `Msg`, the one message type of every screen (the runtime is built once per message type), and the swipe that turns a page. |
| `src/screens/catalogs.rs` | Catalogs, the root: the saved list, Add Catalog (dessen's text input), Remove (picker, then the host's confirmation dialog, Keep selected), the empty state. |
| `src/screens/feed.rs` | Feed: a catalog page. The page's own rows, then each group under its heading with See All; Search, Previous and Next in the bar when the page offers them; Nothing Here; a problem with Retry. |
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
  panel keeps the previous screen until the answer is in.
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
  ("Remove Paged Catalog?", Remove / Keep, Keep selected).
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

`dessen::heap!(21248)` and `dessen::stack!(5056)` are the **test build's**
peaks plus 10 %: the screen tests run the `inspect` build in the same heap
and stack, and it needs about 2.3 KB more heap and 0.9 KB more stack than
the release build (whose peaks are 16,992 and 4,036). `dsn check`: 25 %
over each peak.

The `caps` walk is what the heap rests on: 16 saved catalogs at the URL
(256) and title (64) caps (`fixtures/storage/caps`), a page of 40 books
past the row and text caps with next, previous and search links of 506 to
500 bytes, and its first book past every cap (title, subtitle and
description 5,000 characters, 9 authors, subjects and languages of 200, the
short fields 300, 8 acquisitions and 8 covers with 500-byte hrefs: the
shape of `limits::a_publication_has_a_bounded_heap`;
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

## Tests

`tests/opds-browser.scenarios`: 42 walks (111 runs over the three sizes),
every screen and state with `check` lines, `coverage = full`, standards
`taps actions`; 26 goldens at 480x800, each looked at. Book's walks run at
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
10. **Memory.** 134,480 B asked after phase A, against 63,488: see
    "Memory: toward 62 KiB".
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
15. **Inline threshold.** 10 is 1,692 B smaller than 23 for this app
    (measured through `.cargo/local.toml`); `.cargo/config.toml` still says
    23. Change it?
16. **Scope for 62 KiB.** With every feature, the data layer comes to about
    26 KB after code cuts (estimate) against an 18 KB share. Which go:
    metadata.dev (3,332 B), editing the catalog list (3,032 B), search
    (1,080 B), download (1,392 B)? (Measured before the screens; each also
    drops its screen code.)
17. **The caps** were halved for the heap (rows 32, row text 2 KB, hrefs
    512 B): a page with more than 32 rows shows its first 32 and says so;
    a link longer than 512 bytes is dropped. Keep, or trade heap back?
