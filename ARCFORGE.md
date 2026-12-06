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
| 1aa47128 | rar50: Parse rar-like level 3 lazily over twelve-byte chains | stokaro/arcforge#403 | not offered |
| 38464725 | rar50: Write the rate weight as the fraction it is | stokaro/arcforge#403 | not offered |
| 468cb881 | rar50: Size the long chains' heads by the dictionary | stokaro/arcforge#403 | not offered |
| e79b3982 | rar50: Code one literal before a match deferred two bytes ahead | stokaro/arcforge#403 | not offered |
| 98b9b460 | rar50: Price a short block from its own choices sooner | stokaro/arcforge#403 | not offered |
| 3a363e78 | rar50: Keep level 3's shortest path where the lazy parse does worse | stokaro/arcforge#403 | not offered |
| 16f3ed81 | rar50: Give level 3's shortest path the lookahead it had | stokaro/arcforge#403 | not offered |
| a53a36dd | rar50: Code a solid chain's binaries by level 3's shortest path | stokaro/arcforge#403 | not offered |
| 491abfcc | key_cache: Report, stop and share RAR 5 key derivations | stokaro/arcforge#566 | not offered |
| 6507b524 | rar50: Search a level 5 member in runs side by side in one job | stokaro/arcforge#403 | not offered |
| d55be24a | rar50: Decode RAR5-compat files with RAR 5's tables | stokaro/arcforge#590 | not offered; upstream has the same bug |
| c55ac970 | tests: Parse quick-open records up to the padding, not past trailing zeros | none: the test is upstream's (c2e903cc) | not offered; upstream's test fails the same way |

Two more commits follow 6507b524: the CI workflow for this branch and this
file. d55be24a and c55ac970 come after them, until the next sync moves them
before them.

The sync onto `b709d091` dropped "rar50: Write quick-open data under header
encryption" (stokaro/arcforge#402), which upstream merged as
bitplane/rars#1096, and cut "Bring the rar-like levels 3 to 5 close to
rar's time" down to its settings, because upstream merged the impatient tree
descent, the joined solid runs and the single-pass token growth as
bitplane/rars#1098. "Give headers the flags RAR gives them" now also builds
the header flag's constant with the `recovery` feature alone, which the
recovery volume's end header needs.

The eight rows before the last two are one change to the rar-like level 3, kept as separate
commits so each can be read on its own. Level 3 parses lazily over
twelve-byte chains where that packs smaller or codes faster: members of 2 KiB
and less, machine code up to 128 KiB, text longer than 4 MiB, and in a solid
archive every member up to 4 MiB and text past it. Other members keep
c7674ee3's shortest path with the settings it had, and pack to its bytes:
text from 2 KiB to 4 MiB, where the lazy parse packed up to 3.6% larger, and
machine code past 128 KiB (past 4 MiB in a solid archive, in jobs of their
own), where it took up to 1.9 times as long. The codec decides for a whole
member from its order-0 entropy, the writer for a longer one from four
samples of it, before either codes it. Levels 4 and 5 keep 2411927a's
settings and write the same bytes as before the sync.

### Level 3 on the #403 bench

Against the branch before the sync (c7674ee3, tag `arcforge-c7674ee3`), on 6
CPUs of a shared host, each run started at a load of 5 to 8: medians of 5
runs taken in turn (10 for the binaries), wall and CPU seconds, then bytes.
rar 7.23's figures come from earlier runs on the same machine at a load of 5
to 6.5. `s3` is solid level 3. The tree is the bench's `bin`, `many` and `text` folders, text is its
32 MiB of word text, many is its `many` folder, code is 32 MiB of Rust and
Markdown, and binaries are eight executables and shared libraries of 4.5 to
36 MiB (cargo, rustdoc, libaom, libasan, libcrypto, libpython, librsvg and
libx265).

| Corpus | c7674ee3 | This branch | rar 7.23 |
| --- | --- | --- | --- |
| text m3 | 1.74 / 8.30 / 6,397,840 | 1.09 / 3.80 / 5,744,158 | 0.90 / 3.29 / 5,893,096 |
| text s3 | 2.67 / 10.53 / 6,397,840 | 1.07 / 3.71 / 5,744,158 | 0.95 / 3.34 / 5,893,096 |
| code m3 | 1.36 / 5.83 / 3,802,697 | 1.14 / 3.69 / 3,787,881 | 1.15 / 3.71 / 3,514,792 |
| code s3 | 1.92 / 7.20 / 3,802,697 | 1.17 / 3.63 / 3,787,881 | 1.18 / 3.68 / 3,514,792 |
| tree m3 | 3.34 / 13.23 / 37,678,648 | 2.29 / 8.48 / 37,024,966 | 3.10 / 10.31 / 37,524,082 |
| tree s3 | 4.05 / 14.09 / 37,088,038 | 2.44 / 7.90 / 36,408,979 | 3.40 / 12.53 / 36,922,628 |
| many m3 | 0.45 / 1.20 / 1,062,473 | 0.50 / 1.25 / 1,062,473 | 0.25 / 0.45 / 1,071,649 |
| many s3 | 0.51 / 0.74 / 467,778 | 0.28 / 0.27 / 446,335 | 0.27 / 0.52 / 438,067 |
| binaries m3 | 5.40 / 19.70 / 30,793,217 | 5.24 / 19.41 / 30,793,217 | 3.54 / 12.32 / 28,459,593 |
| binaries s3 | 4.76 / 19.66 / 30,789,018 | 6.07 / 20.74 / 30,789,018 | 4.44 / 16.48 / 28,222,872 |

