# Element data, relocation plans, and the 30k workload

## Boundaries

| Layer | What belongs there |
| --- | --- |
| Model | Element identity, geometry inputs, relations and constraints. For example, a wall stores its endpoints, level, type and instance parameter values. |
| Parameters | Typed built-in fields, type defaults, and project-level definitions of custom parameters (type, scope, applicable categories). The instance keeps values; labels, fields and editable controls belong to the desktop UI. |
| Geometry / presentation | Functions such as [wall outline](../crates/core/src/walls.rs) derive shape from domain data. [Drawing](../crates/core/src/render.rs) and [Scene](../crates/core/src/view3d.rs) are derived representations; [egui](../crates/ui-egui) owns widgets. Model graphics settings can persist as project data without holding render objects or widgets. |

Walls, openings, ceilings, columns and components were already data records. Floors and roofs now use [geometry queries](../crates/core/src/element_geometry.rs), stairs and masses use their domain modules, and [view and annotation helpers](../crates/core/src/element_views.rs) consume data without owning it. Room finishes, reference planes, detail lines, repeating details, circuit and schedule records, reinforcement details, project information, and material properties likewise use separate functions. Geometry inputs and material settings still serialize in the existing format; the drawing and scene remain derived. Element retains dispatch and accessors; supporting configuration types and Model/Session retain methods. This is not a workspace-wide ban on Rust impls.

## First slice: element relocation

The planar relocation path (used by move, rotation and mirror commands) now prepares element replacements from an immutable model, and applies the plan through the existing command flow. Existing command validation, rollback, undo and redo still own publication. Preparations do not mutate elements; tag offsets and mirror-specific changes to masses or references remain apply-time work. The snapshot uses a shared Arc, not a deep copy. The planner uses the snapshot's existing spatial cache where needed, and finds hosted openings through the reverse-reference index.

## Concurrent desktop API edits

The desktop bridge now sends audited single-command edits (wall creation, move, modify,
rotate and mirror) to at most two model workers. A worker captures an immutable model
snapshot, runs the existing command and its validation and returns a candidate, the actual
changed element IDs, and a normal undo step. That computation cannot write to the live
document. Interactive edits continue on the window thread while it runs, and read requests
do not wait for the pending model edit. Each API connection receives its result before
sending the next command; independent connections can work at the same time.

A candidate can publish only against the exact snapshot and editing context it was
validated with. This is a short, atomic publication on the model owner thread. There is
no document-wide lock spanning calculation, and no lock acquired for a read-only
transaction. The publisher does not run validation. If another edit landed during
calculation, a worker checks the original write-set GUIDs and revisions, reruns the
command against the newest snapshot (including spatial/empty-neighbour queries), and
compares its predicted effects. Independent edits can both publish; a different write
footprint, changed prior target, or project-wide dependency change produces a conflict.
For plain wall creation the retry uses fresh IDs and compares the new records in
creation order. Newly created records with changed references are conservatively
rejected. Undo leaves earlier unrelated changes in place.

Only the desktop bridge's audited single commands opt into the new path. Atomic scripts,
non-audited commands, standalone CLI/MCP, Co-Work and plugin invocation keep their
existing path. The current algorithm is optimistic, not simultaneous in-place mutation:
parallel workers prepare edits while the single owner serializes the final publication.
The UI latency and memory use with concurrent work on 40,069 elements still need a
normal desktop release benchmark. The old command benchmark below is for relocation,
not the scheduler.


## Verification on Windows

The targeted core suite passed all 16 tests: optimistic edits, relocation, and spatial caches.
This covers competing writes, stale spatial-query results, permission and project guards,
independent creation and parameter changes, and undo that preserves the other edit.
The separate large-model correctness case passed on 40,069 elements in 15 categories.
It used two preparing threads, interleaved an inspection, and verified both independent
moves persisted. This was not a GUI responsiveness or frame-time benchmark.

Reproduce the core verification from the repository root:

```text
cargo test --locked -p bimcraft-core --test speculative_edits --test relocation_snapshot --test spatial_cache
cargo test --locked -p bimcraft-core --test speculative_edits -- --ignored --nocapture
```

## Reproduce the load probe

Run from the root with the desktop idle. Use the same binary profile, fixture and repeat count before and after:

```text
cargo run --locked --release -p bimcraft-core --example performance -- --fixture tower --storeys 4 --repeat 15 --skip "inspect,rooms,plan,scene,sections,ifc,reopen" --report target/performance-snapshot.json
```

Record element count and category counts, validated wall move and undo, and the tail of the raw move samples. This is a core workload, not an end-to-end report of responsiveness. A desktop acceptance run still needs input-to-frame latency while editing and navigating the same large model, both during an idle session and during a background computation, plus memory and correctness under actual conflicting edits.


### Paired results (Windows, 2026-12-05)

Both release binaries used the same four-storey synthetic model: **40,069 elements in 15 categories**. Each variant ran 15 validated moves of a wall hosting a door, with undo after each move.

| Core measurement (ms) | Original f902289 | Snapshot relocation |
| --- | ---: | ---: |
| Wall move, median | 31.13 | 21.01 |
| Wall move, nearest-rank p95 | 33.00 | 28.29 |
| Wall move undo, median | 0.0089 | 0.0092 |

The median fell 32.5% in this run. With just 15 samples, the nearest-rank p95 is the slowest sample, not a stable latency bound. The probe does not measure GUI input-to-frame latency, concurrent edits, or a full-model memory budget.
