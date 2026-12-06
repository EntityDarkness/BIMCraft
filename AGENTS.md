# BIMCraft project instructions

BIMCraft is a clean-room BIM application written in Rust. The [README](README.md) lists its capabilities. Use the
[module map](CLAUDE.md#module-map) to find and read the crate notes and area guides relevant to your change.

## Rules

- **Never crash.** No `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!` or `unreachable!` outside tests (the workspace
  lints deny them), and no `unsafe`. Parameters, files and MCP input are hostile: check that numbers are finite and in range,
  and cap sizes (`MAX_POINTS`, `MAX_TEXT`, `MAX_COORD`); a whole file read is held to the memory the machine has free
  (`memory.rs`), since running out of it is a crash nothing catches. `Session::execute` runs every command under
  `catch_unwind` and restores the model on any failure; `hostile_params_never_panic_or_break_the_model` sweeps every command.
- **Reuse existing code.** Search the codebase for commands, types and helpers first. Reuse or extend them where practical,
  preserving the behaviour existing callers rely on.
- **Functional design.** Compose domain logic from functions with explicit inputs and outputs. Prefer pure functions
  and immutable data. Keep mutation and I/O explicit at their boundaries.
- **Everything is a command** (`ALL` in `crates/core/src/commands.rs`): an id after Revit's tool name, a Revit-style shortcut,
  a params doc written for agents, and a JSON `run`. The CLI, scripts and MCP all go through `Session::execute`, so new
  behaviour is a new command or parameter, with a test.
- **Every element has an id and a GUID** (`ids.rs`), as Revit's ElementId and UniqueId: the id (six digits from 100000) is for
  people and may change when an element comes in from another file; the GUID never changes, and anything that points at an
  element holds it. Library entries (`library.rs`: types, materials, families, phases, …; ids down from 999999) and parts
  (`HasPart`) have both too. Everything new follows this standard: what to register where is in
  [crates/core/CLAUDE.md](crates/core/CLAUDE.md#ids-and-guids).
- **A file is read kindly, a command strictly.** The model's types keep `deny_unknown_fields`, so a misspelled key in a
  command's params is an error. `Model::read` leaves out of a file what this version doesn't know (`lenient.rs`) and `open`
  lists it as `left_out`; a file of a newer `format` is refused. A change an older version would misread bumps `FORMAT` and
  adds a step to `Model::migrate`.
- **Validate in one place.** Commands build elements; `Model::check` validates the whole model after each command and the
  engine rolls back when it fails. New rules go there, with an error that says what to fix.
- **Documentation is English.** Docs under `docs/`, `README.md` and elsewhere are English; Russian only where asked.
- **No code values in code.** A standard's, utility's or practice's number is a building code's rule in `data/codes/`,
  with its source; Rust holds the method, physics and caps ([building codes](docs/areas/building-codes.md)).
- **Clean-room.** Never copy Autodesk content: no families (`.rfa`), templates, icons, help text, or anything from inside
  `.rvt` files; a reader may read a user's file, it never bundles or extracts assets for the project. Formats come from
  public specifications (IFC4 is ISO 16739). A format with no public specification (Revit's `.rvt` and `.rfa`) may be read
  only under the fence in [docs/rvt-provenance.md](docs/rvt-provenance.md): the code is `crates/rvt`, Apache-2.0 only
  because it holds code ported from rvt-rs, `bimcraft-core` never depends on it, and every module and format finding
  there names its source. Assets are original or openly licensed; the lettering of drawings is drawn in code (`font.rs`), the exceptions being
  IBM Plex under the OFL, the interface's font and one text types letter notes in (`assets/fonts`, read by `text.rs`;
  `NOTICE` and each OFL.txt go in every package), and PDFium's Foxit fonts (BSD-3, `NOTICE`) for a placed PDF's text (hayro); a text type may also name a font the user's system has, read where it is and never bundled or copied into a project.
- **The core has no UI.** `bimcraft-core` must not depend on a UI toolkit, so front ends stay swappable.
- **The UI is thin.** `crates/ui-egui` reads `session.model` and changes it only through `Session::execute`, never by editing
  the model. Logic any front end needs (what a plan shows, what's under the cursor) belongs in the core: the canvas draws
  `render::draw` and picks with `Drawing::pick`. UI behaviour is tested with egui_kittest: clicks at model points
  (`BimApp::screen`), buttons by label, keys (`crates/ui-egui/src/tests.rs`).
- **Only the desktop app reaches the network, and only through three crates.** `crates/update` is the updater: GitHub's
  releases, checked at start unless the user turned it off. `crates/assistant` is the AI chat: the provider the user chose, only
  once they have given a key and sent a message, and what the assistant reads of the open project goes with it. `crates/cowork` is
  Co-Work: only the host or guests the user chose, by a code or an address, never a server, and discovery stays on the LAN. None
  is a dependency of the core, the CLI or the MCP server, no other crate may use `ureq`, and a test reads every manifest. What
  comes from the network is hostile. A `BimApp` starts with `updates: None` and no assistant network, so no test reaches it, and
  Co-Work's tests stay on this machine's address. The checks are in [crates/update/CLAUDE.md](crates/update/CLAUDE.md),
  [crates/assistant/CLAUDE.md](crates/assistant/CLAUDE.md) and [crates/cowork/CLAUDE.md](crates/cowork/CLAUDE.md).
- **Test first.** Write the failing test, watch it fail, then write the code. Drawings and IFC are tested through their output:
  pixels of the PNG, entity references in the STEP file.
- **Keep the agent docs layered.** Follow the [documentation rules below](#keep-the-agent-docs-layered).

## Before you finish

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

After a change, inspect its output using the [result guides](CLAUDE.md#looking-at-the-result) for the affected area.

## Conventions

Millimetres; x east, y north, z up. A project's units (`Model::units`, `units.rs`) change only what's shown and typed:
drawings, schedules and the desktop format lengths with `Units::length` and areas with `Units::area`, and read typed
lengths with `Units::parse`; files, JSON and every command stay in millimetres. A project's language (`Model::language`,
`language.rs`) is what its drawings print and what new names come in: the core passes the English word through
`Language::word`. The desktop's words go through `lang::t`, `lang::tf` and `lang::tc`. Translations live in
`translations/project/*.po` and `translations/ui/*.po`, compiled into the app with English fallback. Mark indirectly
selected English messages with `bimcraft_i18n::msg!` (`ui_msg!` for core-owned interface labels), and run `cargo i18n update`;
see [translations](docs/areas/translations.md). The core's messages stay English, because agents read them.
The selection is the model's, not a view's: opening any view (a plan, a section, the 3D view, a sheet, a schedule) keeps it
(`BimApp::open_sheet`), each view shows it, and a schedule's rows (`schedule::Table::ids`, `elements` in the command's output)
highlight what's selected and pick what they list.
Every view has the right-click menu of `context.rs`: an item is an `Action`, offered by `context_items` and done by
`act`.

## Keep the agent docs layered

Keep this file focused on project-wide rules, checks and conventions. Put feature details in `docs/areas/<area>.md`
and crate-wide details in the crate's `CLAUDE.md`. Add a [module map](CLAUDE.md#module-map) line for each new
module and link its write-up. Move write-ups with their code and keep text that is still true. The `agent_docs` test
in `crates/core` enforces the root `CLAUDE.md`'s 3,000-word limit.