The binaries, and the many folder at m3, are byte for byte c7674ee3's
archives, coded by the same jobs, so their times differ only by the noise
of the shared host: the binaries took 3.9 to 14.7 seconds a run either way,
and the medians of the per-round ratios to c7674ee3 are 0.98 (m3) and 0.99
(s3) for wall time and 1.00 and 0.98 for CPU time. On an otherwise busy
11-core Mac at six threads, six runs in turn put the eight binaries at
2.45 s for this branch and 2.56 s for de24e7e5, the commit before the lazy
parse, which writes c7674ee3's bytes, at m3, and at 2.11 and 2.10 s solid,
with the same CPU time. The many folder's 1,000 members of
4 KiB, coded in memory on one thread, took 2% longer than with de24e7e5 in
the rars release profile and 1% less in ArcForge's (thin LTO, one codegen
unit): the difference is where the compiler placed code, not the work. The
tree's `bin` folder holds binaries too, so solid it packs 0.8% larger than
with the lazy parse alone and 1.8% smaller than c7674ee3.

Members of one size from 300 bytes to 4 MiB, cut from the word text, the
code and the bench's x86 binary and archived together, pack as small as
with c7674ee3 or smaller at every size. The ones that take the lazy parse,
of 2 KiB and less and machine code up to 128 KiB, pack 0.02% to 1.0%
smaller in 0.39 to 0.92 times the time. At the other sizes the bytes are
c7674ee3's, and the time is within the noise of it.

4,000 members of 300 bytes of the word text, coded in memory on one thread:
0.40 s and 714,711 bytes before, 0.26 s and 711,802 bytes now. The
archives are the same at 1, 2, 3 and 6 threads, and UnRAR 7.23 tests each
of them. At levels 4 and 5, seven pairs taken in turn on the same machine
put this branch within the noise of c7674ee3 on code, text and the tree.

"Report, stop and share RAR 5 key derivations" lets a caller watch a RAR 5
key derivation through the archive's key cache: it reports the iterations
done, stops when the caller cancels, and lets opens of the same archive share
one derivation for the same salt, iteration count and password. A password
that the check value refuses, or that does not decrypt the headers, leaves no
key in the cache, and `KeyCache::forget` drops a password's keys. The format
parse entry points derive through the cache their options give.

"Search a level 5 member in runs side by side in one job" changes how
rar-like level 5 spreads a member longer than 4 MiB over threads. It does
not change what it writes. Before, each thread took a job of the member's
runs and seeded a tree from the dictionary before its first run, which cost
up to a fifth of the member's CPU time. With three threads or more, the
member is now coded in as few jobs as the memory budget allows, and the
threads share each job's tree search. Stretches of up to 128 Ki positions
are searched ahead of the blocks, while the collector takes the stretch
before and the pool prices the blocks before that. Each stretch's descents
are split by hash into two shares a thread, which the threads take as they
finish. The stretch waits for its last share, so with one share a thread, a
thread held up by the job's own collector and pricing, or by another
program, held up the whole stretch. A stretch is split into at most 256
shares, as many as a byte of its owner table can name.

A position goes in where the position a window before it was, and another
thread's descent of the same stretch may still reach that one. So each
stretch first sets aside the links of the positions it overwrites. Its
descents read and write those there, and it puts them back where nothing
went in. The descents therefore find exactly what descents in order would
find, and the archives are byte-identical to c7674ee3's at every thread
count.

On two threads, one shared job took longer than two jobs of their own, so
fewer threads keep a job a run. So does a budget without room for what the
search holds ahead (19 MiB at most): the planner charges a member as
before, and a job that searches side by side is admitted with that charge
on top.

### Level 5 on the #403 bench

Against c7674ee3 on Linux aarch64 (Docker on an 18-CPU Apple silicon
machine shared with other work; each run started below a load of 4, and
the load during the runs was 2.7 to 4.0). The figures are medians of the
per-round ratios of runs taken in turn, 5 rounds: wall time, then CPU time,
as a ratio of this commit to c7674ee3 at m5. "6, pinned" runs six threads
on six CPUs (`taskset -c 0-5`); the other rows can use all 18.

