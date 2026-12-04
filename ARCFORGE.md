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
| Upstream base | [`b709d091b5df83caf2952abfb6ae527c7a20defe`](https://github.com/bitplane/rars/commit/b709d091b5df83caf2952abfb6ae527c7a20defe), the merge of bitplane/rars#1099 |
| Crate version | `0.13.2+arcforge`, so archives ArcForge writes name this build in their producer record |
| ArcForge's record | [docs/reference/rars.md](https://github.com/stokaro/arcforge/blob/main/docs/reference/rars.md) names the pinned commit and describes each modification in detail |

## Policy

- ArcForge keeps its improvements here, including paths upstream removed on
  purpose. The old compression ladder, `CompressionTuning::Rars`, is one:
  upstream made its rar-like levels the only ladder in bc9c9009, and ArcForge
  still uses the old one for its "Smallest" setting.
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
| 7875632d | producer: Name ArcForge's build in the producer record | stokaro/arcforge#401 | ArcForge only |
| 48d09847 | write: Keep rars's own ladder as CompressionTuning::Rars | stokaro/arcforge#399 | ArcForge only; removed upstream in bc9c9009 |
| 2411927a | write: Bring the rar-like levels 3 to 5 close to rar's time | stokaro/arcforge#403 | ArcForge's settings, not offered; the mechanisms they use are upstream (bitplane/rars#1098) |
| 5791bb7a | read_control: Let a cancellation token observe the caller's flag | stokaro/arcforge#83 | not offered |
| 07acbd80 | builder: Write into a file the caller publishes | stokaro/arcforge#83 | not offered |
| db4e39c6 | read: List archives without reading the members between headers | stokaro/arcforge#406 | not offered |
| f4de10be | rar15_40: Write Unicode names in RAR 2.9-4.x archives | stokaro/arcforge#410 | not offered |
| 31d8dae9 | volumes: Refuse a typed volume set out of order before decoding | stokaro/arcforge#441 | not offered |
| f19f41aa | rar15_40: Check RAR 3 recovery volumes before rebuilding from them | stokaro/arcforge#442 | not offered |
| 17138f21 | rar50: Fit a named RAR 7 dictionary to the input | stokaro/arcforge#443 | not offered |
| 1e58f547 | volume_recovery: Check, rebuild and write recovery volumes in stripes | stokaro/arcforge#83 | not offered |
| 399bbf65 | rar50: Fit a body into a volume just past a recovery shard step | stokaro/arcforge#83 | not offered |
| acd0e6c8 | rar50: Give headers the flags RAR gives them | stokaro/arcforge#83 | not offered |
| de24e7e5 | rar50: Write plain checksums behind encrypted headers | stokaro/arcforge#505 | not offered |

Two more commits follow them: the CI workflow for this branch and this file.

The sync onto `b709d091` dropped "rar50: Write quick-open data under header
encryption" (stokaro/arcforge#402), which upstream merged as
bitplane/rars#1096, and cut "Bring the rar-like levels 3 to 5 close to
rar's time" down to its settings, because upstream merged the impatient tree
descent, the joined solid runs and the single-pass token growth as
bitplane/rars#1098. "Give headers the flags RAR gives them" now also builds
the header flag's constant with the `recovery` feature alone, which the
recovery volume's end header needs.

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

3. Resolve conflicts keeping ArcForge's improvements. When upstream now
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

5. Update the base and the commit list in this file, amend the last commit
   with it, and push the branch. A rebase rewrites the branch, so the push
   needs a lease on what you fetched:

   ```sh
   git push --force-with-lease=arcforge:origin/arcforge origin arcforge
   ```

   Check that both workflows start with
   `gh run list -R stokaro/rars --branch arcforge`.

6. In ArcForge, set `rev` of the `rars` dependency in the root `Cargo.toml`
   and in `research/rars-eval/Cargo.toml` to the new head, then:

   ```sh
   cargo update -p rars
   cargo update -p rars --manifest-path research/rars-eval/Cargo.toml
   cargo xtask rars-pin
   ```

   Update `docs/reference/rars.md` (the pinned commit, the upstream base and
   each modification's commit), regenerate the dependency license snapshot
   (`cargo fetch --locked && python3 scripts/update_dependency_licenses.py`,
   then `cargo xtask notices`), and run `cargo xtask check` and the RAR tests
   with `ARCFORGE_UNRAR` set, as ArcForge's `docs/development.md` describes.
