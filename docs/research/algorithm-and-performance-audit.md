# Algorithmic complexity and performance audit of the Rust kernel

- **Commit:** `81dfdac`, branch `feat/p3-threads`, clean before and after the audit
- **Date:** 2026-12-28
- **Scope:** research and audit only. The audit changed no repository file and ran nothing on the phone. This report was added afterwards.
- **Raw data:** the guest logs and the host measurement programs are not in the repository; they are kept on the development Mac. File names starting with `data/` below refer to that set
- **IDs:** D1, D2, F1 to F12, R0.1 to R4.4 and B0 to B9 are local to this document. They are not the project's step, task and risk IDs in `docs/README.md`

## How to read this report

**Evidence classes**

| Class | Meaning |
|---|---|
| 1 Proven issue | Follows from the code: a complexity bound, an exact operation count, or a defect |
| 2 Measured bottleneck | A measurement shows it dominates or clearly changes a real operation |
| 3 Strongly supported hypothesis | Code and sources agree, but the effect in this kernel is not measured |
| 4 Speculative possibility | Plausible, with neither a measurement nor strong support |

**Measurement environments.** Three are used and their numbers must not be mixed.

| Label | What it is | What it can show |
|---|---|---|
| **HOST** | Kernel crates or copied loops running as a normal program on the Apple M1 | Growth with n, and relative cost on an M1 |
| **HVF** | The kernel in QEMU on the M1's own cores, 1 CPU, 512 MiB | Real instruction timing on an M1 core, with virtual devices |
| **TCG** | The kernel in QEMU's software emulator | Comparison between two builds only |

QEMU's documentation says its instruction counting "should not be confused with cycle accurate emulation" [S1]. **Nothing here was measured on GS101 (Pixel 6 Pro), so every statement about that chip is an inference.**

"Not measured", "unverified" and "unknown" are used literally.

---

## A. Executive summary

The kernel's algorithms are mostly appropriate for its limits (8 CPUs, 512 threads, 256 processes, a 4 MiB heap, 32 MiB of mappings per process). There is no general complexity problem. The audit found a few specific places where work is repeated without need, and two benchmark faults that affect conclusions drawn earlier.

**What is established**

1. **Listing a directory does at least one disk request per entry** (F1, class 1). 1,002 entries took 1,236 requests with 1 KiB blocks, where the directory occupies 16 blocks. Parsing is also quadratic within each block. This is the clearest algorithmic fault in the repository.
2. **File reads fetch the same metadata again on every call** (F2, class 1). Reading 6 MiB in 4 KiB calls took 4,538 requests with 1 KiB blocks and 3,560 with 4 KiB blocks. The data alone needs 1,536.
3. **Context switches became slower during this development cycle** (F3, class 2). `yield_switch` rose 15.5% under HVF between `3ea91de` and HEAD, with no overlap between the two sets of boots. Per-commit runs place most of the step at `17a75fe`, which replaced direct indexing with a binary search. That change also fixed a real leak, so it should not simply be reverted.
4. **Two benchmark results do not measure what they are used for** (D1, D2, class 1). `proc_spawn_exit` and `proc_fault_reap` wait in a loop that sleeps 1 ms. `yield_switch` compares two processes here with two threads of one process on Linux.
5. **The bitmap allocator's worst case is one step per unit, not per 64-unit word, with interrupts masked** (F4, class 1). HOST: 1.61 ms for a full 4 MiB heap with one free unit at the end. Normal cases are fast (12.3 ns).
6. **User memory is copied one byte at a time** (F5, class 1). HOST: 2,113 ns per 4 KiB, against 278 ns for an 8-byte loop.

**What is not established**

- That fixing the user copy would visibly speed up current workloads. On HVF a 4 KiB disk read takes 165.9 µs, so a 2.1 µs copy is about 1% of it. It matters once data is served from memory.
- Any multi-CPU result. All guest measurements used one CPU.
- Any GS101 result.

**Recommended order:** fix the benchmarks (D1, D2), then F1 and F2, then F3, then F5. F4 needs a small, contained change. The page list, locks, timers and virtio queue depth should wait for the phase 0 measurements.

**What should not be done now:** a lock-free frame allocator, on-demand page-table copying in `fork`, removing the page list, or LSE atomics for speed. Section D and the rejected list in section E explain why. LSE was tested and showed no single-CPU gain on the scenarios of interest.

---

## B. Scope and coverage

### Environment

