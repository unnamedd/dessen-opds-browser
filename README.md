# Opds Browser

A [dessen](https://github.com/Free-Ink/dessen) app for CrossPoint and FreeInk
readers, on [xpui](https://github.com/XPUI-Framework/xpui-framework), with
screen tests. Made with `dsn new`, from the
[Dessen CLI](https://github.com/Free-Ink/dessen-cli).

## What is here

| | |
|---|---|
| `src/main.rs` | The app's memory and the screen it opens on (Catalogs). |
| `src/screens/` | The screens: Catalogs (the saved catalogs, Add Catalog, Remove), Feed (a catalog page: links, groups, books, Search, Next and Previous), Book (a publication: cover, facts, description, Download or Read, More Info) and More Info (metadata.dev). One message type for all. |
| `src/components/` | What the screens are built of: a book's row, a feed's part (a group or the page's own rows), the cover, the facts, a problem with Retry. |
| `src/session.rs` | The pages the open screens hold, over the data layer's navigation stack. |
| `src/net.rs` (`src/lib.rs`) | The data layer's door to the device: Wi-Fi, fetching to the card, reading files a window at a time, downloads, metadata.dev, the saved catalogs. |
| `crates/opds/` | The data layer in plain `no_std` Rust: JSON pull parser, URLs, feed index, publication details, the navigation stack and its cache files, downloads, metadata.dev, catalogs, text. `cargo test` in that folder runs its tests on the host. |
| `tests/fixtures/net/` | Saved answers in `dsn`'s `net=` layout, for the data layer's tests and the screen tests. |
| `tests/fixtures/storage/` | The card for the screen tests (`fs=`): a first run, saved catalogs, none, a damaged list, a book already downloaded. |
| `NOTES.md` | Decisions, measurements and open questions for the data layer and the screens. |
| `app.json` | Its menu entry on the reader: title, description, and the boards it needs. |
| `tests/opds-browser.scenarios` | Its walks: one per screen and state, each with `check` lines that say what must be true there. |
| `tests/golden/opds-browser/` | What each screen looks like at 480x800, and the dessen version that drew it. |
| `.github/workflows/test.yml` | CI: the Dessen CLI's `dessen-test` action checks, builds and tests the app. |
| `rust-toolchain.toml`, `.cargo/config.toml` | The compiler, and how a dessen image is linked (RV32IM, 64 KB). |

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