| Threads | text | code | tree | many | bins |
| --- | --- | --- | --- | --- | --- |
| 1 | 0.995 / 0.995 | 0.995 / 0.998 | 0.920 / 0.918 | 1.00 / 1.02 | 0.972 / 0.970 |
| 2 | 0.988 / 0.994 | 1.000 / 1.004 | 1.002 / 0.999 | 1.00 / 0.98 | 1.005 / 1.006 |
| 3 | 0.826 / 0.825 | 0.850 / 0.865 | 0.797 / 0.838 | 0.985 / 1.008 | 0.903 / 0.951 |
| 4 | 0.787 / 0.886 | 0.775 / 0.872 | 0.828 / 0.857 | 0.971 / 1.004 | 0.911 / 0.946 |
| 6 | 0.936 / 0.866 | 0.940 / 0.867 | 0.712 / 0.857 | 0.981 / 0.998 | 0.871 / 0.943 |
| 6, pinned | 0.975 / 0.852 | 0.967 / 0.852 | 0.731 / 0.855 | 0.994 / 1.015 | 0.876 / 0.934 |

The rows for one and two threads were measured before the search was
split into two shares a thread, 3 runs each (on two threads, code and bins
7 runs at a load of about 2). That change does nothing there: the search
runs side by side only from three threads.

An archive of the many folder takes 0.15 to 0.2 s, near the timer's
resolution, so on three threads or more each of its measurements is ten
archives in a row, 7 rounds. Its wall time is 0.97 to 0.99 of c7674ee3's
and its CPU time 1.00 to 1.015, within the run spread (the per-round CPU
ratios range from 0.99 to 1.05). The members are coded whole and never
search side by side, and the commit before the share split measured the
same.

On Linux x86_64 (Docker on a 6-CPU machine shared with other work; each
run started below a load of 2), code at m5, 11 rounds taken in turn. The
figures are the median per-round ratio of this commit's time to
c7674ee3's, with the range over the rounds in parentheses, and then the
median ratio to the level 3 commit before it:

| Threads | wall | CPU | wall, CPU against the commit before |
| --- | --- | --- | --- |
| 4 | 0.755 (0.734 to 0.841) | 0.855 (0.829 to 0.924) | 0.736, 0.840 |
| 5 | 0.858 (0.823 to 0.956) | 0.794 (0.768 to 0.870) | 0.872, 0.801 |
| 6 | 0.905 (0.868 to 1.031) | 0.833 (0.793 to 0.852) | 0.885, 0.802 |

On five threads, c7674ee3's run in the first round exited without writing
an archive (its output was not kept, and its other 32 runs completed), so
the two figures against it are of 10 rounds.

text is the bench's 32 MiB of word text, code 32 MiB of Rust and Markdown,
the tree its `bin`, `many` and `text` folders, many its 1,000 files of
4 KiB, and bins eight Linux x86_64 binaries (98 MiB). 4,000 members of 300
bytes of the word text, coded in memory on six threads, took 0.191 s with
either build.

The archives are identical to c7674ee3's at m5 on 1, 2, 3, 4, 5, 6 and 12
threads, and at m4 and solid m5 on 2 and 6 threads, on all five corpora,
and UnRAR 7.23 tests each of them (Linux x86_64, 6 CPUs).

"Decode RAR5-compat files with RAR 5's tables" reads files whose RAR 7
header carries the RAR5-compat flag (`0x100000` in the compression
information). RAR 7.23 writes such headers when it appends to a solid
archive of RAR 5 coded files with a dictionary over 4 GiB: it gives the
files already there the new dictionary, which only a RAR 7 header can
declare, and keeps their packed data. UnRAR decodes them as RAR 5
(`FCI_RAR5_COMPAT` in `arcread.cpp`), whose tables have 64 distance codes
rather than RAR 7's 80. rars decoded them as RAR 7 and failed on them and
on the solid files after them. The decoders now take
`CompressionInfo::coding_version`, which is checked once a member. Decoding
the RAR 5 and RAR 7 corpora (128 MiB each at m1, m3, m5 and solid m3 and
m5, and 74 MiB of RAR 7 at m1) took the same time as with 74f75a1e: the
median per-round ratios over 11 rounds taken in turn were 0.984 to 1.014
in wall time and 0.982 to 1.005 in CPU time, on Linux aarch64 (Docker on
an 18-CPU Apple silicon machine, load 4.8 to 5.5). On Linux x86_64 under
cachegrind, testing 16 MiB archives of RAR 5 at m1 and m3 and of RAR 7 at
m3 retired 124 to 210 more instructions of 275 to 601 million.

"Parse quick-open records up to the padding, not past trailing zeros"
changes only `quick_open_repeats_every_header_as_finally_written`. The test
stripped every trailing zero byte of the quick-open data as padding, so a
record that ended in zero bytes of its own failed it about once in 150
runs. It now stops only at fewer than 16 zero bytes after the last record,
which is all the encryption padding can be: 300 runs of the test failed 2
times before and none after.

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