| Item | Value |
|---|---|
| Host | Apple M1, 8 GB, arm64, macOS (Darwin 27.0.0) |
| Compiler | rustc 1.100.1 (20ddd0171, 2026-11-25), cargo 1.100.1 |
| Emulator | QEMU 8.2.0 |
| Kernel target | `aarch64-unknown-none-softfloat`; user programs use `aarch64-unknown-none` |
| Kernel release profile | LTO, 1 codegen unit, overflow checks on, no `opt-level` set (cargo's default, 3) |
| User programs and Linux benchmark | `opt-level = "s"` (`user/Cargo.toml:19`, `tools/linux-bench/Cargo.toml:20`) |
| Dependencies | 30 packages in `Cargo.lock`, all in the workspace |
| Size | 49,890 lines of Rust, including tests and tools |
| Guest runs in this audit | 1 CPU, 512 MiB; 8 to 12 boots per variant; one value per boot; medians |

"Clear" means the ranges of the two sets of boots do not overlap. It is a conservative visual rule, not a hypothesis test.

### Coverage

| Area | Files or components examined | Relevant findings | Coverage | Remaining uncertainty |
|---|---|---|---|---|
| Boot, relocation | `process.rs` loader; parts of kcore boot; boot timing | F10 | Partial | `kernel/main.rs`, kcore `entry` and `psci` only partly read |
| Exceptions, syscalls | `process.rs`, `kcore/user.s`, `user.rs` | F5, F8 | High | Entry assembly not timed on its own |
| Scheduler, switching | `crates/sched`, `kernel/sched.rs`, `kcore/thread.rs`, `tick.rs` | F3, F7, F8 | High | Contention on several CPUs not measured |
| Frame and heap allocators | `mm/bitmap.rs`, `heap.rs`, `kcore/mm.rs` | F4, F11 | High | Fragmentation in real use not measured |
| Address spaces, page tables, TLB | `kcore/mm.rs`, `mm/window.rs`, page-table code | F6, F9 | High | TLB shootdown cost on real multi-core hardware unknown |
| Processes, threads, futexes | `process.rs`, `crates/proctable`, `ulib/sync.rs` | D1, bounded items | High | `crates/proc` only scanned for loops |
| File system, VFS | `crates/fs/ext2`, `crates/vfs`, `files.rs`, `fs.rs` | F1, F2 | High | Only two generated images measured |
| Block I/O, virtio | virtio queue, virtio-blk, `block.rs`, `blockdev` | F12 | High for blk | virtio transports only scanned for loops |
| IOMMU, DMA | `smmu-v3`, `iommu.rs` 200-513, `dma.rs` | Bounded items | Medium | Queue setup and error paths partly read |
| Interrupts, devices | `interrupts.rs`, most of `devices.rs`, `devgraph` | None significant | Medium | gic-v3, pci, gpio, uarts, rtc: loops scanned, not fully read |
| Display, input, console | `display.rs`, `console.rs`, `inputs.rs` | None significant | Medium | virtio-gpu and virtio-input bodies partly read |
| Device tree | `crates/fdt` 180-760 | Bounded, boot only | Medium | Rest of the parser not read |
| Diagnostics | `trace.rs`, `watchdog.rs`, `bench.rs` | None significant | Medium | `fatal.rs`, `selftest.rs`, `shell.rs` not read in full |
| Compiler output | Disassembly of the HEAD kernel | F5, F9, LSE result | High for copy and atomic code | Rest of the binary not reviewed |
| Benchmarks, CI | `benchmarks.md`, `bench-qemu.sh`, `bench.yml`, `benchcore` 1-110, `linux-bench` | D1, D2 | High | Rest of `benchcore` not read |

### Statements in the request that were checked

| Statement | Result |
|---|---|
| QEMU baseline on one CPU against Linux 6.18.71 | Correct (`docs/testing/benchmarks.md:4`, `scripts/bench-qemu.sh`) |
| Median of five boots | **Differs.** The published comparison used 10 boots. The CI workflow defaults to 5 |
| `deny(unsafe_code)` | Correct for `kernel`; driver and logic crates use `forbid`; `unsafe` is confined to `kcore`, `mmio` and named parts of `ulib` |
| Published TCG values | **Not reproducible as absolute numbers.** Published null syscall 1,383 ns and yield 18,678 ns; today's medians for HEAD were about 2,440 ns and 34,900 ns on the same Mac. The cause is unknown. Compare TCG values only within one session |

---

## C. Ranked findings

### C.1 Defects (wrong or misleading, not merely slow)

| ID | Location | Defect | Class |
|---|---|---|---|
| **D1** | `kernel/src/process.rs:1530-1541` | `wait` polls and sleeps 1 ms between looks. Kernel-side process benchmarks measure this interval | 1 |
| **D2** | `tools/linux-bench/src/main.rs:296-309`; `docs/testing/benchmarks.md` table | `yield_switch` runs two processes here and two threads of one process on Linux | 1 |

**Update, 2026-12-28.** D1 and D2 are fixed; results in [`benchmarks.md`](../testing/benchmarks.md), "Corrected comparison". Measured alike, a yield between two processes takes 0.42 (HVF) and 0.40 (TCG) of Linux's time, so the ratios 1.62 and 1.49 below are withdrawn. The text that follows describes the state before the fix.

**D1.** Under HVF, `proc_spawn_exit` is 1.109 ms and `proc_fault_reap` is 1.103 ms. Two different operations take almost the same time because both are close to the 1 ms sleep. The published Linux ratio of 1.49 for the faulting process therefore includes a waiting cost that Linux does not have. Small real changes can be hidden, or enlarged when they cross a polling boundary: under TCG the difference between `3ea91de` and HEAD was +26.3%, and only +5.0% under HVF. *Fix:* block on process exit, as the `wait` syscall already does.

**D2.** A switch between processes also changes the address space. The published ratio of 1.62 compares unequal work, so it neither proves nor disproves that the switch path is slow. *Fix:* measure both cases on both systems. P3.2 made threads available here.

### C.2 Performance findings

| Priority | File and function | Current design | Time complexity | Space complexity | Evidence | Expected impact | Confidence |
|---|---|---|---|---|---|---|---|
| **F1 high** | `kernel/src/files.rs:155` `try_getdents`; `ext2/src/dir.rs:115` `entry_from` | Reloads and reparses the block for every entry | Θ(E·e) parsing, Ω(E) disk requests | O(block) | Class 1, exact counts | Large for directories with many entries | High |
| **F2 high** | `ext2/src/inode.rs:161` `read_data`; `ext2/src/lib.rs:132` `raw_inode`; `files.rs:82` | No metadata kept between calls; 4 KiB pieces | Θ(n/4 KiB) requests, times 1 to 3 | O(1) | Class 1, exact counts | 2.3 to 3.0 times the minimum requests for sequential 4 KiB reads | High |
| **F3 high** | `crates/sched/src/lib.rs:122` `index`; `:331` `schedule` | Sorted vector, several binary searches per switch | O(log T) per lookup | O(T) | Class 2 for the regression; class 3 for how much this change explains | Part of a 72 ns increase | Medium-high |
| **F4 medium-high** | `crates/mm/src/bitmap.rs:107` `search` | Next fit; steps over used units one at a time | Best O(1), worst Θ(N) | N/8 bytes | Class 1, HOST timing | Removes a long interrupt-masked worst case | High |
| **F5 medium-high** | `crates/kcore/src/user.s:83-103` | One byte per iteration | Θ(n) | O(1) | Class 1, HOST timing | 7.6 times faster copy loop on an M1; small end-to-end effect today | High for the loop |
| **F6 medium** | `crates/kcore/src/mm.rs:778-1150` page list | Sorted vector of all mapped pages | Insert O(P); many small maps Θ(P²) | about 40 B per page | Class 1, HOST model | Matters for programs with many small mappings | Medium |
| **F7 medium** | `crates/sched/src/lib.rs:263`, `:286`; `kernel/src/sched.rs:350` | Scans all threads at timer events and switches | Θ(T) | O(1) | Class 1, HOST timing | Small at 8 threads; under 1 µs per scan at 512 on an M1 | High |
| **F8 medium** | `kernel/src/sched.rs:323-347`; `process.rs:713`, `:1491` | Several global locks per switch and per syscall | O(1) uncontended, O(CPUs) waiting | O(1) | Class 3 | Unknown until measured on several CPUs | Medium |
| **F9 medium-low** | `mm.rs:869`, `:1145`; compiler `memset` and `memcpy` | One full barrier per invalidated page; simple loops | Θ(P) barriers; Θ(n) | O(1) | Class 3 (barriers), class 1 (code) | Unknown on GS101 | Medium |
| **F10 low** | `process.rs:482-485` relocations | Lock, search and table walk for each 8 bytes | Θ(R·log P) | O(1) | Class 1 for the bound; time not measured | Program start only | Medium |
| **F11 low** | `bitmap.rs:66` `release` | Tests units one at a time | Θ(count) | O(1) | Class 1, HOST timing | Mostly boot: 141 µs per 512 MiB on an M1 | High |
| **F12 later** | `virtio-blk`, `block.rs` | One request in flight | Θ(n/64 KiB) serial round trips | O(1) | Class 3 | Needs a cache or parallel readers to be useful | Medium |

Symbols: E entries in a directory, e entries per block, T threads (≤ 512), P mapped pages (≤ 8,192), N allocator units, R relocations.

---

### F1. Directory listing rereads the block for every entry

1. **Source.** `kernel/src/files.rs:166-177` calls `next_entry` in a loop. `crates/fs/ext2/src/dir.rs:115-133` starts a new `scan(cookie)` each time.
2. **Behaviour.** `getdents` → `next_entry` → `entry_from` → load the block containing the cookie → parse from the start of the block → return the first entry at or after the cookie. The block is then discarded.
3. **Derivation.** Assume e entries per block and E in total. Finding entry i of a block parses i records, so one block costs e(e+1)/2 = Θ(e²) and the directory Θ((E/e)·e²) = **Θ(E·e)**. Each entry loads at least one block, so there are **at least E requests**. Worst and average cases are the same, because every listing does this. Extra space is one block plus the output buffer. A linear reader needs Θ(E) parsing and E/e requests.
4. **Measured** (exact request counts):

   | Directory | 1 KiB blocks | 4 KiB blocks | Blocks in the directory |
   |---|---|---|---|
   | 12 entries | 12 | 12 | 1 / 1 |
   | 102 entries | 102 | 102 | 2 / 1 |
   | 1,002 entries, 16 KiB | 1,236 | 1,002 | 16 / 4 |

   The extra 234 requests in the 1 KiB case are consistent with indirect-block reads (only 12 blocks are direct).
5. **Bounded by configuration?** Only by directory size. The root image uses 1 KiB blocks (`scripts/make-root-image.sh`), which keeps e small but adds indirect reads.
6. **Sources.** Linux's `ext2_readdir` fetches a page once and emits every entry in it before moving on [S2]. xv6's authors call a linear directory scan "reasonable when directories are only a few disk blocks" [S3, chapter 8]. This finding concerns repeating that scan, not the scan itself.
7. **Hardware.** Each request is a device round trip and an interrupt. This gap does not depend on the CPU.
8. **Alternatives.** (a) A visitor that emits all entries of a loaded block before dropping it. (b) Keep the current block in the open file. (c) A block cache, which removes the disk cost but leaves the quadratic parsing. **Recommended: (a).**
9. **Risks.** The resume cookie must still work when the user's buffer fills in the middle of a block. An error after some entries must still return those entries. A corrupt record length must not cause a loop.
10. **Test.** Count requests with the existing mock disk; assert at most (directory blocks + indirect blocks + a constant). List with every buffer size from one entry up to 4 KiB and compare the results.

### F2. File reads repeat metadata requests

1. **Source.** `inode.rs:161-176` creates `Cursor::default()` for each call. `ext2/src/lib.rs:132-156` reads the group descriptor and inode sector from disk. `files.rs:88-97` limits each piece to `CHUNK` (4 KiB).
2. **Behaviour.** Each piece of a read starts with an empty cursor, so it loads the indirect blocks again. Each path component reads a group descriptor, an inode and directory data.
3. **Derivation.** For a file of n bytes read in c-byte calls, with d ≤ 3 levels of indirection: about (n/c)·(1 + d) requests against (n/c) for data alone. This is **the same Θ(n/c) class with a constant of up to 1 + d**, so Big-O cannot decide it; requests must be counted.
4. **Measured** (6 MiB file):

   | Call size | 1 KiB blocks | 4 KiB blocks | Minimum for data |
   |---|---|---|---|
   | 4 KiB | 4,538 requests, 9.37 MB | 3,560 requests, 14.58 MB | 1,536 |
   | 64 KiB | 331 requests, 6.51 MB | 227 requests, 6.82 MB | 96 |

   Opening `/a/b/c/d/leaf` took 17 requests. The `read` syscall always uses the 4 KiB row, whatever size the program asks for. The 64 KiB row is what the program loader gets.
5. **Bounded?** The indirection depth is at most 3. Every sequential read of a file larger than 12 blocks is affected.
6. **Sources.** The xv6 book gives the buffer cache two jobs: one shared copy of each block, and keeping popular blocks in memory [S3, section 8.2]. Linux keeps path components in RAM, and its documentation says they "exist only for performance" [S4].
7. **Hardware.** HVF: 165.9 µs for a 4 KiB read and 1,084 µs for 1 MiB, which is 16 requests of about 68 µs. Fewer, larger requests cost much less per byte. A comment in the loader records the same effect under TCG: 360 ms with 4 KiB pieces and 42 ms with 64 KiB (`process.rs:77-80`; not repeated here).
8. **Alternatives.** (a) Keep the cursor in the open file. (b) Use larger pieces when the program asks for more than 4 KiB. (c) Cache the group descriptors at mount. (d) A small block cache with a fixed limit. **Recommended: (a) to (c) first, then measure whether (d) is justified**, which follows the project's own "measure, then decide" plan.
9. **Risks.** The file system is read-only today, so cached metadata cannot go stale. When writes arrive this becomes a coherence problem and needs one owner. Larger buffers use more of a 4 MiB heap.
10. **Test.** Count requests: sequential 4 KiB reads of 6 MiB should approach 1,536 plus one request per distinct indirect block. Compare the bytes read with the current reader.

### F3. Context-switch regression

**Update, 2026-12-28.** Fixed: a switch looks each thread up once, takes the thread's context in the same step, and searches for exited threads only when there are some. That last search went through **every** thread after each switch, which this section missed: it made a switch 66% slower beside 200 sleeping threads. Results in [`benchmarks.md`](../testing/benchmarks.md), "F3 (context switch)". The slot table was not needed. The text below describes the state before the fix.

1. **Source.** `crates/sched/src/lib.rs:122-124` (`index`), `:331-380` (`schedule`), `kernel/src/sched.rs:323-347` (`reschedule`).
2. **Behaviour.** Threads are stored as `Vec<(Tid, Thread)>` sorted by id. One switch makes up to about six lookups in `schedule` and one more in `reschedule`.
3. **Derivation.** Before `17a75fe` a lookup was an O(1) index, but slots of dead threads were never reused, so memory and scans grew with **every thread ever created**. Now a lookup is O(log T), and memory and scans depend on **live threads**. T ≤ 512, so at most about 10 comparisons.
4. **Measured.**
   - Alternating boots of `3ea91de` and HEAD, HVF, n = 12 each: **463.4 → 535.4 ns (+15.5%, clear)**. TCG, n = 8 each: +8.2%, clear.
   - Noise reference: `compute_mem`, whose code did not change, moved by +1.6% (HVF). Differences of that size should not be interpreted.
   - Per commit, HVF, n = 10 each: 463.8 (`3a48a43`) → 479.6 (`8097d11`) → **528.0 (`17a75fe`)** → 535.7 (HEAD).
   - HOST, `schedule()` alone, old against new: 10.96 / 20.95 ns at 8 threads, 10.90 / 36.74 at 64, 10.89 / 58.35 at 512.

   At 8 threads the isolated difference is about 10 ns, while the commit added about 48 ns. **The lookup therefore explains only part of the step.** The same commit changed the process-exit hook, and code layout may contribute; the rest is unexplained. Layout effects are real: Mytkowicz et al. saw one benchmark's apparent speedup move between 0.8 and 1.1 from link order alone [S5].
5. **Bounded?** Yes, T ≤ 512. The effect is a constant factor, on a very frequent path.
6. **Sources.** The xv6 book notes that a real system finds free process slots through a free list in constant time rather than by linear search [S3, section 7.10].
7. **Hardware.** Binary search adds unpredictable branches. The relative cost on Cortex-A55 is unknown.
8. **Alternatives.** (a) A slot table with a free list, where the id contains the slot number and a generation. (b) Look up once in `schedule` and pass the position along. (c) Restore the old vector, **rejected: it brings the leak back.** **Recommended: (b) as a small first step, then (a) if it still matters.**
9. **Risks.** Generation reuse must not let an old id address a new thread. Anything that relies on ids being ordered must be checked.
10. **Test.** Model test: random create, exit and lookup compared with a `BTreeMap`, including stale ids. Then benchmark B3.

### F4. Bitmap search examines used units one at a time

**Update, 2026-12-28.** Fixed, with F11: searching and the check for double frees work on whole words. Skipping used runs alone (the option recommended below) made alternating patterns up to twice as slow in a trial, so requests of up to 64 units test all 64 starts of a word at once, and larger ones jump past the last used unit in the way. The policy and the addresses are the same. Results in [`benchmarks.md`](../testing/benchmarks.md), "F4 (searching for free memory)". The text below describes the state before the fix.

1. **Source.** `crates/mm/src/bitmap.rs:107-135`. `first_used` skips words that are entirely free, but `search` continues from `used + 1`.
2. **Behaviour.** Used for frames (4 KiB units) and heap (16-byte granules), under one global lock each, with interrupts masked. Next fit starts at `hint`.
3. **Derivation.** N units, request of k units.
   - Best and typical case: the hint points at free space, O(1 + k/64).
   - Worst case: a used run of length L costs L steps, so the search is **Θ(N)**, not Θ(N/64). Two passes (`:94-95`) do not change the bound.
   - An amortized O(1) claim is **not** justified, because a nearly full bitmap can repeat the worst case.
   - Space: N/8 bytes, no per-block metadata.
4. **Measured** (HOST, median of 31):

   | Case | 32,768 units | 262,144 units (4 MiB heap) | 3,145,728 units (12 GiB of frames) |
   |---|---|---|---|
   | One unit, only the last is free | 201.8 µs | **1.61 ms** | **19.4 ms** |
   | Same, skipping full words | 283 ns | 2.1 µs | 25.2 µs |
   | Two units, alternating pattern, fails | 100.7 µs | 806.5 µs | 9.71 ms |

   Normal allocate and free: 12.3 ns for 1 unit, 299 ns for 256, 4.67 µs for 4,096.
5. **Bounded?** The heap case is bounded by 4 MiB. The frame case grows with RAM; a 512 MiB guest has 131,072 frames. The 12 GiB column is relevant to the Pixel 6 Pro. **How often a long search happens in practice is not measured.**
6. **Sources.** LLFree keeps a counter of free frames per 2 MiB region above its bit fields, so full regions can be skipped [S6, figure 3]. Bonwick's slab allocator makes allocate and free "fast, constant-time operations" for objects of one size [S7, section 3.2].
7. **Hardware.** A scan of 12 GiB of frames reads 384 KiB of bitmap, so it also evicts useful cache lines. The concern is interrupt latency, not throughput.
8. **Alternatives.**

   | Option | Worst search | Cost |
   |---|---|---|
   | Skip used runs by word | Θ(N/64 + runs) | Very small change |
   | Add a free counter per 512 frames | Θ(N/512) for one frame | 2 bytes per 2 MiB, two levels to keep consistent |
   | Buddy allocator for frames | O(log N) | Splitting and merging, internal fragmentation |
   | Size classes for the heap | O(1) for common sizes | More memory held per class |

   **Recommended: the first option now.** Alternating patterns stay linear in runs, so it does not solve fragmentation. Others only if B4 shows a need.
9. **Risks.** Alignment, the last partial word and shift by 64 are the classic errors. Keep the metadata outside the heap: that is what detects double frees today.
10. **Test.** Differential test against the current allocator with random operations. Results must be identical, including addresses, because the policy does not change.

### F5. User copies move one byte per iteration

**Update, 2026-12-28.** Fixed with option (a): 8 bytes at a time once the user address is a multiple of 8, so that no load or store crosses a page and the count of bytes left stays exact. 7 times faster at 4 KiB inside the kernel (HVF). Results in [`benchmarks.md`](../testing/benchmarks.md), "F5 (copies to and from programs)". The text below describes the state before the fix.

1. **Source.** `crates/kcore/src/user.s:83-103`: `ldtrb`, `strb`, `add`, `subs`, `b.ne`.
2. **Behaviour.** All file reads, console writes, path strings, spawn arguments and event records pass through these loops.
3. **Derivation.** Five instructions per byte, Θ(n) time and O(1) space. An 8-byte loop is also Θ(n) with one eighth of the iterations. **Big-O cannot separate them; instruction count and throughput do.**
4. **Measured** (HOST, same loops at EL0 on an M1):

   | Bytes | Current | 8-byte `ldtr` loop |
   |---|---|---|
   | 16 | 11.3 ns | 2.0 ns |
   | 256 | 146.7 ns | 19.4 ns |
   | 4,096 | 2,113 ns | 278 ns |
   | 65,536 | 33,590 ns | 4,208 ns |

5. **Bounded?** `read` and `write` are capped at 64 KiB per call (`CALL_MAX`).
6. **Sources, and a disagreement.**
   - Linux uses unprivileged `ldtr` and `ldtrb` in the same role, and computes the bytes not copied from pointer positions after a fault [S8].
   - A proposed patch to pair those loads reported 11.15 → 17.52 bytes/ns on a Neoverse V2 for random sizes. The reviewer, Robin Murphy, answered that "even a 100% improvement here may only equate to 0.1% on an overall workload" [S9]. The author reported about 0.4% of CPU cycles spent in these functions in their workloads [S10]. It was not merged as of the last message read (2026-01-13).
   - Both views fit here: this gap is larger, because Linux already copies words, but the workload effect must still be measured.
   - Arm's Cortex-A78C guide lists `LDTR` and `LDTRB` with the same latency (4) and throughput (3 per cycle), so a wider load costs no more there [S11, load table]. **A78C is a related core, not one of GS101's.** The A76, X1 and A55 guides could not be opened.
7. **Hardware.** The in-order A55 may show a different ratio; not measured.
8. **Alternatives.** (a) 8-byte main loop with byte head and tail. (b) Two registers per iteration. (c) FP/SIMD pairs, **rejected: the kernel target has no FP/SIMD and user state would have to be saved.** (d) Plain loads with PAN switched off, **rejected: it weakens protection for speed.** **Recommended: (a).**
9. **Risks.** The fix-up is entered in the middle of a word, so the count in `x2` must stay conservative. Both public callers only check for zero (`user.rs:82-93`), which makes this easier. User addresses can be misaligned: decide between aligning first and relying on unaligned access to Normal memory. This edits `kcore`, where `unsafe` is already allowed; no new exception is needed.
10. **Test.** All 8 × 8 alignments, lengths 0 to 64 and around page size, and a fault at every byte position near a page end. No byte beyond the reported count may be claimed as copied. PAN must still trap ordinary access.

### F6. The page list is a sorted vector

1. **Source.** `crates/kcore/src/mm.rs:778-813` (types), `:962-1011` (insert), `:1129-1150` (`take_out`), `:1210-1258` (`share`).
2. **Behaviour.** Each mapped page has a 24-byte entry and a 16-byte heap block holding its count and address. Insertion moves all later entries.
3. **Derivation.** Search O(log P). Insertion moves up to P entries, so P one-page maps, each below the last, move P(P−1)/2 = **Θ(P²)** entries. `fork` is Θ(P) with table walks from the root. Space is about 40·P bytes: at P = 8,192 that is 320 KiB, or 8% of the heap, before vector growth.
4. **Measured** (HOST model of the vector only): 1,024 maps 330 µs; 2,048 1.24 ms; 4,096 4.79 ms; 8,192 **22.4 ms and 33,689,600 entries moved**. That averages 2.7 µs per map at the limit.
5. **Bounded?** Yes: `MAP_LIMIT` is 32 MiB, so P ≤ 8,192. Raising that limit is what would make this urgent.
6. **Sources.** CortenMM removes the separate software index and keeps per-entry metadata beside each page-table page [S12, page 5 of the PDF]. Its authors report memory overhead similar to Linux and a theoretical maximum within 2% [S12, section 6.5]. Their 1.2× to 26× application results come from a 384-core AMD machine in a VM, against Linux, and **do not transfer to this kernel**.
7. **Hardware.** `memmove` of a contiguous vector is cache-friendly, which is why the quadratic term is tolerable at this size.
8. **Alternatives.** (a) Keep it and measure. (b) Ranges instead of pages: O(log V) for V ranges, but copy-on-write still needs per-page state. (c) Reference counts per frame, with page tables as the only index: O(1) per page and no list, but a large change to a safety-critical part. **Recommended: (a) now; study (c) before `MAP_LIMIT` is raised.**
9. **Risks.** This list decides when frames are freed. An error is a use-after-free across processes.
10. **Test.** The current address-space tests plus a random map, unmap, fork and write sequence that ends with every frame returned.

### F7. Thread scans at timer events and switches

1. **Source.** `crates/sched/src/lib.rs:263-274` (`wake_sleepers`), `:286-294` (`next_wake`); `kernel/src/sched.rs:350-371` (`reap_exited`).
2. **Behaviour.** Timer interrupts and idle entry look at all threads for deadlines. Every switch looks at all threads for exited ones.
3. **Derivation.** Θ(T) each, under the global scheduler lock with interrupts masked. `wake_sleepers` also does an O(log T) lookup for each thread it wakes. No extra space.
4. **Measured** (HOST, 8 / 64 / 512 threads): `next_wake` 17.7 / 84.1 / 777 ns; `wake_due` with nothing due 22.6 / 84.2 / 444 ns; exited scan 8.7 / 35.3 / 285 ns. An ordered set: 1.2 / 1.3 / 2.6 ns to read the first entry, but 18.6 / 87.2 / 211 ns to insert and remove.
5. **Bounded?** Yes, T ≤ 512. **At 8 threads the scan is as good as the ordered set.**
6. **Sources.** Varghese and Lauck state the trade-off: simple schemes cost O(n) to start or maintain a timer, trees O(log n), wheels O(1) within their range [S13]. Linux's hrtimers use a red-black tree only for time ordering [S14].
7. **Hardware.** Eight CPUs scanning under one lock would multiply the masked time; not measured.
8. **Alternatives.** A list of exited threads makes reaping O(1 + exited) and is simple. A per-CPU ordered set of deadlines gives O(log T) changes and O(1) reads. A timing wheel is **not** justified for 512 threads. **Recommended: the exited list; deadlines only if B5 shows a need.**
9. **Risks.** An ordered set must be updated on wake, kill and timeout. A stale entry loses or repeats a wake-up. Allocation is not allowed in the interrupt path.
10. **Test.** Model test of sleep, wake, kill and expiry against the current scan.

### F8. Global locks per switch and per syscall

1. **Source.** `kernel/src/sched.rs:323-347`, `kcore/src/thread.rs:205-260`, `process.rs:713-716` (`me`), `:1491-1495` (`before_user_return`), `kcore/src/sync.rs:107-264`.
2. **Behaviour.** By reading the code: one switch takes the scheduler lock three times, plus the locks for state, contexts, current and last threads. A `getpid` takes about five global locks: identity on entry, then identity and process table again on return.
3. **Derivation.** O(1) without contention. With W waiters a FIFO ticket lock makes the last one wait for W critical sections, and each hand-over makes every waiter reread the line.
4. **Measured.** Uncontended only: 93.5 ns for a complete null syscall and 536.7 ns for a yield (HVF). **Contended cost is not measured.**
5. **Bounded?** At most 8 CPUs.
6. **Sources, and a disagreement.** Boyd-Wickizer et al. show ticket locks collapsing on a 48-core x86 machine even for very short critical sections, because hand-over cost grows with the number of waiters [S15, sections 2 and 3]. MCS locks need O(1) remote references per acquisition [S16]. LibASL shows that FIFO locks, **including MCS**, lose throughput when slow cores join, on an Apple M1 with 4 big and 4 little cores [S17, figure 1]. **For a phone the second result matters more: replacing the ticket lock with MCS would not remove the slow-core problem.** Taking fewer locks helps in both cases.
7. **Hardware.** GS101 has 2 Cortex-X1, 2 A76 and 4 A55 cores [S18]. Linux's device tree gives them relative capacities of 1024, 620 and 250 per MHz [S19]. An A55 holding the scheduler lock delays an X1.
8. **Alternatives.** (a) A cached identity for the running thread and one atomic "must leave" flag. (b) Combine the three scheduler lock sections in `reschedule`. (c) Per-CPU scheduler locks. (d) MCS or an asymmetry-aware lock. **Recommended: (a) and (b) after measurement; (c) with load balancing; (d) only with evidence of contention.**
9. **Risks.** The "must leave" flag has a race with the return to user mode. The current rule (set the flag, then send an interrupt) must be kept and documented as a memory-ordering argument.
10. **Test.** Kill a process while its threads are in every syscall state on 2 to 8 CPUs. Lock counters from B6 before and after.

### F9 to F12, shorter form

**Update, 2026-12-28.** F11 is fixed with F4. For F12, requests now carry up to 256 KiB, which halves the time to read 1 MiB; there is still one in flight. Results in [`benchmarks.md`](../testing/benchmarks.md), "Reading 1 MiB". The table below describes the state before.

| Item | F9 barriers and memory loops | F10 relocations | F11 release | F12 block queue depth |
|---|---|---|---|---|
| **Source** | `mm.rs:869-875`, `:1145-1147`; `:213-221`; compiler-provided functions | `process.rs:482-485` | `bitmap.rs:66-74` | virtio-blk (queue 16, 64 KiB per request) |
| **Behaviour** | Each page: `dsb ishst; tlbi; dsb ish; isb`. `memset` stores 8 bytes per step. Misaligned `memcpy` builds each word from 8 byte loads | Each 8-byte relocation takes the lock, searches the list and walks the tables | Tests every unit before clearing the range by word | Submits one request and waits |
| **Derivation** | Batch of 16 pages: 16 full waits, where 1 is enough. Same Θ(P) invalidations | Θ(R·log P); grouping by page gives Θ(R + pages·log P) | Θ(count) against Θ(count/64) | Same Θ(n) transfer; latency is requests × round trip |
| **Measured** | HOST, 4 KiB: zero 279 ns, `stp` loop 68 ns, `dc zva` 84 ns; copy 279 ns aligned, 941 ns misaligned. Barrier cost not measured | Not measured | HOST: 131,072 units 141 µs; 3,145,728 units 3.39 ms | HVF: 1 MiB in 1,084 µs, 16 serial requests |
| **Bounded?** | Yes, batches of 16 | Yes, by image size | Boot and large frees | Yes |
| **Sources** | Linux issues `dsb(ishst)`, loops over TLBI, then one `dsb(ish)` [S20]. Arm's A78C guide recommends `DC ZVA` for zeroing [S11, section 4.4]. Upstream Rust reads a misaligned source through byte arrays or with shifts, depending on a build option [S21] | None needed; follows from the code | None needed | The virtio specification allows several outstanding requests, completed in any order (read through a summary; section numbers not checked) [S22] |
| **Alternative** | One barrier pair per batch, as `kstack::remove` already does; `dc zva` or `stp` for page zeroing | Group relocations by page | Test with word masks | Several requests in flight, with an id per request |
| **Risks** | Frames must not be freed before the final `dsb ish`. `DC ZVA` needs its block size read from the CPU and must not run with the MMU off | A relocation may cross a page boundary | Partial words | Completion order, buffer lifetime, driver restart |
| **Test** | Unmap while other CPUs read; no access may succeed after return | Compare loaded images byte by byte | Differential test | Random completion order in the mock device |

On this M1, `stp` was faster than `dc zva` (68 against 84 ns), while Arm recommends `DC ZVA` for the A78C. The choice must be made on GS101.

The cause of the byte loads in `memcpy` is probably Rust's "unaligned" source path compiled for a target that forbids unaligned access. **Unverified:** the toolchain's own source was not installed, so only the upstream version was read.

### C.3 Examined and accepted: bounded, no change recommended

| Location | Complexity | Why it is acceptable |
|---|---|---|
| Process table scans (`begin`, `collect`, `next_wake`) | Θ(P·M) or Θ(P) | At most 256 entries and 64 members |
| Futex wake | Θ(count·M) | At most 64 × 64, one process |
| `alloc_asid` | Θ(255) | Once per process |
| Sleeping-lock queue | O(waiters) | Few waiters |
| SMMU page table in `BTreeMap` | Θ(pages·log tables) | Large unmaps already use one ASID invalidation |
| Device-tree phandle search | Θ(size of the tree) | Boot only |
| Device graph (Kahn's algorithm) | O(V + E) plus sorting | Boot only |
| Input queue, trace ring | O(1) | Fixed size |
| Watchdog | Θ(CPUs) per tick | At most 8 |

**Sound designs worth keeping:** virtqueue free list with O(1) allocation; allocator metadata outside the heap, which detects double frees; zeroing pages without holding the lock; bounded batches of 16; tickless idle; the uncontended user mutex, which makes no syscall; the loader's 64 KiB buffer; and `17a75fe`'s leak fix, despite its cost.

---

## D. Current design against alternatives

### F1 and F2. File system reads

| Dimension | Current implementation | Proposed alternative | Evidence and reasoning |
|---|---|---|---|
| Algorithmic time | Listing Θ(E·e); read Θ(n/c) with factor up to 4 | Listing Θ(E); same Θ(n/c) with factor near 1 | Derivations in F1 and F2 |
| Memory complexity | O(1) per call | O(1) per open file, about one block per indirection level | Cursor moves from the call to the file |
| Practical performance | 1,236 requests for 1,002 entries | About 17 for the same directory (16 data, 1 indirect), derived | Counts measured; result after the change **not measured** |
| Worst case | Grows with entries | Grows with blocks | |
| Allocation and footprint | Small, repeated | A few KiB per open file, from a 4 MiB heap | Needs a limit on open files |
| Correctness and safety | Simple, no state | State must be dropped on seek or error | Read-only file system, so no stale data today |
| Hardware suitability | Poor for any storage | Good for any storage | Fewer round trips |
| Implementation complexity | Lowest | Low, all in safe crates | No `unsafe` |
| Testing | Existing mock disk | Same, plus request counts | |

### F3. Thread table

| Dimension | Current implementation | Proposed alternative | Evidence and reasoning |
|---|---|---|---|
| Algorithmic time | O(log T) lookup, O(T) insertion | O(1) lookup and insertion | T ≤ 512 |
| Memory complexity | O(live threads) | O(highest number of live threads) | Neither has the old leak |
| Practical performance | 20.95 / 36.74 / 58.35 ns (8 / 64 / 512) | The old indexed version was about 11 ns at all sizes | HOST; a slot table was **not built or measured** |
| Worst case | About 10 comparisons per lookup | One index and one generation check | |
| Allocation and footprint | One vector | One vector and a free list | Similar |
| Correctness and safety | Ids never reused | Generation must prevent stale ids | Main risk |
| Hardware suitability | Unpredictable branches | One load and one predictable compare | Reasoned, not measured on GS101 |
| Implementation complexity | Low | Medium | The id format becomes meaningful |
| Testing | Existing | Model test with stale ids | |

### F4. Allocator search

| Dimension | Current implementation | Proposed alternative | Evidence and reasoning |
|---|---|---|---|
| Algorithmic time | O(1) to Θ(N) | O(1) to Θ(N/64 + runs) | Derivation in F4 |
| Memory complexity | N/8 bytes | Same | |
| Practical performance | 1.61 ms worst for the heap | 2.1 µs in the same case | HOST, both measured |
| Worst case | Nearly full bitmap | Many short alternating runs, still linear in runs | Not a fragmentation fix |
| Allocation and footprint | None | None | |
| Correctness and safety | Detects double free | Unchanged | Same policy and same addresses |
| Hardware suitability | Long masked section on slow cores | Short | A55 not measured |
| Implementation complexity | Low | Low, a few lines of safe code | |
| Testing | Existing | Differential test | |

### F5. User copy

| Dimension | Current implementation | Proposed alternative | Evidence and reasoning |
|---|---|---|---|
| Algorithmic time | Θ(n) | Θ(n) | Equal, so Big-O cannot decide |
| Memory complexity | O(1) | O(1) | |
| Practical performance | 2,113 ns per 4 KiB | 278 ns per 4 KiB | HOST only |
| Worst case | Same rate at any alignment | Misaligned addresses need care | Misaligned rate of a new loop not measured |
| Allocation and footprint | 10 instructions | About 30 to 40, estimated | Negligible |
| Correctness and safety | Exact count, trivial | Count must stay conservative | Fault tests required |
| Hardware suitability | Poor on wide cores | Good; equal `LDTR` and `LDTRB` cost on A78C [S11] | GS101 cores not verified |
| Implementation complexity | Minimal | Moderate assembly inside `kcore` | PAN stays on |
| Testing | Existing fault tests | Alignment and fault matrix | |

### F6. Page list: no defensible replacement yet

| Dimension | Current implementation | Page tables with frame counts | Evidence and reasoning |
|---|---|---|---|
| Algorithmic time | Insert O(P) | O(1) per page | |
| Memory complexity | About 40 B per mapped page | A few bytes per physical frame, used or not | At 12 GiB, even 4 B per frame is 12 MiB |
| Practical performance | 22.4 ms for 8,192 small maps | Not measured | HOST model |
| Worst case | Θ(P²) for a sequence of maps | Θ(P) | |
| Correctness and safety | Ownership held by Rust types | Ownership held by manual counts, more `unsafe` reasoning | **Main argument against changing now** |
| Hardware suitability | Good at P ≤ 8,192 | Better for large memory | CortenMM supports the idea [S12] at a very different scale |
| Implementation complexity | Exists | High | |
| Testing | Exists | New invariants and concurrency tests | |

**Conclusion:** keep the current design until `MAP_LIMIT` is raised or a program shows the cost.

---

## E. Roadmap

Current development is frozen. This is a proposal, not a start.

### Phase 0. Trustworthy measurements

| ID | Priority | Files | Problem | Approach | Complexity now → after | Evidence | Depends on |
|---|---|---|---|---|---|---|---|
| R0.1 | 1 | `kernel/src/process.rs` | 1 ms polling (D1) | Block until exit, with a timeout | O(t / 1 ms) wake-ups → O(1) | D1 | none |
| R0.2 | 1 | `kernel/src/bench.rs`, `tools/linux-bench` | Unequal switch comparison (D2) | Add process and thread variants on both systems | none | D2 | none |
| R0.3 | 2 | `kernel/src/bench.rs` | No file, directory, map or fork scenario | Add B1, B2 and B7 | none | F1, F2, F6 | R0.1 |
| R0.4 | 2 | `kcore/src/sync.rs`, `bench.rs` | Lock contention unknown | Optional counters, 1 to 8 CPUs | none | F8 | none |

### Phase 1. High-confidence, contained

| ID | Priority | Files | Problem | Approach | Complexity now → after | Evidence | Depends on |
|---|---|---|---|---|---|---|---|
| R1.1 | 1 | `ext2/src/dir.rs`, `vfs`, `files.rs` | F1 | Emit all entries of a loaded block | Θ(E·e) → Θ(E); E → E/e requests | Counts | none |
| R1.2 | 1 | `ext2/src/inode.rs`, `ext2/src/lib.rs`, `files.rs` | F2 | Keep the cursor; larger pieces; cached descriptors | Factor up to 4 → near 1 | Counts | none |
| R1.3 | 2 | `mm/src/bitmap.rs` | F4, F11 | Skip and test by word | Θ(N) → Θ(N/64 + runs) | HOST | none |
| R1.4 | 2 | `kcore/src/user.s` | F5 | 8-byte loop | Θ(n) → Θ(n), about 1/8 of the iterations | HOST | R0.3 for the end-to-end effect |

### Phase 2. Data structures

| ID | Priority | Files | Problem | Approach | Complexity now → after | Evidence | Depends on |
|---|---|---|---|---|---|---|---|
| R2.1 | 2 | `crates/sched/src/lib.rs` | F3 | One lookup per switch, then a slot table | O(log T) → O(1) | HVF, HOST | R0.2 |
| R2.2 | 3 | `kernel/src/sched.rs` | F7 | List of exited threads | Θ(T) → O(1 + exited) | HOST | R2.1 |
| R2.3 | 3 | `process.rs`, `sched.rs` | F8 | Cached identity, one flag, fewer lock sections | about 5 → 0 or 1 lock per simple syscall | Code | R0.4 |
| R2.4 | 4 | `ext2`, `block.rs` | Repeated reads of the same block | Small fixed-size block cache | Repeat reads: 1 request → 0 | [S3] | R1.1, R1.2, B1 |

### Phase 3. Architecture and compiler

| ID | Priority | Files | Problem | Approach | Complexity now → after | Evidence | Depends on |
|---|---|---|---|---|---|---|---|
| R3.1 | 3 | `kcore/src/mm.rs` | F9 | One barrier per batch | P → P/16 waits | [S20] | B8 |
| R3.2 | 3 | `kcore` memory functions | F9 | Own `memset` and `memcpy`, chosen on GS101 | Θ(n), smaller constant | HOST, [S11] | GS101 boot |
| R3.3 | 4 | `process.rs` | F10 | Relocations grouped by page | Θ(R·log P) → Θ(R + pages·log P) | Code | R0.1 |

### Phase 4. Research

| ID | Topic | Start when |
|---|---|---|
| R4.1 | Page tables as the only index [S12] | `MAP_LIMIT` must grow |
| R4.2 | Per-CPU scheduler locks and load balancing | R0.4 shows contention, or threads may migrate |
| R4.3 | Asymmetry-aware locking [S17] and energy-aware placement [S23] | The kernel runs on GS101 |
| R4.4 | Several block requests in flight (F12) | There is a cache with read-ahead, or parallel readers |

### Benefits, risks and decisions for each item

| ID | Benefit | Main risk | Tests | Benchmark | Accept when | Reject when |
|---|---|---|---|---|---|---|
| R0.1 | Real process times | Missed exit wake-up | Exit before, during and after wait | B0 | Spawn time no longer sits at 1 ms | Any lost wake-up |
| R0.2 | A fair comparison | Different meaning of yield | Switch counts equal | B3 | Both variants on both systems | Counts differ |
| R0.3, R0.4 | Evidence for later work | Counters change timing | Off by default | B1, B2, B6, B7 | No change when off | Measurable cost when off |
| R1.1 | Far fewer requests | Resume in the middle of a block | F1 list | B1 | ≤ blocks + indirect + constant | Entry lost or repeated |
| R1.2 | Fewer requests | More heap use | F2 list | B2 | ≤ 1.05 × minimum | Heap use without a limit |
| R1.3 | Short masked sections | Word edges | Differential | B4 | Same addresses, better worst case | Normal case slower beyond noise |
| R1.4 | Faster copies | Wrong fault count | F5 matrix | B9 | Clear gain, all fault tests pass | Any PAN or count failure |
| R2.1 | Recovers part of F3 | Stale ids | Model test | B3 | Clear reduction | Within noise |
| R2.2 | Shorter switches | Thread never freed | Create and exit loop | B5 | No leak, no slowdown at 8 threads | Leak |
| R2.3 | Less lock traffic | Kill race | F8 test | B6 | Fewer locks, race argument reviewed | No measured benefit |
| R2.4 | Fast repeated reads | Memory use, later coherence | Eviction, errors | B1, B2 | Benefit with a fixed limit | R1.1 and R1.2 are enough |
| R3.1 | Fewer waits | Early free of a frame | Multi-CPU unmap | B8 | Correct on several CPUs, clear gain | No gain on real cores |
| R3.2 | Faster zeroing | Wrong use before the MMU is on | Alignment, size | B9 | Clear gain on GS101 | Mixed result between core types |
| R3.3 | Faster program start | Page-crossing relocation | Image comparison | B0 | Clear gain | Within noise |

### Considered and rejected for now

| Idea | Why not |
|---|---|
| LSE atomics for speed | Tested: HEAD against HEAD with `+lse`. HVF, n = 12: yield −0.6%, null syscall −0.1%, both overlapping. One scenario, `syscall_clock`, was 1.3% lower with no overlap, which is within the noise seen in unchanged code. TCG, n = 8: no scenario of interest differed. It would also remove support for older cores. Contended use was not tested |
| Lock-free frame allocator (LLFree) | Its results concern concurrent allocation, shown for up to 26 threads [S6, figure 1]. No contention is shown here. Only its counter idea is worth borrowing |
| Sharing page tables in `fork` (On-demand-fork) | Its 65× result is for 1 GiB of memory [S24]. A process here maps at most 32 MiB, about 16 last-level tables |
| Timing wheel | At most 512 threads |
| Indexed directories | Repeated scanning is the fault. Linear search of a few blocks is acceptable [S3] |
| Parallel futex wake-ups | Recent work targets servers with 80 to 512 hardware threads and barrier-heavy programs [S25] |
| Turning off overflow checks, bounds checks or PAN | Weakens safety for speed |

---

## F. Benchmark specifications

**Common rules**

- Same Mac, idle, on power; alternate the variants boot by boot (ABAB), never all A and then all B.
- One boot gives one value. Report the median, the range and all values.
- Record commit, compiler, QEMU version and binary hash.
- Include an unchanged control scenario (`compute_mem`). In this audit it moved by up to 1.6% under HVF, so **treat any difference below about 3% as noise** unless the control is steadier.
- 12 or more boots under HVF, 10 or more under TCG. The project's roadmap already sets 10 as its minimum.
- HVF is the main evidence. TCG only confirms the direction.
- Code layout alone can bias results [S5], so confirm a small gain with a second build that has a different layout.
- **Decision rule:** ranges do not overlap *and* the change exceeds twice the control's change.

Existing command: `scripts/bench-qemu.sh --runs 12 --hvf` (add `--linux-image PATH` for Linux). Lines marked **TEMPLATE** describe scenarios that do not exist yet.

| ID | Item | Hypothesis | Variants | Workload | Command | Correctness check | Metrics | Threshold and rationale | Limits |
|---|---|---|---|---|---|---|---|---|---|
| **B0** | D1, R3.3 | Process time is dominated by the 1 ms poll | Polling, blocking | Start and exit 200 processes; one that faults | Existing scenarios `proc_spawn_exit`, `proc_fault_reap` | Exit status of each | ns per process, wake-ups | The two operations separate from 1 ms | Does not split load time from exit time |
| **B1** | F1, R2.4 | Requests fall from about E to about E/e | Current, block visitor, with cache | 12, 102, 1,002 and 10,000 entries; 1 and 4 KiB blocks; cold and repeated | **TEMPLATE** `bench` scenario `dir_list` | Same names and order as `debugfs` | Requests (exact), µs | Requests ≤ blocks + indirect + constant. Exact count, no statistics needed | Generated images are not fragmented |
| **B2** | F2, R2.4 | Extra requests nearly disappear | Current, kept cursor, larger pieces, cache | 6 MiB read with 512 B, 4 KiB and 64 KiB calls, sequential and random | **TEMPLATE** scenario `file_read` | Checksum | Requests, MB/s, heap peak | ≤ 1.05 × the data minimum, sequential | virtio on a Mac, not UFS |
| **B3** | F3, D2 | Fewer lookups reduce switch time | HEAD, one lookup, slot table; process and thread pairs; Linux equivalents | Yield pairs with 8, 64 and 512 other threads asleep | Existing `yield_switch`; **TEMPLATE** `yield_thread` | Equal number of switches | ns per switch | Decision rule above; the gap to recover is 72 ns | One CPU |
| **B4** | F4 | Worst search with a long used run falls by more than 100 times, normal case unchanged | Current, by word, with counters | Empty, 50%, 90%, 99% full; alternating; recorded traces | HOST crate in `data/host-audit`; **TEMPLATE** guest trace | Same addresses returned | Median, p99, maximum; longest masked time | Normal case within noise, worst case under 50 µs on HOST | HOST is not GS101 |
| **B5** | F7 | Scans matter only with many threads | Scan, exited list, ordered set | 8, 64, 512 threads, 0 to 100% asleep, 1 to 8 CPUs | HOST crate in `data/host-audit2`; **TEMPLATE** guest scenario | No lost or repeated wake-ups | ns per tick, wake-up error | No loss at 8 threads, clear gain at 64 | Synthetic mix |
| **B6** | F8 | Global locks limit scaling | HEAD, fewer locks | Null syscall and yield on 1, 2, 4 and 8 CPUs | **TEMPLATE** `scripts/qemu.sh --smp N --hvf --append bench` with new scenarios | Totals per CPU add up | Operations per second, lock count, longest wait | Change only if 4 CPUs give under 3 times the rate of 1 | The M1 has 4 fast cores; the host schedules them |
| **B7** | F6 | The vector is cheap at today's limit | Vector, B-tree model | 1 to 8,192 single-page maps, both orders; fork at each size | **TEMPLATE** scenario `map_many` | All frames returned | µs per map, heap bytes | Redesign only if above 10% of a real program's time | No real program yet |
| **B8** | F9 | One barrier per batch shortens unmap | Per page, per batch | Unmap 1 to 8,192 pages while 0 to 7 CPUs read them | **TEMPLATE** scenario `unmap_shared` | Reads after unmap must fault | µs per page | Decision rule, on several CPUs | TCG cannot show TLB cost; needs real cores |
| **B9** | F5, R3.2 | Wider loops are faster at all useful sizes | Byte, 8-byte, pair; `str`, `stp`, `dc zva` | 1 B to 64 KiB, 8 × 8 alignments | HOST loops; **TEMPLATE** scenario `user_copy` | Content and fault count | ns, bytes per cycle | No size more than 5% slower, 4 KiB at least 3 times faster on HOST | Repeat on A55, A76 and X1 before final choice |

**Artifacts for each run:** guest logs, a results table, the exact commands, both binaries' hashes and a note of anything else running. Statistical analysis for small differences: bootstrap confidence interval of the ratio of medians over boots.

---

## G. Source register

"Opened" means the text was read during this audit. All were accessed on 2026-12-28.

| Ref | Source | Type | Used for | Limits |
|---|---|---|---|---|
| **Emulation and method** | | | | |
| S1 | QEMU, "TCG Instruction Counting", `docs/devel/tcg-icount.rst`, branch staging-8.1. [Link](https://qemu.googlesource.com/qemu/+/refs/heads/staging-8.1/docs/devel/tcg-icount.rst) | Project documentation, opened | TCG is not cycle accurate | Development branch, not 8.2.0 |
| S5 | Mytkowicz, Diwan, Hauswirth, Sweeney, "Producing Wrong Data Without Doing Anything Obviously Wrong!", ASPLOS 2009. [PDF](https://users.cs.northwestern.edu/~robby/courses/322-2013-spring/mytkowicz-wrong-data.pdf) | Peer reviewed, opened | Layout bias, section 4.1 | Compiler benchmarks, not kernels |
| **File systems** | | | | |
| S2 | Linux v6.12, `fs/ext2/dir.c`, `ext2_readdir`. [Source](https://raw.githubusercontent.com/torvalds/linux/v6.12/fs/ext2/dir.c) | Source code, opened | Emits a whole page of entries | Relies on Linux's page cache |
| S3 | Cox, Kaashoek, Morris, "xv6: a simple, Unix-like teaching operating system", 2024-08-31. [PDF](https://pdos.csail.mit.edu/6.1810/2024/xv6/book-riscv-rev4.pdf) | Textbook, opened | Buffer cache, directory scans, free lists | Teaching system |
| S4 | Linux, "Overview of the Linux Virtual File System". [Link](https://docs.kernel.org/filesystems/vfs.html) | Documentation, opened | Purpose of the dentry cache | |
| S22 | OASIS, "Virtual I/O Device (VIRTIO) Version 1.2", CSD01. [Link](https://docs.oasis-open.org/virtio/virtio/v1.2/csd01/virtio-v1.2-csd01.html) | Specification, **partly read through a summary** | Several outstanding requests | Check exact sections before implementing |
| **Memory management** | | | | |
| S6 | Wrenger, Rommel, Halbuer, Dietrich, Lohmann, "LLFree: Scalable and Optionally-Persistent Page-Frame Allocation", USENIX ATC 2023. [PDF](https://www.usenix.org/system/files/atc23-wrenger.pdf) | Peer reviewed, opened | Counters above bit fields | Evaluated for concurrent allocation, up to 26 threads in figure 1 |
| S7 | Bonwick, "The Slab Allocator", USENIX Summer 1994. [PDF](https://people.eecs.berkeley.edu/~kubitron/courses/cs194-24-S13/hand-outs/bonwick_slab.pdf) | Peer reviewed, opened | Constant-time size classes; internal waste limited to 12.5% in SunOS 5.4 | Hardware of 1994 |
| S12 | Zhang et al., "CortenMM: Efficient Memory Management with Strong Correctness Guarantees", SOSP 2025. [PDF](https://zhou-diyu.github.io/files/cortenmm-sosp25.pdf) | Peer reviewed, opened | Page tables as the only index | 384-core AMD machine, in a VM |
| S20 | Linux arm64 `tlbflush.h` at `8cdf2d19`. [Source](https://android-kvm.googlesource.com/linux/+/8cdf2d19038fa266806d15603d691dc2fd774858/arch/arm64/include/asm/tlbflush.h) | Source code, opened | One final barrier per range | Development tree |
| S24 | Zhao, Gong, Fonseca, "On-demand-fork", EuroSys 2021. [PDF](https://www.cs.purdue.edu/homes/pfonseca/papers/eurosys21-odf.pdf) | Peer reviewed, opened | When sharing page tables pays off | x86, large processes |
| S26 | Lu et al., "CapBuddy", arXiv 2611.13036v1, November 2026. [PDF](https://arxiv.org/pdf/2611.13036) | **Preprint**, partly read | Background: on a Cortex-A53, splitting a block down to 4 KiB cost 16,625 cycles in a capability design and 1,596 in a Linux-style buddy | Capability microkernel, so not directly comparable |
| **Copying and atomics** | | | | |
| S8 | Linux arm64 `copy_from_user.S`, v6.19-rc8. [Source](https://codebrowser.dev/linux/linux/arch/arm64/lib/copy_from_user.S.html) | Source code, opened | Unprivileged loads, fault count | |
| S9 | Murphy, reply on "Faster Arm64 `__arch_copy_from_user`…", 2025-12-19. [Mail](https://lkml.iu.edu/hypermail/linux/kernel/2512.2/08376.html) | Mailing list, opened | Counter-argument on workload effect | Opinion of an experienced reviewer |
| S10 | Niu, reply in the same thread, 2026-01-13. [Mail](https://lkml.iu.edu/2601.1/13122.html) | Mailing list, opened | Neoverse V2 numbers; 0.4% of cycles | Author's own numbers; not merged as of this message |
| S11 | Arm, "Cortex-A78C Core Software Optimization Guide", issue 1.0, 2020. [PDF](https://documentation-service.arm.com/static/5fa2bd1eb1a7c5445f2906fd) | Vendor guide, opened | `LDTR` cost; zeroing advice, section 4.4 | **Not a GS101 core** |
| S21 | Rust `compiler-builtins`, `mem/impls.rs`, main branch. [Source](https://raw.githubusercontent.com/rust-lang/compiler-builtins/main/compiler-builtins/src/mem/impls.rs) | Source code, opened | How generic copies work | Main branch, not the installed version |
| S27 | Rust pull request 149633, merged 2025-12-20. [Link](https://github.com/rust-lang/rust/pull/149633) | Project discussion, partly read | Background: it says run-time LSE detection gives "nontrivial performance improvements on most hardware from the past decade" | Gives no figures. A later revert was reported in a summary and is unverified |
| **Scheduling, timers and locks** | | | | |
| S13 | Varghese, Lauck, "Hashed and Hierarchical Timing Wheels", SOSP 1987. [PDF](http://www.cs.columbia.edu/~nahum/w6998/papers/sosp87-timing-wheels.pdf) | Peer reviewed, opened | Cost of timer structures | |
| S14 | Linux, "hrtimers". [Link](https://docs.kernel.org/timers/hrtimers.html) | Documentation, opened | Tree for time ordering | |
| S15 | Boyd-Wickizer, Kaashoek, Morris, Zeldovich, "Non-scalable locks are dangerous", Linux Symposium 2012. [PDF](https://pdos.csail.mit.edu/6.1810/2019/readings/linux-lock.pdf) | Workshop paper, opened | Ticket-lock collapse | 48-core x86; this kernel has at most 8 CPUs |
| S16 | Mellor-Crummey, Scott, "Algorithms for Scalable Synchronization on Shared-Memory Multiprocessors", ACM TOCS 1991. [PDF](https://www.cs.rochester.edu/u/scott/papers/1991_TOCS_synch.pdf) | Peer reviewed, opened | MCS lock bound | |
| S17 | Liu et al., "Asymmetry-aware Scalable Locking", PPoPP 2022; arXiv 2108.03355v2. [PDF](https://arxiv.org/pdf/2108.03355) | Peer reviewed, arXiv version opened | FIFO locks on big and little cores, on an M1 | User-space locks, not interrupt-masked kernel locks |
| S23 | Linux, "Energy Aware Scheduling". [Link](https://docs.kernel.org/scheduler/sched-energy.html) | Documentation, opened | Needs asymmetric capacity and an energy model; turns off above 80% use | |
| S25 | Lozi, Lawall, "Lightning-Speed Futexes", arXiv 2612.03917v1, December 2026. [PDF](https://arxiv.org/pdf/2612.03917) | **Preprint** (metadata names EuroSys '27, unverified), opened | Cost of serial wake-all | Large servers |
| **Target hardware and comparable kernels** | | | | |
| S18 | Notebookcheck, "Google Tensor". [Link](https://www.notebookcheck.net/Google-Tensor-Processor-Benchmarks-and-Specs.581802.0.html) | Secondary, opened | Core types, clocks, 4 MB L3 | Not a vendor source |
| S19 | Linux v6.12, `gs101.dtsi`. [Source](https://raw.githubusercontent.com/torvalds/linux/v6.12/arch/arm64/boot/dts/exynos/google/gs101.dtsi) | Source code, opened | Core types and relative capacity | No cache or clock data |
| S28 | Peng et al., "Asterinas: A Linux ABI-Compatible, Rust-Based Framekernel OS", arXiv 2506.03876v1; USENIX ATC 2025. [Link](https://arxiv.org/html/2506.03876v1) | Peer reviewed, arXiv version partly read | Background: a Rust kernel with isolated `unsafe` reports a mean LMbench score of 1.08 relative to Linux, so safe Rust need not be slow | x86 with 1 virtual CPU; Linux 5.15 as baseline |

**Could not be opened, so not used as evidence:** the Cortex-A76, X1 and A55 optimization guides; the TLSF paper (ECRTS 2004); Kalibera and Jones (ISMM 2013), which would be the best basis for the number of repetitions; the ext2 format document; AnandTech's Tensor analysis.

---

## H. Open questions and evidence gaps

| # | Question | Why it matters | How to answer |
|---|---|---|---|
| 1 | How do all these costs look on GS101? | Every hardware choice depends on it | Run B3, B4, B8 and B9 on the phone once the kernel boots there |
| 2 | What causes the unexplained part of the `17a75fe` step (about 38 of 48 ns)? | F3 may be fixed only in part | Split that commit into its two changes and measure each |
| 3 | How contended are the global locks on 2 to 8 CPUs? | Decides F8 and phase 4 | B6 |
| 4 | Why are today's TCG numbers about 1.8 times the published ones on the same Mac? | Limits any comparison across days | Rerun the published commit; record host load and temperature |
| 5 | What do real allocation patterns look like? | Decides whether F4 needs more than word skipping | Record an allocation trace |
| 6 | Is the 4 MiB heap enough with caches and larger buffers? | Limits F2 and R2.4 | Record the peak heap use per scenario |
| 7 | Where do the extra 26 µs in process creation at `c82d12b` come from? | A second, smaller regression (1,078 → 1,104 µs, clear) | Repeat after R0.1, because polling blurs it |
| 8 | Which `memcpy` source path does the installed compiler use? | Confirms the cause in F9 | Install the toolchain's source component and rebuild |
| 9 | What does a TLB broadcast cost between GS101's clusters? | Decides R3.1 | B8 on hardware |
| 10 | Are there faults in the files that were not fully read? | Table B lists them | Read them in a second pass |

**Known limits of this audit**

- The HOST numbers for user copies ran at EL0. The kernel runs the loop at EL1 against EL0 permissions.
- The HOST page-list numbers are a model of the vector, not the kernel's complete map operation.
- The guest logs of the `3ea91de` against HEAD comparison were overwritten by the later LSE runs. Its printed results are kept (`data/printed-regression-*.txt`). The per-commit runs, whose logs are kept, show the same step independently (462.5 → 535.7 ns).
- No Linux guest was run in this audit. Linux figures come from the repository's document.

---

## Final quality check

| Check | Result |
|---|---|
| Repository unchanged | Yes: clean tree at `81dfdac`, no commit made |
| Every finding has a file and line | Yes; the lines for F1 to F5, F7, F9 and D1 were reread at HEAD just before writing |
| Proven, measured and assumed separated | Yes, by class |
| Time and space given separately | Yes |
| Speed claims without a measurement | None; derived values are marked |
| Preprints marked | S25, S26 |
| Disagreements shown | User-copy benefit (F5), FIFO locks (F8), `DC ZVA` against `STP` (F9) |
| Suggestions that weaken safety | None; such ideas are listed as rejected |
| Areas not covered are named | Table B and section H |
| Secrets | None seen in the examined files, none included |
