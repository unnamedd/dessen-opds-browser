# OPDS Browser

A [dessen](https://github.com/Free-Ink/dessen) app for CrossPoint and FreeInk
readers, on [xpui](https://github.com/XPUI-Framework/xpui-framework), with
screen tests. Made with `dsn new`, from the
[Dessen CLI](https://github.com/Free-Ink/dessen-cli).

**PSRAM boards only (X4 Pro, X4C, Sticky, Paper Mono, Metalio, EEGO A4,
Picco) until TASK-163.** The app asks for about 156 KB (RV32IM), more than the
61,440 B that lets an app run on every board, the X3 and X4 included; so its `app.json`
`requires` `psram`, it links at 192 KB (`.cargo/config.toml`), and `dsn`
holds it to what a PSRAM board gives an app. TASK-163, code run from outside
RAM, is what brings it back to every board.

**Saved passwords are obfuscated, not encrypted.** `catalogs.json` keeps a
server's password XORed with this reader's own key (`dsn_device_id`), as
CrossPoint keeps its own OPDS passwords: not readable at a glance and of no
use on another reader, but anyone with this app on this reader can get it
back. A password saved as typed by an older version is hidden the first time
the list is read.

## What is here

| | |
|---|---|
| `src/main.rs` | The app's memory, its splash, and the screen it opens on (Servers). |
| `src/screens/` | The screens: Servers (the saved catalogs: a tap or Confirm opens one, a long press or a held Confirm shows its options, Open, Edit and Delete, Delete asking first; the bar's + adds one), Add and Edit Server (name, address, user name and password, each a row with its value on the right, saved as it is typed), Feed (a catalog: links, groups and books in one list, its next pages read onto the end as the reader nears it), Book (a publication: its cover, fetched once and converted on the card, else a drawn book, its price or copies and holds, facts, description; the button its link names, Download, Buy, Borrow or Place Hold, then Read; Sample; More Info) and More Info (metadata.dev). One message type for all. |
| `src/components/` | What the screens are built of: a server's row, a book's row, a feed's part (a group or the list's own rows, built only while in sight), the cover, the facts, a problem with Retry or Edit Server. |
| `src/session.rs` | The pages the open screens hold, over the data layer's navigation stack, and the open catalog's sign-in. |
| `src/net.rs` (`src/lib.rs`) | The data layer's door to the device, on dessen's app-side layer (`http::Request::save_to`, `files::config` and `files::cache`, through `xpui_dessen`): Wi-Fi, fetching to the card, reading files a window at a time, downloads (blocking, under the app's popup; Back or Home stops one), metadata.dev, the saved catalogs (`src/net/saved.rs`: passwords obfuscated with the reader's key, which is not encryption; see NOTES.md), and the one place a request leaves the app (signed only to the catalog's own origin). |
| `crates/opds/` | The data layer in plain `no_std` Rust: JSON pull parser, URLs, sign-in (Basic) and what a refusal means, feed list (its rows on the card, a chunk at a time in memory), publication details, the navigation stack and its cache files, downloads, metadata.dev, catalogs, text. `cargo test` in that folder runs its tests on the host. |
| `tests/fixtures/net/` | Saved answers in `dsn`'s `net=` layout, for the data layer's tests and the screen tests. |
| `tests/fixtures/storage/` | The card for the screen tests (`fs=`), each with the app's own folder, `app/` (the desktop runner's `/app`), where it keeps its files flat: a first run, saved catalogs, none, a damaged list, long lists, servers with a sign-in (right, wrong, none, refused), a book already downloaded. |
| `NOTES.md` | Decisions, measurements and open questions for the data layer and the screens. |
| `app.json` | Its menu entry on the reader: title, description, and the boards it needs. |
| `tests/opds-browser.scenarios` | Its walks: one per screen and state, each with `check` lines that say what must be true there. |
| `tests/long-lists.scenarios` | Long lists: 32, 150 and 500 books, 120 links, five pages chained by `next`, and a next page that fails. |
| `tests/golden/opds-browser/` | What each screen looks like at 480x800, and the dessen version that drew it. |
| `.github/workflows/test.yml` | CI: the Dessen CLI's `dessen-test` action checks, builds and tests the app. |
| `rust-toolchain.toml`, `.cargo/config.toml` | The compiler, and how a dessen image is linked (RV32IM, 192 KB: PSRAM boards only, above). |

## Working on it

With [`dsn`](https://github.com/Free-Ink/dessen-cli) installed:

```sh
dsn check     # is everything in place: Cargo.toml, app.json, the tests
dsn test      # the screen tests, on the dessen runtime built into dsn
dsn build     # build/plugin/opds-browser/: copy it into /plugins/ on the card
dsn report    # what the app costs: card, memory, boards, largest code
dsn run       # on a reader's firmware, in the eink-qemu emulator
```

A new screen writes its golden and fails on purpose: open the picture in
`tests/golden/opds-browser/`, check that it shows what the walk names, and run
`dsn test` again. After a deliberate change, look at `build/screen-diffs/`,
then run `dsn test --update` and commit the goldens with the change.

Give every screen a walk, and every walk checks
(`check button "New" is style=prominent`, `check "Hyperion" below "Dune"`).
The format is the Dessen CLI's `docs/scenarios.md`. Writing a dessen app, the
screen standards and the API are in dessen's `docs/writing-apps.md`.

The app declares the standards `taps actions`. Its bar is xpui's
`NavigationScreen` bar; dessen's `bar` standard (8 px from the top, one line
plus 16 px tall) needs a bar of the app's own, as dessen-apps' `nook` draws.
