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
| Upstream base | [`5d04c774332232362efa3908977342c1b567536a`](https://github.com/bitplane/rars/commit/5d04c774332232362efa3908977342c1b567536a), the merge of bitplane/rars#1156, after release 0.13.4 |
| Crate version | `0.13.4+arcforge`, so archives ArcForge writes name this build in their producer record; the package is `arcforge-rars` on crates.io and the library keeps the name `rars` |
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
| 6b83ac67 | producer: Name ArcForge's build in the producer record | stokaro/arcforge#401 | ArcForge only |
| 5815a1de | rar50: Let a caller set a RAR 5 level knob by knob | stokaro/arcforge#629 | to be offered from denisvmedia/rars once ArcForge uses it |
| ac18a56a | read_control: Let a cancellation token observe the caller's flag | stokaro/arcforge#83 | not offered |
| e574e611 | builder: Write into a file the caller publishes | stokaro/arcforge#83 | not offered |
| 3e07d179 | read: List archives without reading the members between headers | stokaro/arcforge#406 | not offered |
| 8423fbdd | rar15_40: Write Unicode names in RAR 2.9-4.x archives | stokaro/arcforge#410 | not offered |
| 8b2afc93 | volumes: Refuse a typed volume set out of order before decoding | stokaro/arcforge#441 | not offered |
| b30ca978 | rar15_40: Check RAR 3 recovery volumes before rebuilding from them | stokaro/arcforge#442 | not offered |
| 2a4ac7dd | rar50: Fit a named RAR 7 dictionary to the input | stokaro/arcforge#443 | not offered |
| 3bb9aba7 | volume_recovery: Check, rebuild and write recovery volumes in stripes | stokaro/arcforge#83 | not offered |
| c6641b9b | rar50: Fit a body into a volume just past a recovery shard step | stokaro/arcforge#83 | not offered |
| 987a2e1f | rar50: Give headers the flags RAR gives them | stokaro/arcforge#83 | not offered |
| 0ffe4d53 | rar50: Write plain checksums behind encrypted headers | stokaro/arcforge#505 | not offered |
| 151f916e | rar50: Parse lazily over twelve-byte chains | stokaro/arcforge#403 | not offered |
| 0b4d257f | rar50: Write the rate weight as the fraction it is | stokaro/arcforge#403 | not offered |
| 0352cd75 | rar50: Size the long chains' heads by the dictionary | stokaro/arcforge#403 | not offered |
| 0955e701 | rar50: Code one literal before a match deferred two bytes ahead | stokaro/arcforge#403 | not offered |
| f7435dad | rar50: Price a short block from its own choices sooner | stokaro/arcforge#403 | not offered |
| b30ed03f | rar50: Keep the shortest path where the lazy parse does worse | stokaro/arcforge#403 | not offered |
| c6b52e55 | rar50: Give the whole-member shortest path the lookahead it had | stokaro/arcforge#403 | not offered |
| 1d09d8c8 | rar50: Code a solid chain's binaries by the whole-member shortest path | stokaro/arcforge#403 | not offered |
| ebfdadca | key_cache: Report, stop and share RAR 5 key derivations | stokaro/arcforge#566 | not offered |
| 7c90c7eb | rar50: Search a member in runs side by side in one job | stokaro/arcforge#403 | not offered |
| 99acd024 | rar50: Do not leave a single-pass job alone in the last wave | stokaro/arcforge#403 | not offered |
| e21aa8b4 | match_finder: Copy a stretch's links aside in runs | stokaro/arcforge#403 | not offered |
| ccaad641 | rar50: Let the shortest path price its first pass against a quick parse | stokaro/arcforge#403 | not offered |
| acd2b6a1 | codec: Walk short chains as rows of their newest positions | stokaro/arcforge#605 | not offered |
| 7829c4d4 | member_batches: Write the larger member first in the reuse test | none | not offered |
| b2a4034a | rar50_settings: Check that no level turns on a fork knob | stokaro/arcforge#629 | ArcForge only |
| 6a779b7b | rar50: Let settings name what the filter search and store probe use | stokaro/arcforge#629 | ArcForge only |

Three more commits follow them: the CI workflow for this branch, this
file, and "crates: Publish the library as arcforge-rars", which renames the
package for crates.io and stays the last commit of the branch. Cargo selects
a package by that name, so the commands below say `-p arcforge-rars`.

### Settings and knobs

"Let a caller set a RAR 5 level knob by knob" adds `Rar50Settings`: the
method members record, the largest dictionary the writer fits, whether
`FilterPolicy::Auto` searches for filters, and the parse's knobs.
`Rar50Settings::for_level` gives a level of upstream's ladder, and
`Builder::rar50_settings` or `WriterOptions::with_rar50_settings` hands
settings to the writer for one archive in place of the level. The ladder's
own levels go through the same path, so it does not change what they
write.

The commits after it add these knobs, each off unless a caller turns it
on:

| Knob | What it does | Commits |
| --- | --- | --- |
| `with_long_chains` | the lazy parse also walks chains keyed on twelve bytes and chooses by what each choice costs in its block | "Parse lazily over twelve-byte chains" to "Price a short block from its own choices sooner" |
| `with_whole_member_shortest_path` | with long chains, a whole member of 2 KiB to 4 MiB, and a solid chain's binaries, take the shortest path where samples say it does better | "Keep the shortest path where the lazy parse does worse" to "Code a solid chain's binaries by the whole-member shortest path" |
| `with_side_by_side`, `with_side_by_side_runs` | the shortest path searches a block's positions, or a member's runs in one job, on several threads; the archive is the same at any thread count | "Search a member in runs side by side in one job", "Copy a stretch's links aside in runs" |
| `with_seeded_pricing` | the shortest path prices its first pass against a quick parse of the block's own matches | "Let the shortest path price its first pass against a quick parse" |
| `with_screening` | names, as `Rar50Screening`, what the filter search and the store probe measure with in place of the ladder's values; `None` follows the ladder | "Let settings name what the filter search and store probe use" |

Three changes need no knob, because they change no byte the ladder
writes. "Do not leave a single-pass job alone in the last wave" moves where
a job opens, which never changes what it codes, and applies only to a
shortest path that prices once, which no level of the ladder does. In
"Let the shortest path price its first pass against a quick parse" an
impatient tree descent with no match yet counts a node as a third of its
budget where that is more than four; the ladder's only impatient level
searches eight candidates. "Walk short chains as rows of their newest
positions" finds the same matches as the chains it replaces at level 2.
"Check that no level turns on a fork knob" fails if a sync turns a knob on
for the ladder.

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
becomes. Without it the writer runs upstream's code, so the ladder keeps
following upstream. `Rar50Screening` is exhaustive: a value added in a
sync fails to compile in ArcForge, which then decides it.

### Moving the levels to ArcForge

Before stokaro/arcforge#629 this branch held ArcForge's levels: "Keep rars's
own ladder as CompressionTuning::Rars" (`1f4906a7`), which ArcForge's
"Smallest" used, "Bring the rar-like levels 3 to 5 close to rar's time"
(`b6cde733`) and "Search a level 4 member in runs side by side in one job"
(`aac32495`). They are gone: ArcForge's table sets those values, and the
other commits that named a level now take its settings. ArcForge's levels
write the same bytes as before the move, and the ladder writes upstream's
bytes. Tag `arcforge-a595a5b0` keeps the branch as it was.

### Earlier syncs

The sync onto `5d04c774` (release 0.13.4 and the refactors after it)
dropped no modification: upstream merged none of them and added nothing
that does what one does. Upstream now hands the RAR 5 writer its settings
as one struct, `Coding` (bitplane/rars#1152), and the codec its own,
`BlockCoding`, with one driver for every run of blocks (#1153). It writes
plain and encrypted headers through one path (#1150) and folds the CLI's
create tests into a table (#1138). "Give headers the flags RAR gives them"
now sets the skip-if-unknown flag in that one main and end header path;
"Keep the shortest path where the lazy parse does worse", "Code a solid
chain's binaries by the whole-member shortest path" and "Search a member in
runs side by side in one job" hand the plan they choose to the writer as a
`Coding` of its own; "Fit a named RAR 7 dictionary to the input" lengthens
the 192 KiB row of the CLI's table. The golden archives are blessed again
for the version, and differ from those of `62dd0719` only in the version's
digit and the CRCs that cover it. The rename commit also renames the
package in the workflows, the nextest filters and the scripts: with
`-p rars`, `62dd0719` failed the ArcForge targets workflow on all six
targets and 13 of the 17 CI jobs.

The branch moved onto `3cbd367c`, which only bumps `cmov` to 0.5.4 in
rars's lockfiles (bitplane/rars#1121, GHSA-3rjw-m598-pq24); the code is the
same as on `a7e26414`.

The sync onto `a7e26414` dropped "tests: Parse quick-open records up to the
padding, not past trailing zeros" and "rar50: Decode RAR5-compat files with
RAR 5's tables" (stokaro/arcforge#583), which upstream merged as
bitplane/rars#1117 and bitplane/rars#1116. Upstream deprecated the
per-family parse shorthands in 0.13.3, so "Check RAR 3 recovery volumes
before rebuilding from them" calls `parse_with_options`. "Check, rebuild and
write recovery volumes in stripes" keeps upstream's SIMD
`accumulate_scaled` and makes it visible to the crate. The golden archives
are blessed again in "Name ArcForge's build in the producer record" and
"Give headers the flags RAR gives them". Upstream's test
`a_published_member_hands_its_output_allocation_to_the_next`
(bitplane/rars#1113) failed on both Windows targets, where upstream's CI
runs only the library's blake2s tests, so "Write the larger member first
in the reuse test" follows the other rows.

The sync onto `b709d091` dropped "rar50: Write quick-open data under header
encryption" (stokaro/arcforge#402), which upstream merged as
bitplane/rars#1096, and the mechanisms of "Bring the rar-like levels 3 to 5
close to rar's time", because upstream merged the impatient tree descent,
the joined solid runs and the single-pass token growth as
bitplane/rars#1098. "Give headers the flags RAR gives them" now also builds
the header flag's constant with the `recovery` feature alone, which the
recovery volume's end header needs.

## Measurements of ArcForge's levels

These measurements chose the values ArcForge's levels use, when this
branch still held them. The commits they name are reachable from this
fork's `arcforge-*` tags, the last of them `arcforge-a595a5b0`, and
"rar-like" there means ArcForge's levels.

ArcForge's level 3 parses lazily over twelve-byte chains where that packs
smaller or codes faster: members of 2 KiB and less, machine code up to
128 KiB, text longer than 4 MiB, and in a solid archive every member up to
4 MiB and text past it. Other members keep c7674ee3's shortest path with
the settings it had, and pack to its bytes: text from 2 KiB to 4 MiB, where
the lazy parse packed up to 3.6% larger, and machine code past 128 KiB
(past 4 MiB in a solid archive, in jobs of their own), where it took up to
1.9 times as long. The codec decides for a whole member from its order-0
entropy, the writer for a longer one from four samples of it, before
either codes it.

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

"Do not leave a single-pass job alone in the last wave", "Copy a
stretch's links aside in runs" and "Price level 5's one pass against a
quick parse" make rar-like level 5 smaller and faster, and level 4 faster
on the tree. Levels 3 and 4 write the same bytes as 6507b524.

The writer codes members in waves of one job a thread, and a wave lasts as
long as its longest job. A member whose jobs do not fit the room left in a
wave now waits for the next one where opening it would leave the group's
last wave to one job alone, and that job is at least half a whole one.
Waiting never costs a wave, and the member's jobs then share its window and
seed trees. It applies where the parse prices each block once and does not
search side by side: level 4, level 3's shortest path, and level 5 on two
threads. A short last job ends the group soon even alone: waiting for the
binaries' last 276 KiB on five threads took 3 to 4% longer, so a member
does not wait for one. On the bench the rule applies to the tree at level 4
on two and five threads and at level 5 on two, and to the binaries at
levels 3 and 4 on twelve threads.

A stretch searched side by side copied the tree links it sets aside slot by
slot, on one thread while the others waited: 70 ms of the 1.8 s that level
5 took over the word text on six threads. It now copies them as up to two
runs, in 4 ms.

Level 5 priced each block twice, first at flat prices and then against the
tables the first pass produced. It now prices once, against the tables of a
quick parse of the block's own collected matches, which do not depend on
how the blocks are spread over threads, and spends part of the time saved
on 14 candidates instead of 12. A descent that has no match yet gives up
after three nodes that do not lengthen it, as it did at 12 candidates, so
poorly compressible data costs no more time. builder_tuning's level 5
archives are 1.9% smaller.

### Levels 3 to 5 after these commits

Against 6507b524 on Linux aarch64 (Docker on an 18-CPU Apple silicon
machine shared with other work; each run started below a load of 6): the
medians of the per-round ratios of runs taken in turn, wall time and then
CPU time, with the number of rounds in parentheses. The runs of 7 and 9
rounds also ran a byte copy of 6507b524's binary, whose medians came out at
0.955 to 1.031 of 6507b524's: that is the noise of the host. "6, pinned"
runs six threads on six CPUs (`taskset -c 0-5`); the other rows can use all
18.

At m5 the archives are 3.04% smaller on the text, 0.13% on the code, 0.50%
on the tree, 0.42% on the many folder, 0.12% on the binaries and 0.01% on
the bench's 16 MiB of x86 code (x86):

| Threads | text | code | tree | many | bins | x86 |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 0.856 / 0.858 (5) | 0.809 / 0.806 (5) | 0.867 / 0.866 (5) | 0.703 / 0.703 (5) | 0.826 / 0.825 (5) | 0.882 / 0.886 (5) |
| 2 | 0.969 / 0.922 (5) | 0.877 / 0.847 (5) | 0.952 / 0.898 (9) | 0.742 / 0.726 (5) | 0.865 / 0.862 (5) | 0.950 / 0.916 (5) |
| 3 | 0.943 / 0.960 (7) | 0.868 / 0.862 (7) | 0.932 / 0.936 (7) | 0.785 / 0.727 (7) | 0.837 / 0.867 (7) | |
| 4 | 0.965 / 0.967 (7) | 0.871 / 0.869 (7) | 0.944 / 0.936 (7) | 0.792 / 0.748 (7) | 0.866 / 0.860 (7) | |
| 5 | 0.982 / 0.967 (7) | 0.879 / 0.874 (7) | 0.936 / 0.940 (7) | 0.836 / 0.755 (7) | 0.883 / 0.868 (7) | |
| 6 | 0.952 / 0.968 (7) | 0.873 / 0.880 (7) | 0.932 / 0.937 (7) | 0.797 / 0.750 (7) | 0.882 / 0.873 (7) | |
| 6, pinned | 0.967 / 0.967 (7) | 0.888 / 0.876 (7) | 0.948 / 0.934 (7) | 0.782 / 0.740 (7) | 0.874 / 0.875 (7) | |

The rows for one and two threads, but for the tree on two, are of a build
that differed from this one only in the wave rule for the binaries at
levels 3 and 4 on five threads, which does not reach them. Peak RSS at m5
on three to six threads is 0.93 to 1.00 of 6507b524's, but for the text on
five threads, at 1.10. The same binary's peak RSS varies by 0.96 to 1.08
from run to run.

Levels 3 and 4 write 6507b524's bytes on every corpus at 1 to 6 and 12
threads. Their code is the same but for the wave rule, so where it does not
apply their times are 6507b524's: level 4 at 0.95 to 1.01 of its wall time
and 0.96 to 1.01 of its CPU time, level 3 at 0.97 to 1.03 and 0.98 to 1.01.
Where it applies, level 4 codes the tree in 0.949 / 0.987 of the time on
two threads and 0.874 / 0.957 on five (9 rounds).

On Linux x86_64 (Docker on a 6-CPU machine shared with other work; each run
started below a load of 2), level 5 with the build of the one- and
two-thread rows above took the following, in 2 or 3 rounds before the
host's other work held the runs back:

| Threads | text | code | tree | many | bins |
| --- | --- | --- | --- | --- | --- |
| 1 | 0.802 / 0.804 | 0.791 / 0.791 | 0.826 / 0.824 | | 0.787 / 0.787 |
| 2 | 0.904 / 0.868 | 0.856 / 0.824 | 0.876 / 0.838 | 0.818 / 0.787 | 0.789 / 0.798 |
| 3 | 0.938 / 0.923 | 0.832 / 0.826 | 0.892 / 0.884 | | 0.813 / 0.837 |
| 4 | 0.922 / 0.909 | 0.867 / 0.855 | 0.902 / 0.901 | | 0.860 / 0.852 |
| 5 | 0.974 / 0.947 | 0.849 / 0.839 | 0.853 / 0.849 | | 0.853 / 0.855 |
| 6 | 0.932 / 0.901 | 0.836 / 0.811 | 0.847 / 0.840 | 0.734 / 0.722 | 0.850 / 0.845 |

The archives are the same at m5 on 1, 2, 3, 4, 5, 6 and 12 threads and
at solid m5 on 2 and 6, and are 6507b524's at m3 and m4 on 1 to 6 and 12
threads, on all five corpora, and UnRAR 7.23 tests each of them (Linux
x86_64, 6 CPUs).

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
changes a test only. `quick_open_repeats_every_header_as_finally_written`
took every trailing zero byte of the decrypted quick-open data for padding,
and failed when the last header it repeats ends in a zero byte. It now
stops at fewer than 16 zero bytes after the last record, which is all the
cipher's padding can be.

"Search a level 4 member in runs side by side in one job" and "Walk level
2's chains as rows of their newest positions" bring rar-like levels 2 and
4 on 16 threads under RAR 7.23's CPU time on the #403 bench tree, where
they took 1.77 and 1.33 times as much (stokaro/arcforge#605). Neither
changes what a level writes.

Level 4 coded a member longer than 4 MiB in a job a run, and each job but
the member's first seeded a tree over its dictionary: no seeds on one
thread, four on six and ten on sixteen. From three threads on it now
searches such a member side by side in one job, as level 5 does.

Level 2 did the same work on any number of threads but waited longer for
memory: each of up to sixteen jobs walked hash chains through 4 MiB of
links of its own. It now reads each bucket's eight newest positions from
one 32-byte row, with four more bits of each position's hash in its slot,
and skips a candidate whose bits differ without reading its bytes. A row
holds the chain's first eight candidates in the chain's order, so the
parse finds the same matches. Rows take 4 MiB, the chains 4.5 MiB at
level 2's 1 MiB window, and serve level 2 only.

### Levels 1 to 5 after these commits

The tree against 927def83 on Linux x86_64 in Docker, as medians of runs
taken in turn: wall seconds / CPU seconds / peak RSS in MiB, with RAR 7.23
for comparison. The archives are byte for byte 927def83's, and UnRAR 7.23
tests each of them.

On a Ryzen 7 8840HS with 16 threads, 12 rounds, each run started with
other work on the host below one CPU:

| Level | 927def83 | This branch | RAR 7.23 | Bytes, rars / RAR |
| --- | --- | --- | --- | --- |
| m1 | 0.34 / 2.21 / 128 | 0.34 / 2.18 / 128 | 0.47 / 2.80 / 284 | 40,188,280 / 39,839,936 |
| m2 | 0.95 / 11.36 / 130 | 0.59 / 6.12 / 124 | 0.90 / 6.35 / 314 | 38,442,434 / 38,339,403 |
| m3 | 1.03 / 7.23 / 342 | 1.02 / 7.19 / 342 | 1.21 / 8.64 / 314 | 37,024,966 / 37,532,141 |
| m3 solid | 1.21 / 7.40 / 458 | 1.20 / 7.39 / 454 | 1.38 / 10.64 / 311 | 36,408,979 / 36,930,728 |
| m4 | 2.29 / 26.81 / 529 | 1.73 / 18.29 / 230 | 2.60 / 20.72 / 590 | 36,883,759 / 36,740,161 |
| m5 | 1.93 / 21.02 / 276 | 1.92 / 21.02 / 279 | 3.13 / 26.64 / 590 | 36,491,416 / 36,700,468 |

On a Xeon with 6 CPUs, 10 rounds, each run started with other work on the
host below one and a half CPUs:

| Level | 927def83 | This branch | RAR 7.23 | Bytes, rars / RAR |
| --- | --- | --- | --- | --- |
| m1 | 0.66 / 1.99 / 67 | 0.68 / 2.02 / 67 | 1.04 / 2.46 / 268 | 40,188,280 / 39,839,910 |
| m2 | 2.25 / 8.63 / 60 | 1.40 / 5.01 / 58 | 2.38 / 7.37 / 295 | 38,442,434 / 38,339,403 |
| m3 | 2.29 / 8.21 / 262 | 2.41 / 8.39 / 260 | 3.34 / 10.18 / 295 | 37,024,966 / 37,532,154 |
| m3 solid | 2.32 / 7.58 / 292 | 2.37 / 7.62 / 293 | 3.56 / 12.33 / 291 | 36,408,979 / 36,930,700 |
| m4 | 4.62 / 20.59 / 399 | 4.43 / 18.27 / 209 | 6.71 / 23.73 / 569 | 36,883,759 / 36,740,171 |
| m5 | 5.15 / 21.66 / 262 | 4.96 / 21.00 / 258 | 8.00 / 29.32 / 569 | 36,491,416 / 36,700,467 |

A byte copy of 927def83's binary ran alongside on both machines. Its
medians of per-round ratios to 927def83 came out at 0.97 to 1.06 for wall
time, 0.98 to 1.05 for CPU time and 1.00 to 1.01 for peak RSS, and this
branch's at levels 1, 3 and 5 and solid level 3 at 0.98 to 1.05, 0.97 to
1.02 and 0.99 to 1.01. At level 2 this branch's were 0.62, 0.54 and 0.96
on the Ryzen and 0.63, 0.59 and 0.96 on the Xeon, and at level 4 0.76,
0.68 and 0.43 on the Ryzen and 0.94, 0.90 and 0.54 on the Xeon. On six
threads of the Ryzen, level 4 took 1.00, 0.96 and 0.53 (20 rounds).

CPU time as a multiple of RAR 7.23's, 927def83's and then this branch's,
at each thread count (3 rounds each; level 4 with this branch's first
commit, which is all of it that level 4 reaches):

| Threads | m2, Ryzen | m4, Ryzen | m2, Xeon | m4, Xeon |
| --- | --- | --- | --- | --- |
| 1 | 0.65 to 0.48 | 0.48 to 0.48 | 0.83 to 0.57 | 0.65 to 0.64 |
| 2 | 0.72 to 0.53 | 0.53 to 0.53 | 0.94 to 0.64 | 0.70 to 0.70 |
| 4 | 1.07 to 0.63 | 0.67 to 0.68 | 1.12 to 0.69 | 0.82 to 0.82 |
| 6 | 1.22 to 0.69 | 0.74 to 0.70 | 1.15 to 0.69 | 0.89 to 0.82 |
| 8 | 1.43 to 0.74 | 0.97 to 0.75 |  |  |
| 12 | 1.47 to 0.79 | 1.15 to 0.82 |  |  |
| 16 | 1.79 to 0.96 | 1.28 to 0.88 |  |  |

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
