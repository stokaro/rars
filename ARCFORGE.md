# The arcforge branch

This branch is rars as [ArcForge](https://github.com/stokaro/arcforge)
builds it: upstream [bitplane/rars](https://github.com/bitplane/rars)
`master`, with ArcForge's modifications on top as one commit each. ArcForge
takes the `rars` crate from here as a Git dependency pinned to a commit of
this branch, so it can fix what blocks it without waiting for an upstream
release. `master` of this fork follows upstream and carries nothing of
ArcForge's.

| | |
| --- | --- |
| Upstream base | [`eec9cbe18ed7754be1d0550642829040f08f50c8`](https://github.com/bitplane/rars/commit/eec9cbe18ed7754be1d0550642829040f08f50c8), the merge of bitplane/rars#1350, after release 0.13.6 |
| Crate version | `0.13.6+arcforge`, so archives ArcForge writes name this build in their producer record; the package is `arcforge-rars` on crates.io and the library keeps the name `rars` |
| ArcForge's record | [docs/reference/rars.md](https://github.com/stokaro/arcforge/blob/main/docs/reference/rars.md) names the pinned commit and describes each modification in detail |

## Policy

- ArcForge decides what its RAR 5 levels do, in its own code: it hands
  the writer a `Rar50Settings` for every level
  ([`crates/core/src/archive/rar/levels.rs`](https://github.com/stokaro/arcforge/blob/main/crates/core/src/archive/rar/levels.rs)).
  This branch carries no level values. It keeps the mechanisms those
  settings use and upstream lacks, each a knob that no level of the ladder
  turns on, so the ladder compresses as upstream's does.
- When upstream merges a modification, or replaces it with something at
  least as good, the modification is dropped at the next sync. ArcForge's
  version stays only when it is measurably better, and ArcForge's record says
  why.
- Nothing is offered upstream without the ArcForge owner's approval, and a
  path upstream removed on purpose is never offered again.
- Offers go to upstream from the owner's personal fork,
  [denisvmedia/rars](https://github.com/denisvmedia/rars), on a branch
  rebased onto upstream `master`: GitHub lets upstream's maintainers push to
  a pull request's branch only when it comes from a personal fork. This
  organization fork holds this branch and other ArcForge work only.
- Every change to this branch is a normal commit: one per modification,
  with a message that says what changed and why.

## Modifications

In order, on top of the upstream base. The issues are ArcForge's.

| Commit | Change | Issue | Upstream |
| --- | --- | --- | --- |
| 91b90cbc | producer: Name ArcForge's build in the producer record | stokaro/arcforge#401 | ArcForge only |
| a3fcec48 | rar50: Let a caller set a RAR 5 level knob by knob | stokaro/arcforge#629 | not offered |
| f0451d5e | read_control: Let a cancellation token observe the caller's flag | stokaro/arcforge#83 | not offered |
| c3ff2e75 | builder: Write into a file the caller publishes | stokaro/arcforge#83 | not offered |
| 4eda533d | read: List archives without reading the members between headers | stokaro/arcforge#406 | not offered |
| e61b76a6 | rar15_40: Write Unicode names in RAR 2.9-4.x archives | stokaro/arcforge#410 | not offered |
| 73b2a42f | volumes: Refuse a typed volume set out of order before decoding | stokaro/arcforge#441 | not offered |
| 4aa3c908 | rar50: Fit a named RAR 7 dictionary to the input | stokaro/arcforge#443 | not offered |
| 18b0a5a9 | volume_recovery: Check, rebuild and write recovery volumes in stripes | stokaro/arcforge#83 | not offered |
| 89b7937b | rar50: Fit a body into a volume just past a recovery shard step | stokaro/arcforge#83 | not offered |
| 89a27ab6 | rar50: Give headers the flags RAR gives them | stokaro/arcforge#83 | not offered |
| 8f1d4292 | rar50: Write plain checksums behind encrypted headers | stokaro/arcforge#505 | not offered |
| aead0190 | key_cache: Report, stop and share RAR 5 key derivations | stokaro/arcforge#566 | not offered |
| 95dd1e65 | rar50: Let settings name what the filter search and store probe use | stokaro/arcforge#629 | ArcForge only |
| 53e8b519 | codec: Search rows of the newest positions in the short lazy parses | stokaro/arcforge#605 | not offered |
| 93a8ffcd | rar50: Parse lazily over twelve-byte chains | stokaro/arcforge#403 | not offered |
| 6e5a78e0 | rar50: Code binaries and whole members by shortest path at level 3 | stokaro/arcforge#403 | not offered |
| 6cb64f56 | rar50: Let settings leave out matches of two and three bytes | stokaro/arcforge#1004 | not offered |
| 005a6e87 | rar50: Search sparsely filled rows in the greedy parse | stokaro/arcforge#1004 | not offered |
| 39a1ef72 | match_finder: Give up after three nodes without a match at any budget | stokaro/arcforge#403 | not offered |

One was added after the sync was finished, and sits on top of the branch:

| Commit | Change | Issue | Upstream |
| --- | --- | --- | --- |
| 0e7b3b3e | rar50: Price a single pass of the shortest path from a quick parse | stokaro/arcforge#1004 | not offered |

After it comes a move inside `crates/rars-cli/src/cli.rs` that Clippy asks
for since Rust 1.101. CI runs upstream's checks on the stable toolchain. A
sync drops it once upstream has it.

Three more commits belong to the branch: the CI workflow for it, this
file, and "crates: Publish the library as arcforge-rars", which renames the
package for crates.io. A sync puts the last two back at the end, the rename
last of all. Cargo selects a package by that name, so the commands below say
`-p arcforge-rars`.

### Settings and knobs

"Let a caller set a RAR 5 level knob by knob" adds `Rar50Settings`: the
method members record, the largest dictionary the writer fits, whether
`FilterPolicy::Auto` searches for filters, and the parse's knobs.
`Rar50Settings::for_level` gives a level of upstream's ladder, and
`Builder::rar50_settings` or `WriterOptions::with_rar50_settings` hands
settings to the writer for one archive in place of the level. The ladder's
own levels go through the same path, so it does not change what they
write.

The commits after it add these knobs. No level of the ladder changes one
from its default:

| Knob | Default | What it does | Commit |
| --- | --- | --- | --- |
| `with_long_chains` | off | the lazy parse also walks chains keyed on twelve bytes and chooses by what each choice costs in its block | "Parse lazily over twelve-byte chains" |
| `with_whole_member_shortest_path` | `None` | with long chains, a whole member of 2 KiB to 4 MiB, and longer binaries, take the shortest path where samples say it does better | "Code binaries and whole members by shortest path at level 3" |
| `with_short_matches` | on | the parses look for matches of two and three bytes, as upstream's do; off, they take none | "Let settings leave out matches of two and three bytes" |
| `with_seeded_pricing` | off | a shortest path of one pass prices from a quick parse of the block, where it had to guess | "Price a single pass of the shortest path from a quick parse" |
| `with_sparse_rows` | off | the greedy parse of a window of a mebibyte or more searches rows it fills sparsely | "Search sparsely filled rows in the greedy parse" |
| `with_screening` | `None` | names, as `Rar50Screening`, what the filter search and the store probe measure with in place of the ladder's values; `None` follows the ladder | "Let settings name what the filter search and store probe use" |

"Search rows of the newest positions in the short lazy parses" needs no
knob: rows hold the candidates the links they replace would give, in the
same order, so upstream's level 2 writes the same bytes over them. "Give up
after three nodes without a match at any budget" needs none either: it
changes an impatient tree search of more than twelve candidates only, and
the ladder's impatient level searches eight. The test
`no_level_turns_on_a_fork_knob` fails if a sync changes a knob's default for
the ladder.

Two modifications change what every caller writes, on purpose: "Fit a
named RAR 7 dictionary to the input" fits a dictionary the caller names
to the data, as RAR does, and "Give headers the flags RAR gives them"
sets the header flags RAR sets. Without a named dictionary, the ladder's
packed data is upstream's.

Three of upstream's heuristics measure with the ladder's values rather
than with the member's own parse: the filter search judges by byte
statistics up to level 3's candidates, a run's filter search measures
with at most level 4's effort, and the store probe codes a sample with
level 2's lazy parse. `with_screening` names those values, so settings
that name them, as ArcForge's do, write the same whatever the ladder
becomes. `Rar50Screening` is exhaustive: a value added in a sync fails to
compile in ArcForge, which then decides it.

## The sync onto eec9cbe1

This base is 249 commits past `5d04c774`, and upstream reworked the RAR 5
encoder in them. It now searches one tree that every thread shares
(bitplane/rars#1168), splits the deep search over threads (#1169), writes
matches of two and three bytes (#1170), links the hash chains of a whole
wave once at levels 1 and 2 and takes its first prices from a quick walk
(#1280, #1347), chooses and cuts filters as they are written (#1307),
cancels inside a search (#1343) and repairs volume sets from the library
(#1298).

These modifications are gone, or went into others:

| Modification | Replaced by |
| --- | --- |
| rar15_40: Check RAR 3 recovery volumes before rebuilding from them | `247584b6` (#1283) and `791780b4` (#1298): `VolumeRepair` checks them |
| the repair part of "Give headers the flags RAR gives them" | `ce64d52a`; the flags the writer sets stay ArcForge's |
| rar50: Search a member in runs side by side in one job, with its two knobs | `d50cb75e` (#1168) and #1169: one tree for all runs, on every thread |
| match_finder: Copy a stretch's links aside in runs | the same: nothing is set aside |
| rar50: Do not leave a single-pass job alone in the last wave | the same: the runs of a job share the wave's tree, so none waits alone |
| rar50: Let the shortest path price its first pass against a quick parse, with its knob | `26e47ce5` (#1280) at first: two passes are now a quick walk and one pricing. They also do what only repricing needs, which took up to 14% more cycles, so the knob is back for a parse of one pass, as "Price a single pass of the shortest path from a quick parse". Its rule for a descent without a match stays, as "Give up after three nodes without a match at any budget" |
| member_batches: Write the larger member first in the reuse test | `95138658` (#1166) |
| rar50_settings: Check that no level turns on a fork knob | not upstream's; folded into the commits that add the knobs |

Six commits that built up level 3's lazy parse are now two, "Parse lazily
over twelve-byte chains" and "Code binaries and whole members by shortest
path at level 3". "Walk short chains as rows of their newest positions" is
now "Search rows of the newest positions in the short lazy parses", next to
upstream's shared links. Two knobs are new, `with_short_matches` and
`with_sparse_rows`: with upstream's searches ArcForge's levels 1 and 2 took
more time than before on text and x86 code, and these take less. ArcForge's
record has the measurements. `with_seeded_pricing` came back after them, for
level 5.

"Check, rebuild and write recovery volumes in stripes" stays beside
upstream's `VolumeRepair`, which holds a whole set in memory and writes no
recovery volumes.

The golden archives are blessed again for the version. They differ from
upstream's in the producer record, the header flags, the CRCs and recovery
data that cover them, and in volume sets where a volume's end moves by the
nine bytes the version adds.

### Earlier syncs

The branch before this one, on `3cbd367c`, is `62dd0719`; its
[ARCFORGE.md](https://github.com/stokaro/rars/blob/62dd0719afac1d5cbf7a18bc34e8bb6ccbfcdfe2/ARCFORGE.md)
records the syncs onto `b709d091`, `a7e26414` and `3cbd367c`, how the level
values moved to ArcForge (stokaro/arcforge#629), and the measurements that
chose them. A rebase onto `5d04c774` (branch `arcforge-5d04c774-c`) was
finished and not pinned; this one starts from it.

## CI

`.github/workflows/ci.yml` is upstream's and also runs on pushes to this
branch. `.github/workflows/arcforge.yml` runs the library tests natively on
each target ArcForge ships, with the Rust toolchain ArcForge pins: Linux
x86_64 and aarch64, Windows x86_64 and aarch64, macOS x86_64 and aarch64.

## Syncing with upstream

1. Fetch both sides, and tag the current head so the commit ArcForge pins
   stays reachable after the rebase:

   ```sh
   git remote add upstream https://github.com/bitplane/rars.git  # once
   git fetch origin
   git fetch upstream
   git switch arcforge
   git reset --hard origin/arcforge
   git tag "arcforge-$(git rev-parse --short=8 HEAD)"
   git push origin "arcforge-$(git rev-parse --short=8 HEAD)"
   ```

2. Rebase onto the new upstream master:

   ```sh
   git rebase upstream/master
   ```

3. Resolve conflicts keeping ArcForge's improvements. A knob stays off
   for every level of upstream's ladder. When upstream now
   covers a modification as well or better, drop that commit
   (`git rebase --skip` on it) and move its entry to "Retired
   modifications" in ArcForge's record, naming the upstream commit. When a
   test upstream added assumes upstream's behavior where a modification
   changes it on purpose, adapt the test in that modification's commit and
   say so in its message. A test file a modification adds is a module of
   `crates/rars/tests/integration.rs`, which upstream builds as one binary;
   a file left out of it is not compiled.

4. Run the tests:

   ```sh
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
   cargo test --workspace --exclude rars-python --all-features --locked
   cargo test -p rars-python --locked   # needs the Python development headers
   cargo test --workspace --doc --locked
   cargo +1.89.0 check --workspace --lib --bins --locked
   cargo check --locked --manifest-path scripts/reader-consumer/Cargo.toml
   ```

   `--all-features` leaves out rars-python, whose `extension-module`
   feature cannot link a test binary.

5. Update the base and the commit list in this file and fold the change
   into this file's commit, so the rename stays last
   (`git commit --fixup=<this file's commit>`, then
   `git rebase --autosquash upstream/master`). The version, upstream's with
   `+arcforge`, is set in the first commit, whose golden archives are
   blessed again for it. Push the branch. A rebase rewrites the branch, so
   the push needs a lease on what you fetched:

   ```sh
   git push --force-with-lease=arcforge:origin/arcforge origin arcforge
   ```

   Check that both workflows start with
   `gh run list -R stokaro/rars --branch arcforge`.

6. In ArcForge, set `rev` of the `rars` dependency in the root `Cargo.toml`
   and in `research/rars-eval/Cargo.toml` to the new head, then:

   ```sh
   cargo fetch
   cargo update -p arcforge-rars --manifest-path research/rars-eval/Cargo.toml
   cargo xtask rars-pin
   ```

   Update `docs/reference/rars.md` (the pinned commit, the upstream base and
   each modification's commit), regenerate the dependency license snapshot
   (`cargo fetch --locked && python3 scripts/update_dependency_licenses.py`,
   then `cargo xtask notices`), and run `cargo xtask check` and the RAR tests
   with `ARCFORGE_UNRAR` set, as ArcForge's `docs/development.md` describes.
