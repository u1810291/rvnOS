# Graph Report - OperatingSystems  (2026-12-29)

## Corpus Check
- 265 files · ~405,665 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 18 file(s) not represented in the graph (top: .img 6, .s 5, .toml 3)

## Summary
- 6760 nodes · 13677 edges · 312 communities (274 shown, 38 thin omitted)
- Extraction: 97% EXTRACTED · 3% INFERRED · 0% AMBIGUOUS · INFERRED: 356 edges (avg confidence: 0.77)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `7f1e5950`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- vec
- smmu-v3/src/lib.rs
- selftest.rs
- Algorithmic complexity and performance audit of the Rust kernel
- input.rs
- DT Node Navigation
- Scheduler<C>
- CPU And GIC Sysregs
- sched.rs
- dt_fixtures.rs
- interrupts.rs
- inode.rs
- PL061 GPIO Driver
- with
- cpu.rs
- vfs/src/tests.rs
- PhysRange
- futexer.rs
- input.rs
- ulib/src/lib.rs
- virtio/src/pci.rs
- process.rs
- virtio-gpu/src/lib.rs
- Node<'a>
- pipe/src/tests.rs
- ci.yml
- model_tests.rs
- queue.rs
- fixtures.rs
- thread.rs
- iommu.rs
- kernel/src/fs.rs
- Error
- kstack.rs
- Свой путь загрузки и свои драйверы для Pixel 6 Pro: где граница, что измерять, с чего начинать
- init/src/main.rs
- DT Header And Tokens
- model.rs
- DT Structure Parsing
- kstack.rs
- MASTER RESEARCH PROMPT: Pixel 6 Pro, Rust Operating Systems, and Custom Mobile OS Development
- Disk
- Transport
- fdt/src/lib.rs
- GICv3 Driver Registers
- pl011/src/lib.rs
- virtio/src/lib.rs
- me
- mmio.rs
- piper.rs
- pci/src/dt.rs
- pci/src/lib.rs
- sched/src/lib.rs
- GIC Errors And Polling
- MockDma
- check_access
- DmaBuffer
- console.rs
- pagetable.rs
- mod.rs
- threader.rs
- fatal.rs
- proctable/src/lib.rs
- paging.rs
- Fdt
- FakeFunction
- Per-CPU Timer Tick
- vec
- Pixel Hardware And Camera Inventory
- plan.rs
- Transport
- input.rs
- Function<C>
- expect!
- input_unbind_reader_test
- display.rs
- Error
- Fdt<'a>
- thread.rs
- 2. Evidence ledger
- power.rs
- crashtest.rs
- Error
- Q18 — Licensing constraints: Linux, AOSP, vendor code, HALs, firmware, libraries/UI
- mapper.rs
- IrqCell
- .attach
- MockRam
- Rust mobile OS kernel (README)
- Allocator
- Buffer
- tick.rs
- IoPageTable<M>
- fstest/pipe.rs
- files.rs
- Reliability and energy roadmap (phase 1: proposals only)
- Q15 — Historical mobile operating systems (Firefox OS, Ubuntu Touch, Windows Phone, Tizen, Sailfish OS)
- bench.rs
- damage.rs
- robustness.rs
- pl031/src/lib.rs
- interleaving_tests.rs
- zones.rs
- fork.rs
- displays.rs
- kernel/src/watchdog.rs
- Window
- scripts/build.sh (Image + Image.lz4, header-checked)
- MockIo
- .new
- SpinLock
- Image
- Attributes
- Pid
- Tid
- memory.rs
- main
- mmio/src/mock.rs
- BitmapAllocator<'a>
- bars_are_sized_and_placed
- History Timelines: Jolla
- IrqError
- trace.rs
- Q19 — Evidence-based milestone roadmap for one developer
- Reliability, energy and performance: architecture research (phase 1)
- 4. Deliverable 2: ranked new scenarios
- bars_are_sized_and_placed
- IrqError
- Key
- RamDisk
- IommuError
- Q6: What is the full documented boot process for Pixel 6 Pro, and what restricts custom kernels on it?
- rtc.rs
- timeline.rs
- io
- Lib: Stringsa
- parse.rs
- 10. Полный реестр источников
- Q7–Q8: ОС, написанные преимущественно на Rust, и Rust-ОС на реальных смартфонах
- Pl061<I>
- tests/engine.rs
- Condvar
- .new
- sched/src/watchdog.rs
- .read8
- 10. Полный реестр источников
- Rect
- Bar
- execer.rs
- PciTransport<I>
- BootCell
- Benchmarks: this kernel against Linux
- bench-compare.py
- main
- Config
- Kernel architecture
- Pid
- test-qemu.sh
- Fdt<'a>
- Relative
- TrapFrame
- Kernel stack guard pages (F3)
- fuzz.rs
- aspace.rs
- conventions.rs
- .io
- SpinLock
- MmioRegion
- Cmdline<'a>
- fork
- user_fault
- Next-generation test plan
- linux-kernel
- block_tests
- SpawnError
- get
- DmaMemory
- kcore/src/lib.rs
- Progress
- Overflow checks and allocation-failure policy (F5)
- pixel-bootimg.sh
- Strings<'a>
- Overflow checks and allocation-failure policy (F5)
- Documentation
- NodeId
- Driver framework: investigation
- build.sh
- qemu.sh
- fstest/thread.rs
- src/pipe.rs
- ProbeError
- interleaving_tests.rs
- proctable/src/tests.rs
- Removing and rebinding virtio drivers (D2.7)
- First boot on the Pixel 6 Pro (experiment E3 / V3)
- Track 2, part 1: Pixel 6 Pro boot chain, what can be replaced, and how boot time is measured
- 2. Методология и границы исследования
- 3. Pixel 6 Pro: таблица поддержки
- Error
- gpio.rs
- virtio-blk/src/lib.rs
- .node_at
- Results
- TestDisk
- C. Ranked findings
- CountdownTimer<I>
- 1. Краткое резюме
- First boot on the Pixel 6 Pro (experiment E3 / V3)
- bench.yml
- Policy
- multi_disk_test
- failed_probes
- Rng
- align_down
- 7. Практическая дорожная карта (вопрос 19)
- plan.rs
- rtc.rs
- Mapped
- qmon.py
- make-initramfs.py
- UnmapError
- 5. Архитектура мобильной ОС
- check-image.py
- emit
- kstack_tests
- bench-qemu.sh
- sleep-analyze.py
- kernel/src/fs.rs
- VirtioBlk<T, M>
- Event
- ZoneError
- gic_cpu.rs
- writes_reach_the_disk_and_read_back
- 5. Архитектура мобильной ОС
- Threads, futexes, pipes and signals (P3)
- bench-versions.sh
- Node
- ordering
- align_down
- block_requests_stay_inside_their_regions
- bench-qemu.sh
- bench-sleep.sh
- fill_write_pattern
- Programs from disk: spawn, wait, exec, fork (P2)
- Words
- Address
- Descriptors<T>
- println
- Region
- be32
- ext2-common.sh
- fault.rs
- cross_child
- fail
- Files from disk, read-only (P1)
- Pages
- word
- main
- C. Ranked findings
- Algorithmic complexity and performance audit of the Rust kernel
- .new
- fresh.rs
- TableMemory
- Context<M>
- irq.rs
- wc.rs
- Verification record: sleep deadlines, SYS-001, SCH-003, FUZ-001, SCH-001
- Output
- Policy
- parse.rs
- close
- Address
- large.rs
- Q9–Q11: Rust OS papers, Rust-for-Linux mainline status, Rust vs C/C++ memory-safety data
- Next-generation test plan
- enabled
- Mapping
- State
- start_asleep
- devices.rs
- UnmapError
- OwnedMmio
- getdents
- AtomicU32
- spawner.rs
- run
- shared
- Esr
- Typed kernel errors (F6 and F7, risk R8)
- Io
- Next-generation test plan
- &T
- InputDevice
- T
- sys_sweep
- Pixel 6 Pro: install, test, rollback (simplified)
- CountdownTimer<I>
- Waiter
- Closed
- with_files
- .id_map
- PageError
- Event
- .write16
- bench_sleep
- Args
- exec_again

## God Nodes (most connected - your core abstractions)
1. `Results` - 118 edges
2. `IrqCell` - 78 edges
3. `Tid` - 61 edges
4. `Pid` - 56 edges
5. `wait_until()` - 55 edges
6. `AddressSpace` - 49 edges
7. `Pid` - 47 edges
8. `MockIo` - 43 edges
9. `Node` - 41 edges
10. `Key` - 41 edges

## Surprising Connections (you probably didn't know these)
- `C.3 Examined and accepted: bounded, no change recommended` --references--> `collect()`  [INFERRED]
  docs/research/algorithm-and-performance-audit.md → tools/bench-compare.py
- `Cost` --references--> `spread()`  [INFERRED]
  docs/design/overflow-and-allocation-failure.md → tools/bench-compare.py
- `1.1 Implemented and tested (QEMU)` --references--> `user_fault()`  [EXTRACTED]
  docs/research/reliability-and-energy-analysis.md → kernel/src/process.rs
- `Q9–Q11: Rust OS papers, Rust-for-Linux mainline status, Rust vs C/C++ memory-safety data` --references--> `log()`  [INFERRED]
  docs/research/notes/track-1/q09-11_papers_rfl_memsafety.md → tools/test_sleep_analyze.py
- `3. Deliverable A: the 15 most important architectural risks` --references--> `print()`  [EXTRACTED]
  docs/research/reliability-and-energy-analysis.md → kernel/src/console.rs

## Import Cycles
- 1-file cycle: `crates/drivers/pci/src/lib.rs -> crates/drivers/pci/src/lib.rs`
- 1-file cycle: `crates/mmio/src/dma.rs -> crates/mmio/src/dma.rs`
- 1-file cycle: `user/ulib/src/lib.rs -> user/ulib/src/lib.rs`
- 2-file cycle: `kernel/src/devices.rs -> kernel/src/interrupts.rs -> kernel/src/devices.rs`
- 2-file cycle: `kernel/src/devices.rs -> kernel/src/pci.rs -> kernel/src/devices.rs`
- 2-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/mmio.rs -> crates/drivers/virtio/src/lib.rs`
- 2-file cycle: `kernel/src/pci.rs -> kernel/src/virtio.rs -> kernel/src/pci.rs`
- 2-file cycle: `kernel/src/files.rs -> kernel/src/process.rs -> kernel/src/files.rs`
- 2-file cycle: `kernel/src/fstest/pipe.rs -> kernel/src/process.rs -> kernel/src/fstest/pipe.rs`
- 2-file cycle: `kernel/src/files.rs -> kernel/src/pipe.rs -> kernel/src/files.rs`
- 2-file cycle: `crates/kcore/src/mm.rs -> crates/kcore/src/mm/kstack.rs -> crates/kcore/src/mm.rs`
- 2-file cycle: `crates/blockdev/src/lib.rs -> crates/blockdev/src/ram.rs -> crates/blockdev/src/lib.rs`
- 2-file cycle: `crates/vfs/src/file.rs -> crates/vfs/src/lib.rs -> crates/vfs/src/file.rs`
- 2-file cycle: `crates/vfs/src/lib.rs -> crates/vfs/src/table.rs -> crates/vfs/src/lib.rs`
- 3-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/mock.rs -> crates/drivers/virtio/src/mmio.rs -> crates/drivers/virtio/src/lib.rs`
- 3-file cycle: `kernel/src/devices.rs -> kernel/src/pci.rs -> kernel/src/interrupts.rs -> kernel/src/devices.rs`
- 3-file cycle: `kernel/src/devices.rs -> kernel/src/pci.rs -> kernel/src/virtio.rs -> kernel/src/devices.rs`
- 3-file cycle: `crates/drivers/virtio/src/lib.rs -> kernel/src/virtio.rs -> crates/drivers/virtio/src/mmio.rs -> crates/drivers/virtio/src/lib.rs`
- 3-file cycle: `kernel/src/files.rs -> kernel/src/fstest/pipe.rs -> kernel/src/process.rs -> kernel/src/files.rs`
- 3-file cycle: `kernel/src/files.rs -> kernel/src/pipe.rs -> kernel/src/process.rs -> kernel/src/files.rs`

## Hyperedges (group relationships)
- **DT fixtures used as untrusted test input** — crates_fdt_tests_fixtures_readme_qemu_virt_gicv3_dtb, crates_fdt_tests_fixtures_readme_qemu_virt_gicv3_el2_dtb, crates_fdt_tests_fixtures_readme_qemu_virt_gicv3_smp4_dtb, crates_fdt_tests_fixtures_readme_qemu_virt_gicv3_smmuv3_dtb, crates_fdt_tests_fixtures_readme_gs101_raven_mainline_dtb [EXTRACTED 1.00]

## Communities (312 total, 38 thin omitted)

### Community 0 - "vec"
Cohesion: 0.08
Nodes (21): a_consumer_works_through_the_trait_only(), a_handle_outlives_unregistration(), BlockDevice, Error, Device, NotBound, NotWholeSectors, OutOfRange (+13 more)

### Community 1 - "smmu-v3/src/lib.rs"
Cohesion: 0.03
Nodes (74): ADDR_MASK_51_4, ADDR_MASK_51_5, ADDR_MASK_51_6, CACHE_WB, CD_A, CD_AA64, CD_ASET, CD_EPD1 (+66 more)

### Community 2 - "selftest.rs"
Cohesion: 0.03
Nodes (85): alarm_arrives(), BRK_HITS, BUSY_BAD, BUSY_GOOD, BUSY_NOT_BOUND, BUSY_OLD, busy_read(), busy_reader() (+77 more)

### Community 3 - "Algorithmic complexity and performance audit of the Rust kernel"
Cohesion: 0.15
Nodes (13): A. Executive summary, Algorithmic complexity and performance audit of the Rust kernel, D. Current design against alternatives, F1 and F2. File system reads, F3. Thread table, F4. Allocator search, F5. User copy, F6. Page list: no defensible replacement yet (+5 more)

### Community 4 - "input.rs"
Cohesion: 0.13
Nodes (9): BindError, Device, Driver, NoMemory, first_parts(), Input, InputDevice, probe() (+1 more)

### Community 5 - "DT Node Navigation"
Cohesion: 0.04
Nodes (52): ALLOCATOR, BATCH, COPY_RESERVE_FRACTION, __data_start, EARLY_POOL_PAGES, enable(), enable_mmu(), frame_stats() (+44 more)

### Community 6 - "Scheduler<C>"
Cohesion: 0.17
Nodes (8): a_context_stays_with_its_thread_and_leaves_with_it(), Error, BadCpu, BadPriority, BadTid, NoMemory, NotCurrent, Scheduler<C>

### Community 7 - "CPU And GIC Sysregs"
Cohesion: 0.08
Nodes (25): DT_JMPREL, DT_NULL, DT_REL, DT_RELA, DT_RELAENT, DT_RELASZ, DT_RELR, DYN_CHUNK (+17 more)

### Community 8 - "sched.rs"
Cohesion: 0.07
Nodes (33): After the fix: absolute counter deadlines, Sleep sweep (TMR-001), attach(), claim_tid(), deadline_in(), exit(), EXITED, init() (+25 more)

### Community 9 - "dt_fixtures.rs"
Cohesion: 0.15
Nodes (17): Binding, build(), device_of(), DriverMatch, DtGraph, is_within(), CMUS, deps() (+9 more)

### Community 10 - "interrupts.rs"
Cohesion: 0.09
Nodes (34): decode_specifier(), Redistributor, Trigger, Edge, Level, DIST_LOCK, enable(), FnHandler (+26 more)

### Community 11 - "inode.rs"
Cohesion: 0.05
Nodes (41): Entry, HEADER, Inode, parse(), a_failed_read_leaves_no_pointer_block_in_the_cursor(), a_failed_read_leaves_no_wrong_pointer_block_between_calls(), block(), Cursor (+33 more)

### Community 12 - "PL061 GPIO Driver"
Cohesion: 0.05
Nodes (38): CTLR, CTLR_ARE_NS, CTLR_ENABLE_G1, CTLR_ENABLE_G1A, CTLR_RWP, DEFAULT_POLL_LIMIT, DEFAULT_PRIORITY, Distributor (+30 more)

### Community 13 - "with"
Cohesion: 0.06
Nodes (33): concurrency, cancel-in-progress, group, env, CARGO_INCREMENTAL, CARGO_TERM_COLOR, REPEAT, repeat (+25 more)

### Community 14 - "cpu.rs"
Cohesion: 0.13
Nodes (6): affinity(), enable_pan(), has_pan(), mpidr(), pan_active(), SELFTEST_BRK_IMM

### Community 15 - "vfs/src/tests.rs"
Cohesion: 0.06
Nodes (18): OpenFile, FileSystem, walk(), a_directory_is_listed_and_rewound_only(), an_entry_is_not_passed_until_the_cookie_moves(), entries_go_on_until_the_visitor_stops_and_move_nothing(), id(), loop_walk() (+10 more)

### Community 16 - "PhysRange"
Cohesion: 0.11
Nodes (13): map_device(), map_linear(), add_merges_overlapping_and_adjacent(), align_down(), align_up(), Builder, Builder<N>, capacity_error_leaves_set_unchanged() (+5 more)

### Community 17 - "futexer.rs"
Cohesion: 0.06
Nodes (46): CAME, CHANGED, CHANGES, COUNTED, EACH, ID, IDS, ITEMS (+38 more)

### Community 18 - "input.rs"
Cohesion: 0.05
Nodes (35): BLK_1M_OPS, BLK_4K_OPS, block_requests_stay_inside_their_regions(), CLOCK, DISK_SECTORS, emit(), emit_writes_the_parsed_format(), fill_write_pattern() (+27 more)

### Community 19 - "ulib/src/lib.rs"
Cohesion: 0.03
Nodes (76): ANY, ARGC, ARGV, BASE, CLOCK, CLOSE, DISPLAY_INFO, DT_DIR (+68 more)

### Community 20 - "virtio/src/pci.rs"
Cohesion: 0.07
Nodes (24): ack_interrupt(), CACHED_QUEUES, CAP_COMMON, CAP_DEVICE, CAP_ISR, CAP_NOTIFY, COMMON_SIZE, CONFIG_GENERATION (+16 more)

### Community 21 - "process.rs"
Cohesion: 0.03
Nodes (73): CLOCK, CLOSE, DISPLAY_INFO, DUP, E2BIG, EAGAIN, EBADF, EBUSY (+65 more)

### Community 22 - "virtio-gpu/src/lib.rs"
Cohesion: 0.06
Nodes (38): a_silent_device_times_out_and_is_reset(), BYTES_PER_PIXEL, CMD_GET_DISPLAY_INFO, CMD_RESOURCE_ATTACH_BACKING, CMD_RESOURCE_CREATE_2D, CMD_RESOURCE_FLUSH, CMD_SET_SCANOUT, CMD_TRANSFER_TO_HOST_2D (+30 more)

### Community 24 - "pipe/src/tests.rs"
Cohesion: 0.07
Nodes (24): enter(), Pipe, Pipe<W>, Readable, Bytes, End, Nothing, Sleep (+16 more)

### Community 25 - "ci.yml"
Cohesion: 0.07
Nodes (32): concurrency, cancel-in-progress, group, env, CARGO_INCREMENTAL, CARGO_TERM_COLOR, name, runs-on (+24 more)

### Community 26 - "model_tests.rs"
Cohesion: 0.12
Nodes (22): an_exited_current_thread_between_decisions_is_not_reaped(), generate(), Op, Add, Block, Exit, Reap, Schedule (+14 more)

### Community 27 - "queue.rs"
Cohesion: 0.11
Nodes (15): a_device_naming_a_bad_descriptor_is_caught(), Buffer, chains_are_written_as_the_device_reads_them(), complete(), completion_frees_descriptors_for_reuse(), DESC_F_NEXT, DESC_F_WRITE, DESC_SIZE (+7 more)

### Community 28 - "fixtures.rs"
Cohesion: 0.11
Nodes (5): QEMU, QEMU_EL2, RAVEN, raven_uart_depends_on_cmu_pinctrl_and_gic(), suppliers()

### Community 29 - "thread.rs"
Cohesion: 0.09
Nodes (37): ASIDS, HEAP, ROOT, IrqCell, adopt_current(), Context, create(), create_forked() (+29 more)

### Community 30 - "iommu.rs"
Cohesion: 0.07
Nodes (31): attach(), attach_scratch(), Attached, Burst, detach(), Domain, Driver, Fault (+23 more)

### Community 31 - "kernel/src/fs.rs"
Cohesion: 0.08
Nodes (21): File, lookup(), mount_root(), open(), OPEN_FILES, address_space_lock(), Attempt, Absent (+13 more)

### Community 32 - "Error"
Cohesion: 0.13
Nodes (13): Error, AlreadyMapped, BadAddress, Command, Disabled, OutOfMemory, StreamOutOfRange, Timeout (+5 more)

### Community 33 - "kstack.rs"
Cohesion: 0.10
Nodes (14): alloc_frames(), alloc_pages_raw(), BASE, is_guarded(), KernelStack, LINEAR, remove(), SLOT (+6 more)

### Community 34 - "Свой путь загрузки и свои драйверы для Pixel 6 Pro: где граница, что измерять, с чего начинать"
Cohesion: 0.07
Nodes (28): 10. Реестр рисков (результат 6), 11.1 Вехи, 11.2 Быстрые эксперименты, которые подтверждают или опровергают допущения, 11. Дорожная карта и эксперименты (результаты 7 и 8), 12. Сводка неизвестных, 13. Источники, 1. Краткое резюме, 2. Методология и границы (+20 more)

### Community 35 - "init/src/main.rs"
Cohesion: 0.05
Nodes (47): BENCH_NOOP, BENCH_SLEEP, bench_solo(), BENCH_SOLO, BENCH_SURVIVOR, bench_survivor(), bench_yield(), BENCH_YIELD (+39 more)

### Community 36 - "DT Header And Tokens"
Cohesion: 0.10
Nodes (19): DIR, disabling_a_pin_leaves_the_others_enabled(), Edge, Both, Falling, Rising, gpio(), IBE (+11 more)

### Community 37 - "model.rs"
Cohesion: 0.09
Nodes (18): C_BAD_CD, C_BAD_STE, C_BAD_STREAMID, consume(), F_ACCESS, F_PERMISSION, F_TRANSLATION, MASK_51_4 (+10 more)

### Community 38 - "DT Structure Parsing"
Cohesion: 0.07
Nodes (36): EC_BRK64, EC_DABT_LOWER, EC_IABT_CURRENT, EC_IABT_LOWER, EC_PC_ALIGN, EC_SERROR, EC_SP_ALIGN, EC_SVC64 (+28 more)

### Community 39 - "kstack.rs"
Cohesion: 0.07
Nodes (27): 10. Execution, 1. Role and Mission, 2. Absolute Rule: Never Invent Information, 3. Source Requirements and Evidence Hierarchy, 4. Mandatory Citation Protocol, 5. Research Methodology, 6. Evidence Classification, 7. Research Questions (+19 more)

### Community 40 - "MASTER RESEARCH PROMPT: Pixel 6 Pro, Rust Operating Systems, and Custom Mobile OS Development"
Cohesion: 0.16
Nodes (23): a_reaped_thread_leaves_nothing_behind(), claimed_ids_are_added_in_any_order(), Cpu, exit_and_reap(), fairness_simulation(), idle_cannot_block_or_exit(), idle_runs_only_when_nothing_else_can(), next_tid_predicts_add_and_ids_are_not_reused() (+15 more)

### Community 41 - "Disk"
Cohesion: 0.07
Nodes (33): allocator(), Blk, blockdev::Error, BlockError, Device, Driver, NoDisk, NotBound (+25 more)

### Community 43 - "fdt/src/lib.rs"
Cohesion: 0.09
Nodes (21): be64(), CELL_LISTS, FDT_BEGIN_NODE, FDT_END_NODE, FDT_MAGIC, FDT_NOP, FDT_PROP, HEADER_SIZE (+13 more)

### Community 44 - "GICv3 Driver Registers"
Cohesion: 0.13
Nodes (22): Call, call_async(), call(), CpuDesc, cpus(), CPUS, has_call(), IPI_CALL (+14 more)

### Community 45 - "pl011/src/lib.rs"
Cohesion: 0.12
Nodes (15): CR, CR_RXE, CR_TXE, CR_UARTEN, DEFAULT_SPIN_LIMIT, DR, enable_preserves_other_control_bits(), FR (+7 more)

### Community 46 - "virtio/src/lib.rs"
Cohesion: 0.09
Nodes (13): MAGIC_VALUE, ACKNOWLEDGE, CONFIG_RETRIES, DRIVER, DRIVER_OK, F_ACCESS_PLATFORM, F_VERSION_1, FAILED (+5 more)

### Community 47 - "me"
Cohesion: 0.09
Nodes (42): become_only_thread(), before_user_return(), BY_TID, clear_tid(), current_pid(), display_errno(), fb_flush(), fb_map() (+34 more)

### Community 48 - "mmio.rs"
Cohesion: 0.05
Nodes (29): Identity, ack_interrupt(), CONFIG, CONFIG_GENERATION, DEVICE_FEATURES, DEVICE_FEATURES_SEL, DEVICE_ID, DRIVER_FEATURES (+21 more)

### Community 49 - "piper.rs"
Cohesion: 0.07
Nodes (36): ARRIVED, CAPACITY, CONSOLE_MODE, DONE, ENDED_BY_EXEC, ENDED_BY_EXIT, fail(), FNV_OFFSET (+28 more)

### Community 50 - "pci/src/dt.rs"
Cohesion: 0.12
Nodes (15): be32(), cells(), Error, BadRanges, EcamTooSmall, NoEcam, HostBridge<'a>, PLAIN_DT (+7 more)

### Community 51 - "pci/src/lib.rs"
Cohesion: 0.08
Nodes (24): BASE_ADDRESS_0, BUS_CONFIG_SIZE, CAP_ID_VNDR, CAP_TTL, CAPABILITY_LIST, CLASS_REVISION, COMMAND, COMMAND_INTX_DISABLE (+16 more)

### Community 52 - "sched/src/lib.rs"
Cohesion: 0.13
Nodes (18): a_zero_count_is_refused_without_touching_the_device(), acknowledge_clears_only_a_pending_expiry(), CountdownTimer, CTRL, CTRL_IRQ, CTRL_RUN, device(), DEVICE_ID (+10 more)

### Community 53 - "GIC Errors And Polling"
Cohesion: 0.14
Nodes (14): Distributor<D>, enable_sgi(), enable_virtual_timer_ppi(), Error, BadIntId, NoSystemRegisters, Timeout, find_redistributor() (+6 more)

### Community 54 - "MockDma"
Cohesion: 0.06
Nodes (27): Access, Read16, Read32, Read64, Read8, Write16, Write32, Write64 (+19 more)

### Community 55 - "check_access"
Cohesion: 0.15
Nodes (6): check_access(), PHYS_OFFSET, read16(), read32(), read8(), write64()

### Community 57 - "console.rs"
Cohesion: 0.09
Nodes (13): Pl011, Console, Writer, Writer<'_, C>, CONSOLE, EarlyConsole, Pl011, Samsung (+5 more)

### Community 58 - "pagetable.rs"
Cohesion: 0.09
Nodes (20): Access, ReadOnly, ReadWrite, AF, AP_RDONLY, AP_UNPRIV, ATTR_IDX_CACHE, bad_addresses_are_refused() (+12 more)

### Community 59 - "mod.rs"
Cohesion: 0.12
Nodes (22): entries(), Entry, HELLO, IMAGES, list(), list_some(), long_names(), PATTERN_LEN (+14 more)

### Community 60 - "threader.rs"
Cohesion: 0.06
Nodes (27): CHILD, churns(), claim(), creates(), ends_by_fault(), ends_process(), fault(), GO (+19 more)

### Community 61 - "fatal.rs"
Cohesion: 0.16
Nodes (14): claim(), EVENTS_PER_CPU, fatal(), finish(), IPI_STOP, kprint_regs(), mark_stopped(), on_stop_ipi() (+6 more)

### Community 62 - "proctable/src/lib.rs"
Cohesion: 0.07
Nodes (31): Entry, InsertError, Full, NoMemory, KERNEL_ENTRIES, MAX_ENTRIES, Parent, Kernel (+23 more)

### Community 63 - "paging.rs"
Cohesion: 0.09
Nodes (21): ADDR_MASK, AF, AP_EL0, AP_READ_ONLY, ATTR_INDEX_DEVICE, ATTR_INDEX_MASK, ATTR_INDEX_NORMAL, ENTRIES (+13 more)

### Community 64 - "Fdt"
Cohesion: 0.10
Nodes (20): 0. Method, scope, and access notes, 1. Research matrix, 2.10 Pinctrl, serial, I2C/SPI/USI, watchdog, timer, TRNG, OTP, 2.11 Downstream (strictly separate from upstream), 2.1 Device tree / board support, 2.2 Display, 2.3 Touchscreen, 2.4 USB / Type-C (+12 more)

### Community 66 - "Per-CPU Timer Tick"
Cohesion: 0.10
Nodes (21): DEFAULT_SPIN_LIMIT, fifo_mode_waits_for_tx_full_to_clear(), fifo_receive_uses_count_and_full_flag(), fifo_uart(), never_reconfigures_the_port(), non_fifo_mode_waits_for_tx_buffer_empty(), only_32_bit_accesses(), SamsungUart (+13 more)

### Community 67 - "vec"
Cohesion: 0.05
Nodes (36): DIRENT_HEADER, dirent_type(), entry(), push_dirent(), STAT_LEN, stat_record(), the_stat_record_has_its_fields_in_place(), types_follow_linux() (+28 more)

### Community 68 - "Pixel Hardware And Camera Inventory"
Cohesion: 0.13
Nodes (19): add_ram(), claim_mmio(), claim_owned(), ClaimError, AddressOverflow, AlreadyClaimed, Empty, MapFailed (+11 more)

### Community 69 - "plan.rs"
Cohesion: 0.08
Nodes (67): close_on_exit(), concurrent(), EC_DABT_LOWER, end_three(), basic(), chain(), CHAIN, errors() (+59 more)

### Community 70 - "Transport"
Cohesion: 0.19
Nodes (4): each!, Transport, Mmio, Pci

### Community 71 - "input.rs"
Cohesion: 0.11
Nodes (34): amba, benchcore, blockdev, devgraph, displaydev, driver-template, elf, ext2 (+26 more)

### Community 72 - "Function<C>"
Cohesion: 0.17
Nodes (3): Bar, FakeEcam, Function<C>

### Community 73 - "expect!"
Cohesion: 0.16
Nodes (24): after(), answer(), bad_addresses(), basic(), closed(), counts(), dup(), end() (+16 more)

### Community 74 - "input_unbind_reader_test"
Cohesion: 0.17
Nodes (24): copies(), cow(), map(), resources(), reuse(), run_threads(), shared_release(), tests() (+16 more)

### Community 75 - "display.rs"
Cohesion: 0.09
Nodes (15): active_parts(), BindError, Device, Gpu, concrete(), device_error(), Display, framebuffer_bus_address() (+7 more)

### Community 76 - "Error"
Cohesion: 0.11
Nodes (17): Error, BadCapability, BadMagic, BadQueueSize, BadRequest, BadUsedId, ConfigUnstable, FeaturesRejected (+9 more)

### Community 77 - "Fdt<'a>"
Cohesion: 0.17
Nodes (4): Children, Cpu, Fdt<'a>, NodeIter

### Community 78 - "thread.rs"
Cohesion: 0.07
Nodes (26): AddressSpace, alloc_asid(), free_asid(), free_pages_raw(), heap_below(), heap_stats(), invalidate_page(), Mapped (+18 more)

### Community 79 - "2. Evidence ledger"
Cohesion: 0.10
Nodes (20): Cited Findings, Cited Findings, Cited Findings, Comparison table (documented mechanisms only), Gaps, Gaps, Gaps, Inferences (class F) (+12 more)

### Community 80 - "power.rs"
Cohesion: 0.13
Nodes (16): Action, Off, Reset, init(), off(), OFF_ON_PANIC, panic_action(), REPEAT_MS (+8 more)

### Community 81 - "crashtest.rs"
Cohesion: 0.11
Nodes (25): fold(), BENCH_NOOP, BENCH_SLEEP, BENCH_SOLO, BENCH_SURVIVOR, BENCH_YIELD, BENCH_YIELD_CROWDED, BENCH_YIELD_THREAD (+17 more)

### Community 82 - "Error"
Cohesion: 0.06
Nodes (30): Error, BadProgramHeaders, DynamicTooLong, EntryNotExecutable, NoLoadableSegments, NoMemory, NotAarch64, NotElf64LittleEndian (+22 more)

### Community 83 - "Q18 — Licensing constraints: Linux, AOSP, vendor code, HALs, firmware, libraries/UI"
Cohesion: 0.10
Nodes (19): Case table (Q17) — only cases whose primary text was opened, Evidence ledger (Q17), Evidence ledger (Q18), Facts needed for a meaningful Q17 assessment (class F — derived from the opened holdings), Gaps, Gaps, Inferences, Inferences (+11 more)

### Community 84 - "mapper.rs"
Cohesion: 0.16
Nodes (30): Access, Load, Store, after(), argument(), basic(), churn(), claimant() (+22 more)

### Community 85 - "IrqCell"
Cohesion: 0.07
Nodes (25): HostBridge, Window, bind_virtio(), Bridge, BRIDGES, FOUND, is_virtio(), PciError (+17 more)

### Community 86 - ".attach"
Cohesion: 0.25
Nodes (10): a_command_error_stops_the_driver(), cfgi_cd(), cfgi_ste(), Cmd, Context, detaching_cuts_the_stream_off(), tlbi_asid(), tlbi_va() (+2 more)

### Community 87 - "MockRam"
Cohesion: 0.11
Nodes (14): handle(), Host, respond(), words(), Desc, Handler, MockDevice, process() (+6 more)

### Community 88 - "Rust mobile OS kernel (README)"
Cohesion: 0.05
Nodes (40): First time on a new machine, graphify, Pre-commit checks (cargo test, cargo kclippy, test-qemu.sh), Project rules, Device tree fixtures, gs101-raven-mainline.dtb (Pixel 6 Pro DT), qemu-virt-gicv3.dtb, qemu-virt-gicv3-el2.dtb (+32 more)

### Community 89 - "Allocator"
Cohesion: 0.10
Nodes (15): buffers_are_recycled_indefinitely(), DEVICE_ID, Error, NotAnInputDevice, Transport, EVENT_SIZE, EVENTQ, key_press_and_release_arrive_in_order() (+7 more)

### Community 90 - "Buffer"
Cohesion: 0.12
Nodes (6): Allocator, Direct, Mapped, Buffer, Direct, Mapped

### Community 91 - "tick.rs"
Cohesion: 0.14
Nodes (18): arm_first_tick(), CRASH_IN_TICK, frequency(), HZ, idle_enter(), idle_leave(), on_tick(), period() (+10 more)

### Community 92 - "IoPageTable<M>"
Cohesion: 0.27
Nodes (3): index(), IoPageTable<M>, maps_walk_three_levels()

### Community 93 - "fstest/pipe.rs"
Cohesion: 0.09
Nodes (44): broken_chain(), CAPACITY, chain(), close(), end(), end_all(), end_child(), END_MS (+36 more)

### Community 94 - "files.rs"
Cohesion: 0.11
Nodes (29): print(), buffer(), CALL_MAX, close(), CONSOLE_MAX, dup(), errno(), fstat() (+21 more)

### Community 95 - "Reliability and energy roadmap (phase 1: proposals only)"
Cohesion: 0.11
Nodes (18): Boot-time measurement on the device (Track 2 §9), Decisions needed from you, Done, How the QEMU work transfers, K0 — Boots in QEMU, reproducible baseline ✅, K1 — Exceptions, interrupt controller, timer ✅, K2: physical memory, MMU, heap ✅, K3: device dependency graph ✅ (+10 more)

### Community 96 - "Q15 — Historical mobile operating systems (Firefox OS, Ubuntu Touch, Windows Phone, Tizen, Sailfish OS)"
Cohesion: 0.11
Nodes (19): 1. Deliverable C: energy-efficiency roadmap, 2. Deliverable D: reliability and fault-handling roadmap, 3. Deliverable E: test plan, 4. Deliverable F: the first five engineering tasks, 5. Acceptance criteria (measurable), 6. Performance and Linux comparison policy, 7. Unknowns and what resolves them, Diagnostics without worsening timing (R13) (+11 more)

### Community 97 - "bench.rs"
Cohesion: 0.11
Nodes (18): Cited Findings, Cited Findings, Evidence ledger (Q15), Evidence ledger (Q16), Gaps, Gaps, Inferences, Inferences (+10 more)

### Community 98 - "damage.rs"
Cohesion: 0.12
Nodes (37): a_damaged_pointer_in_the_middle_ends_a_read_there(), a_directory_that_names_itself_stops_at_the_lookup_limit(), a_zero_pointer_is_a_hole(), bad_inode_size(), bad_magic(), BLOCK, block_size_too_large(), blocks_per_group_out_of_range() (+29 more)

### Community 99 - "robustness.rs"
Cohesion: 0.15
Nodes (12): be32(), corrupted_inputs_do_not_panic(), exercise(), HEADER_FIELDS, iterations(), mutate(), pick_boundary(), put_be32() (+4 more)

### Community 100 - "pl031/src/lib.rs"
Cohesion: 0.10
Nodes (12): CR, DateTime, DR, ICR, IMSC, MR, PART_NUMBER, Pl031 (+4 more)

### Community 101 - "interleaving_tests.rs"
Cohesion: 0.14
Nodes (18): At, ExecAsleep, ExecSoon, FutexAsleep, FutexEntered, FutexSoon, Gone, Kernel (+10 more)

### Community 102 - "zones.rs"
Cohesion: 0.08
Nodes (25): PAGE_SHIFT, PAGE_SIZE, compute(), MAX_RANGES, Plan, Ranges, Reservation, RangeSet (+17 more)

### Community 103 - "fork.rs"
Cohesion: 0.18
Nodes (21): cross_page(), HEAP_ROUNDS, hog(), kill_at_start(), kill_forked(), kill_spawned(), KILLS, load_at_once() (+13 more)

### Community 104 - "displays.rs"
Cohesion: 0.05
Nodes (37): a_display_being_removed_stays_first_but_takes_no_requests(), a_display_registered_again_goes_to_the_end(), a_refused_removal_keeps_its_place(), an_empty_registry_has_no_display(), an_owned_display_cannot_be_removed(), DisplayDevice, Entry, Error (+29 more)

### Community 105 - "kernel/src/watchdog.rs"
Cohesion: 0.14
Nodes (7): BEAT, DEFAULT_MS, IDLE, LIMIT, MAX_GAP, measured(), SEEN

### Community 106 - "Window"
Cohesion: 0.16
Nodes (13): BASE, highest_gap_with_an_unmapped_page_between(), limit_and_hostile_lengths(), P, random_calls_match_a_page_map(), remove_splits_and_refuses(), Span, Window (+5 more)

### Community 107 - "scripts/build.sh (Image + Image.lz4, header-checked)"
Cohesion: 0.67
Nodes (3): scripts/build.sh (Image + Image.lz4, header-checked), tools/check-image.py (Image header/relocation checker), rust-toolchain.toml (pinned toolchain)

### Community 109 - ".new"
Cohesion: 0.14
Nodes (31): Ext2, find(), image(), mount(), mount_bytes(), pattern(), read_at(), root() (+23 more)

### Community 111 - "SpinLock"
Cohesion: 0.14
Nodes (15): allocfail(), deadlock_a_then_b(), deadlock_b_then_a(), HOLDING, LOCK_A, LOCK_B, run(), soak() (+7 more)

### Community 112 - "Image"
Cohesion: 0.29
Nodes (6): UnsupportedType, Image, parse(), RelaTable, Relocations, Segment

### Community 113 - "Attributes"
Cohesion: 0.31
Nodes (15): check_unmapped(), clear_leaf(), decode_leaf(), entry_size(), index(), is_canonical(), is_leaf(), leaf_descriptor() (+7 more)

### Community 114 - "Pid"
Cohesion: 0.13
Nodes (4): Process, Pid, Finished, Table<P, S, T, M>

### Community 115 - "Tid"
Cohesion: 0.11
Nodes (23): Name, .UNKNOWN, Tid, list(), current(), Memory, Forked, Kernel (+15 more)

### Community 116 - "memory.rs"
Cohesion: 0.09
Nodes (26): BOOT_INFO, BootInfo, dtb_slice(), __image_end, kcore_boot_main(), kernel_main(), MAX_DTB_SIZE, banner() (+18 more)

### Community 117 - "main"
Cohesion: 0.27
Nodes (21): after(), all_asleep(), apart(), condvar(), end(), errors(), fork(), gap() (+13 more)

### Community 118 - "mmio/src/mock.rs"
Cohesion: 0.12
Nodes (17): D1: a documented driver contract and a template (done), D2.7: virtio drivers can be removed and bound again (size M, done), D2.8: device classes for the rest (size S, done), D2: kernel-side driver API (done), D3: clock, reset, regulator, GPIO, pinctrl and power-domain APIs (size L), Decisions (2026-12-27), Driver framework and Linux-parity plan, How each step is done (+9 more)

### Community 119 - "BitmapAllocator<'a>"
Cohesion: 0.13
Nodes (17): a_free_unit_inside_a_wrong_free_is_named(), alignment_and_contiguity(), alloc_free_round_trip(), allocator(), BitmapAllocator<'a>, double_free_and_bad_reserve_are_rejected(), Error, NotAllocated (+9 more)

### Community 120 - "bars_are_sized_and_placed"
Cohesion: 0.11
Nodes (20): a_directory_over_one_mebibyte_is_not_supported(), a_hostile_directory_of_one_mebibyte_costs_a_bounded_number_of_requests(), a_read_takes_a_bounded_number_of_requests(), content(), every_boundary_of_the_block_map(), File, FILE, hostile() (+12 more)

### Community 121 - "History Timelines: Jolla"
Cohesion: 0.13
Nodes (24): EC_DABT_CURRENT, SPSR_EL0T, USER_BASE, USER_TOP, copy_from_user(), enter_user(), Fault, kcore_copy_from_user() (+16 more)

### Community 122 - "IrqError"
Cohesion: 0.14
Nodes (11): MmuError, AlreadyEnabled, FrameOverlap, NoEarlyPool, NoGranule4K, NoHeapMemory, NoHeapMetadata, NoRootTable (+3 more)

### Community 123 - "trace.rs"
Cohesion: 0.25
Nodes (7): MAX_CPUS, ENABLED, Entry, last(), Ring, RINGS, SLOTS

### Community 124 - "Q19 — Evidence-based milestone roadmap for one developer"
Cohesion: 0.12
Nodes (15): Documented comparable timelines (dates from sources; intervals are plain arithmetic = class F), Evidence ledger (Cited Findings), Gaps, Gaps, Inferences, Inferences (class F, labeled), Milestone table (with evidence), Q19 — Evidence-based milestone roadmap for one developer (+7 more)

### Community 125 - "Reliability, energy and performance: architecture research (phase 1)"
Cohesion: 0.11
Nodes (18): 1.1 Implemented and tested (QEMU), 1.2 Implemented but insufficiently tested, 1.3 Designed but not implemented, 1.4 Hardware-dependent and unverified, 1. Architecture inventory, 2. The baseline: which comparisons mean something, 3. Deliverable A: the 15 most important architectural risks, 4. Deliverable B: comparison of techniques (+10 more)

### Community 126 - "4. Deliverable 2: ranked new scenarios"
Cohesion: 0.12
Nodes (16): 10. MEM-003: allocator properties, Miri and bounded model checking (now, host), 11. SCH-002: SMP wake-up and sleep race stress (now), 12. MEM-002: stack overflow behaviour (user now; kernel blocked), 13. EXC-002: kernel panic and diagnostic capture (now, destructive), 14. PRF-001: benchmark v2: distributions, tail latency, footprint, instruction counts (now), 15. HW-002: caches and memory ordering on real cores (HVF only; device later), 1. TMR-001: sleep-latency sweep with phase control (now), 2. SYS-001: syscall ABI and pointer-boundary robustness (now) (+8 more)

### Community 127 - "bars_are_sized_and_placed"
Cohesion: 0.31
Nodes (3): bars_are_sized_and_placed(), Capabilities, capability_lists_are_walked_and_loops_stop()

### Community 128 - "IrqError"
Cohesion: 0.11
Nodes (16): gic_error(), IrqError, BadSpecifier, Gic, InHandler, InUse, NoRedistributor, NoRedistributorForCpu (+8 more)

### Community 129 - "Key"
Cohesion: 0.11
Nodes (13): Exec, Alone, Ended, Wait, Key, Left, Exec, Last (+5 more)

### Community 130 - "RamDisk"
Cohesion: 0.09
Nodes (3): check_request(), RamDisk, TestDisk

### Community 131 - "IommuError"
Cohesion: 0.13
Nodes (14): Cited Findings (evidence ledger, Q5), Cited Findings (evidence ledger, Q6), Gaps (Q5), Gaps (Q6), Inferences (Q5), Inferences (Q6), Pixel 6 Pro (raven / GS101): debug UART access (Q5) and boot chain and bootloader restrictions (Q6), Q5: Is there an official, documented method to get a debug serial console on Pixel 6 Pro (raven)? What is official and what is only community reverse engineering? (+6 more)

### Community 132 - "Q6: What is the full documented boot process for Pixel 6 Pro, and what restricts custom kernels on it?"
Cohesion: 0.14
Nodes (13): 0. Exact versions checked, 1. Research matrix, 2. Evidence ledger, 3.1 Firmware (Q2), 3.2 GPU (Q3), 3.3 Modem (Q4), 3. Summary tables, 4. Unknowns and what would resolve them (+5 more)

### Community 133 - "rtc.rs"
Cohesion: 0.14
Nodes (13): 0. Ключевые выводы (только то, что подтверждено ниже), 1. Research matrix, 2. Evidence ledger, 3.1 Определение «primarily written in Rust» (рабочее, класс F), 3.2 Сравнительная таблица (Q7), 3.3 Лестница смартфонных достижений (Q8), 3. Сравнение, 4. Smartphone search log (Q8) (+5 more)

### Community 134 - "timeline.rs"
Cohesion: 0.29
Nodes (8): mark(), MAX, print(), record(), since_entry_us(), snapshot(), Timeline, TIMELINE

### Community 137 - "parse.rs"
Cohesion: 0.18
Nodes (25): a_file_cut_at_any_length_is_refused(), a_source_that_fails_gives_its_own_error_at_every_read(), any_buffer_of_an_entry_or_more_gives_every_relocation(), Builder, dynamic(), each_relocation_is_read_once_and_checked_as_it_is_used(), loadable_segments_are_capped(), many() (+17 more)

### Community 138 - "10. Полный реестр источников"
Cohesion: 0.15
Nodes (13): 10.10 История и сроки (вопросы 15–16), 10.11 Право и лицензии (вопросы 17–18) и ресурсы (вопрос 20), 10.12 Не открытые, заблокированные и известные только по сниппетам источники (не используются как доказательство), 10.1 Ядро Linux (torvalds/linux.git, v7.4-rc7 @ 21eda3ea57c5, и GitHub-зеркало), 10.2 Рассылки, конференции, СМИ о ядре, 10.3 Google / AOSP: документация и исходники, 10.4 GPU, модем, производители, 10.5 Rust-ОС (вопросы 7–8) (+5 more)

### Community 139 - "Q7–Q8: ОС, написанные преимущественно на Rust, и Rust-ОС на реальных смартфонах"
Cohesion: 0.12
Nodes (17): Android kernels: not covered yet, Benchmarks: this kernel against Linux, Comparing two versions of this kernel, Corrected comparison, 2026-12-28, D2.7 (removable virtio drivers), 2026-12-27, F3 (context switch), 2026-12-28, F4 (searching for free memory), 2026-12-28, F5 (copies to and from programs), 2026-12-28 (+9 more)

### Community 140 - "Pl061<I>"
Cohesion: 0.15
Nodes (13): linux_version, rebuild_linux, repeat, default, description, on, workflow_dispatch, default (+5 more)

### Community 141 - "tests/engine.rs"
Cohesion: 0.19
Nodes (16): a_node_added_under_a_failed_supplier_is_skipped(), a_second_run_probes_only_added_nodes(), a_supplier_is_removed_after_and_rebound_before_its_consumer(), absent_devices_block_dependents_but_are_healthy(), an_optional_supplier_in_use_is_not_removed(), clock(), cycles_are_reported_not_probed(), diamond_probes_in_dependency_order_with_waves() (+8 more)

### Community 142 - "Condvar"
Cohesion: 0.12
Nodes (14): FILLED, GATE, LOCK, makes(), plain(), ROOM, takes(), waits_at_gate() (+6 more)

### Community 143 - ".new"
Cohesion: 0.08
Nodes (17): ArgBlock, ArgError, DoesNotFit, NoMemory, Nul, TooLong, TooMany, Unterminated (+9 more)

### Community 144 - "sched/src/watchdog.rs"
Cohesion: 0.12
Nodes (11): counts_to_ms(), MIN_MS, ms_to_counts(), parse(), Setting, Ms, Off, stalled_for() (+3 more)

### Community 146 - "10. Полный реестр источников"
Cohesion: 0.08
Nodes (25): AT, BEFORE, BOUNDARY, byte(), COLOR, CONSTANT, DATA, FPCR (+17 more)

### Community 147 - "Rect"
Cohesion: 0.13
Nodes (3): CpuInterface, dispatch(), SysregCpuInterface

### Community 148 - "Bar"
Cohesion: 0.50
Nodes (4): BarKind, Io, Memory32, Memory64

### Community 149 - "execer.rs"
Cohesion: 0.14
Nodes (23): basic(), basic_child(), Block, COLOR, eagain(), enomem(), errors(), fb() (+15 more)

### Community 151 - "BootCell"
Cohesion: 0.15
Nodes (9): ATOMICS, BootCell, MAX_WAIT, SPINS_PER_CHECK, WAIT_LIMIT, PHANDLE, REGS, FREQUENCY (+1 more)

### Community 152 - "Benchmarks: this kernel against Linux"
Cohesion: 0.18
Nodes (11): 1. Shape: a framekernel, 2. Boot path (implemented), 3. Memory management (K2, implemented), 3b. Threads and scheduling (K5, implemented), 3c. User space (K6, implemented), 3d. Devices and DMA (K7, implemented), 3e. DMA isolation (K8, implemented), 4. Hardware abstraction and drivers (+3 more)

### Community 153 - "bench-compare.py"
Cohesion: 0.20
Nodes (9): collect(), main(), parse(), quartiles(), span(), split(), spread(), verdict() (+1 more)

### Community 154 - "main"
Cohesion: 0.21
Nodes (26): after(), again(), basic(), causes(), churn(), end(), Entry, errors() (+18 more)

### Community 155 - "Config"
Cohesion: 0.11
Nodes (15): CLASS, devices(), is_present(), paths(), PENDING_PRESS, read(), ReadError, NoDevice (+7 more)

### Community 156 - "Kernel architecture"
Cohesion: 0.15
Nodes (4): disk(), disk_id(), screen(), main()

### Community 157 - "Pid"
Cohesion: 0.16
Nodes (23): bytes_written(), is_waiting(), kill(), Pid, reap(), release_framebuffer(), status(), thread_count() (+15 more)

### Community 158 - "test-qemu.sh"
Cohesion: 0.25
Nodes (10): check(), fatal_case(), layout(), log_has(), median(), power_key(), rebound_keys(), session() (+2 more)

### Community 159 - "Fdt<'a>"
Cohesion: 0.21
Nodes (17): identity_map_uses_blocks_and_pages(), map_new_leaves_an_occupied_range_untouched(), map_new_maps_what_map_maps(), map_new_refuses_an_identical_mapping_and_keeps_it(), map_new_takes_back_everything_at_every_failed_table_allocation(), map_new_takes_back_pages_before_a_block_over_an_empty_table(), new_root(), one_gib_block_when_aligned() (+9 more)

### Community 160 - "Relative"
Cohesion: 0.24
Nodes (7): Relative, a_huge_addend_wraps_instead_of_overflowing(), Broken, load(), load_from(), relocations(), Watched

### Community 161 - "TrapFrame"
Cohesion: 0.15
Nodes (16): before_user_return(), Esr, fatal(), kcore_exception_entry(), record_fatal(), stack_overflow(), TrapFrame, Resolved (+8 more)

### Community 162 - "Kernel stack guard pages (F3)"
Cohesion: 0.29
Nodes (6): Before and after (R3), Cost (QEMU TCG, 4 CPUs, 5 interleaved pairs, medians; the phone is not measured), Design, Kernel stack guard pages (F3), Limits, Verification

### Community 163 - "fuzz.rs"
Cohesion: 0.14
Nodes (15): BLOCK, every_changed_byte_gets_an_answer(), le32(), metadata(), REQUESTS, run(), STRIDE, BLOCK (+7 more)

### Community 164 - "aspace.rs"
Cohesion: 0.05
Nodes (47): copy_to_user(), ADDRESS, BATCH_PAGES, Body, check_pages(), COLD, COMPLETED, COPIES (+39 more)

### Community 165 - "conventions.rs"
Cohesion: 0.10
Nodes (19): Aligned, block_scenarios(), child(), elapsed_ns(), main(), O_DIRECT, process_scenarios(), raw_syscall() (+11 more)

### Community 166 - ".io"
Cohesion: 0.22
Nodes (15): call(), call3(), Conduit, Hvc, Smc, cpu_on(), CPU_ON, PSCI_VERSION (+7 more)

### Community 168 - "MmioRegion"
Cohesion: 0.16
Nodes (4): MmioRegion, MmioView, read64(), write8()

### Community 170 - "fork"
Cohesion: 0.22
Nodes (15): fnv1a(), fork(), is_pattern(), new_pipe(), pair(), pattern(), receive(), record() (+7 more)

### Community 172 - "Next-generation test plan"
Cohesion: 0.20
Nodes (9): Controls, Cost, Not done, and limits, Planted-bug controls, Report from the induced masked loop (`-smp 2`, `watchdog=200`), Soft watchdog (F4), Verification, What it does (+1 more)

### Community 173 - "linux-kernel"
Cohesion: 0.20
Nodes (9): A.1 Evidence ledger, A.2 How the GS101 facts constrain the architecture (F), A.3 Options compared (F, with evidence pointers), A.4 Testing strategy evidence, A. Rust driver architecture, B.1 Facts, B.2 Which questions REA can and cannot answer (F), B. REA (Reverse Engineer Anything) (+1 more)

### Community 174 - "block_tests"
Cohesion: 0.20
Nodes (9): 1. Design an optimized boot system, 2. Build independently engineered drivers for each supported device, 3. Determine where we can outperform Google's implementation, 4. Research a modern Rust driver architecture, 5. Use REA for evidence-driven hardware and software investigation, 6. Produce an actionable engineering plan, Original brief (verbatim), RESEARCH TRACK 2: Faster Boot System and Independently Engineered Device Drivers (+1 more)

### Community 175 - "SpawnError"
Cohesion: 0.07
Nodes (34): Descriptors, Object, Console, File, admit(), attrs_for(), console_files(), Entry (+26 more)

### Community 176 - "get"
Cohesion: 0.13
Nodes (22): claims(), count(), exec_after(), execs(), fp_hold(), get(), line_up(), local() (+14 more)

### Community 177 - "DmaMemory"
Cohesion: 0.06
Nodes (10): NoAlloc<M>, check_range(), DmaAllocator, DmaMemory, misaligned_panics(), offset_overflow_panics(), overrun_panics(), PAGE_ALIGN (+2 more)

### Community 179 - "Progress"
Cohesion: 0.11
Nodes (19): 1. P3.4, pipes (done, not pushed), 2. P3.5, signals, 3. Finish P3, 4. P4, users and permissions (medium), 5. P5, networking (large), 6. Pixel 6 Pro: D3, P6 and V3 to V10, Finished: corrected benchmarks, Finished: faster context switch (+11 more)

### Community 180 - "Overflow checks and allocation-failure policy (F5)"
Cohesion: 0.17
Nodes (11): 1. Integer overflow (R10), 2. Allocation failure (R9), Audit, Cost, Limits, Overflow checks and allocation-failure policy (F5), Planted-bug controls, Policy (+3 more)

### Community 183 - "Overflow checks and allocation-failure policy (F5)"
Cohesion: 0.22
Nodes (8): 1.1 Components and buses (from `gs101-raven-camera.dtsi`, `gs101-isp.dtsi`), 1.2 Who programs what: LWIS + proprietary HAL, 1. Camera architecture (the brief's specific question), 2. Hardware inventory and driver availability, 3. Facts that change the plan (F), 4. Gaps, Sources and method, Track 2, part 2: Pixel 6 Pro hardware inventory, camera architecture, driver availability

### Community 184 - "Documentation"
Cohesion: 0.23
Nodes (15): basic(), churn(), exec_rounds(), files(), forker_registers(), framebuffer(), hammer_set(), heap() (+7 more)

### Community 185 - "NodeId"
Cohesion: 0.08
Nodes (22): Entry, Graph, Graph<T>, NodeId, Outcome, Absent, Bound, Cycle (+14 more)

### Community 186 - "Driver framework: investigation"
Cohesion: 0.22
Nodes (9): linux-kernel, name, outputs, permissions, runs-on, timeout-minutes, reused, permissions (+1 more)

### Community 189 - "fstest/thread.rs"
Cohesion: 0.15
Nodes (31): killed(), ASLEEP, churn(), end(), end_asleep(), END_MS, last(), last_awake() (+23 more)

### Community 190 - "src/pipe.rs"
Cohesion: 0.08
Nodes (16): Block, TryArc, TryArc<T>, CHUNK, READER, WRITER, by_page(), new() (+8 more)

### Community 191 - "ProbeError"
Cohesion: 0.21
Nodes (8): ProbeError, Absent, Failed, TimedOut, no_psci(), Probe, probe_instance(), secondary_uart()

### Community 192 - "interleaving_tests.rs"
Cohesion: 0.20
Nodes (17): a_futex_waiter_is_told_to_leave_and_leaves_no_record(), a_futex_waiter_that_gives_up_knows_whether_it_was_chosen(), a_futex_wakes_the_longest_waiting_at_that_address_only(), a_kill_beats_an_exec_that_waits(), a_taken_child_is_found_by_one_and_both_outcomes_wake_the_others(), a_thread_that_has_not_run_looks_for_itself(), ADDRESSES, exec_waits_for_the_others_and_a_second_one_loses() (+9 more)

### Community 193 - "proctable/src/tests.rs"
Cohesion: 0.22
Nodes (19): a_child_is_waited_for_once_and_only_by_its_parent(), a_finish_before_or_after_the_watch_wakes_nobody(), a_finished_process_cannot_finish_or_be_killed_again(), a_full_table_refuses_and_pids_are_not_reused(), a_kernel_child_stays_until_reaped(), a_parent_that_finishes_takes_its_finished_children_and_orphans_the_rest(), a_registered_waiter_is_returned_when_a_child_finishes(), a_waiter_for_one_child_woken_by_another_registers_again() (+11 more)

### Community 194 - "Removing and rebinding virtio drivers (D2.7)"
Cohesion: 0.25
Nodes (7): Boot arguments, Fatal faults: policy, report and event ring (task F1), Limits, The event ring, The report, Verification, What changed

### Community 195 - "First boot on the Pixel 6 Pro (experiment E3 / V3)"
Cohesion: 0.25
Nodes (8): Adding a document, design, Documentation, guides, plans, research, Step and task IDs, testing

### Community 196 - "Track 2, part 1: Pixel 6 Pro boot chain, what can be replaced, and how boot time is measured"
Cohesion: 0.25
Nodes (7): Beyond drivers, Decision on loadable modules, Driver framework: investigation, Gaps against Linux's driver model, How a driver works today, What is good, What was read

### Community 197 - "2. Методология и границы исследования"
Cohesion: 0.25
Nodes (8): env, GH_REPO, GH_TOKEN, LINUX_VERSION, REBUILD, REPEAT, REUSED, env

### Community 198 - "3. Pixel 6 Pro: таблица поддержки"
Cohesion: 0.36
Nodes (8): steps, steps, id, if, name, run, uses, working-directory

### Community 199 - "Error"
Cohesion: 0.14
Nodes (14): Blk, Error, BadLength, BadStatus, Broken, Busy, DeviceFailed, IoError (+6 more)

### Community 200 - "gpio.rs"
Cohesion: 0.25
Nodes (6): Pl061, DtDriver, CONTROLLERS, Gpio, GpioKeys, KEY_POWER

### Community 201 - "virtio-blk/src/lib.rs"
Cohesion: 0.10
Nodes (18): CFG_CAPACITY, DATA, DEVICE_ID, F_FLUSH, F_RO, FALLBACK_SECTORS, HEADER, MAX_SECTORS (+10 more)

### Community 202 - ".node_at"
Cohesion: 0.27
Nodes (6): align4(), Children<'a>, cstr(), NodeIter<'a>, Property, PropIter<'a>

### Community 203 - "Results"
Cohesion: 0.13
Nodes (46): alloc_failure_tests(), block_class_test(), block_tests(), devgraph_test(), device_tests(), disk_pattern(), disk_probe_undo_test(), disk_rebind_test() (+38 more)

### Community 204 - "TestDisk"
Cohesion: 0.15
Nodes (15): a_caller_that_cannot_sleep_leaves_the_reader_alone(), a_reader_takes_the_place_of_the_sleeping_one(), a_reader_that_leaves_clears_only_its_own_slot(), Class, EV_ABS, EV_KEY, EV_REL, EV_SYN (+7 more)

### Community 205 - "C. Ranked findings"
Cohesion: 0.26
Nodes (5): BitmapAllocator, alignment_and_accounting(), GRANULE, Heap, Heap<'a>

### Community 206 - "CountdownTimer<I>"
Cohesion: 0.21
Nodes (19): checksum(), drain(), errors(), fnv1a(), FNV_OFFSET, is_pattern(), KERNEL, large_reads() (+11 more)

### Community 207 - "1. Краткое резюме"
Cohesion: 0.29
Nodes (7): Disk (task A), Display (task B), Driver trait, Input (task C), Ownership, Removing and rebinding virtio drivers (D2.7), Tests

### Community 208 - "First boot on the Pixel 6 Pro (experiment E3 / V3)"
Cohesion: 0.29
Nodes (7): 1. Packaging (host only, measured 2026-12-26), 2. What you need before touching the phone, 3. Procedure (sourced, never run on this phone), 4. Checklist: what each outcome tells you, 5. Debugging a silent kernel, 6. Not in scope for E3, First boot on the Pixel 6 Pro (experiment E3 / V3)

### Community 209 - "bench.yml"
Cohesion: 0.33
Nodes (6): Checklist before a pull request, Limits today, Pitfalls, Recipe, Rules, Writing a driver

### Community 210 - "Policy"
Cohesion: 0.29
Nodes (6): Evidence ledger, Gaps, Measurement procedures for the stock baseline (to be run by the device owner; nothing was run in this research), Takeaway, Track 2, part 1: Pixel 6 Pro boot chain, what can be replaced, and how boot time is measured, What a custom OS can and cannot change (F, from the ledger)

### Community 211 - "multi_disk_test"
Cohesion: 0.29
Nodes (7): 2.1 Дата отсечения и проверенные снимки, 2.2 Как устанавливался статус, 2.3 Классы доказательств, 2.4 Ограничения доступа и исполнения, 2.5 Межзаметочные противоречия и их обработка, 2.6 Итоги финальной проверки (этап E брифа), 2. Методология и границы исследования

### Community 212 - "failed_probes"
Cohesion: 0.29
Nodes (7): 3.1 Поддержка подсистем в mainline v7.4-rc7 (вопрос 1), 3.2 Проприетарные прошивки и распространение (вопрос 2), 3.3 GPU GS101: Panfrost и Panthor (вопрос 3), 3.4 Интерфейс модема Exynos 5123 (вопрос 4), 3.5 Отладочный UART (вопрос 5), 3.6 Цепочка загрузки и ограничения (вопрос 6), 3. Pixel 6 Pro: таблица поддержки

### Community 213 - "Rng"
Cohesion: 0.29
Nodes (7): with, if-no-files-found, key, name, path, restore-keys, retention-days

### Community 214 - "align_down"
Cohesion: 0.08
Nodes (19): bind(), BindError, Block, Display, Input, Binding, Mmio, Pci (+11 more)

### Community 215 - "7. Практическая дорожная карта (вопрос 19)"
Cohesion: 0.33
Nodes (5): Behaviour, Limits, Measurement (ENR-001, QEMU TCG, 4 CPUs), Tickless idle (F2), Verification

### Community 216 - "plan.rs"
Cohesion: 0.19
Nodes (12): check_range(), map(), map_new(), MapError, Conflict, ExecutableDevice, OutOfRange, OutOfTables (+4 more)

### Community 217 - "rtc.rs"
Cohesion: 0.24
Nodes (6): alarm_in(), alarms(), now(), Rtc, SYSTEM, system()

### Community 218 - "Mapped"
Cohesion: 0.33
Nodes (5): 8.1 Последовательность обучения [F — выведено из покрытия тем, а не из источника], 8.2 Таблица ресурсов, 8. Рекомендуемые ресурсы (вопрос 20), 9. Сводная таблица неизвестных, Pixel 6 Pro загружает mainline, но ещё не становится телефоном

### Community 219 - "qmon.py"
Cohesion: 0.33
Nodes (6): 1. Краткое резюме, Наиболее существенные подтверждённые блокеры, Что зависит от проверки на устройстве, Что остаётся неизвестным, Что технически установлено, Что требует юридической оценки

### Community 220 - "make-initramfs.py"
Cohesion: 0.33
Nodes (6): 4.1 Существующие Rust-ОС (вопрос 7), 4.2 Rust-ОС на реальных смартфонах (вопрос 8), 4.3 Исследовательские статьи о ядрах на Rust (вопрос 9), 4.4 Rust-for-Linux в mainline (вопрос 10), 4.5 Данные о безопасности памяти: Rust против C/C++ (вопрос 11), 4. Rust-ОС и исследования ядер на Rust

### Community 221 - "UnmapError"
Cohesion: 0.33
Nodes (5): concurrency, cancel-in-progress, group, jobs, name

### Community 223 - "check-image.py"
Cohesion: 0.40
Nodes (5): 6.1 Исторические мобильные ОС: пять разных исходов (вопрос 15), 6.2 Сроки, команды и вехи повседневного использования (вопрос 16), 6.3 Правовые риски интерфейса в стиле iOS (вопрос 17), 6.4 Лицензирование Android/AOSP, Linux, vendor-кода, HAL и прошивок (вопрос 18), 6. Исторический опыт и правовые ограничения

### Community 224 - "emit"
Cohesion: 0.40
Nodes (5): 7.1 О сроках: ни одна заметка не подтверждает длительность для одного разработчика, 7.2 Продемонстрированные вехи с датами, 7.3 Предлагаемые вехи (это не продемонстрированный путь для raven), 7.4 Proof of concept против безопасной ежедневной ОС, 7. Практическая дорожная карта (вопрос 19)

### Community 225 - "kstack_tests"
Cohesion: 0.40
Nodes (5): name, needs, runs-on, timeout-minutes, bench

### Community 226 - "bench-qemu.sh"
Cohesion: 0.40
Nodes (5): env, CARGO_INCREMENTAL, CARGO_TERM_COLOR, DEFAULT_LINUX_SHA256, DEFAULT_LINUX_VERSION

### Community 227 - "sleep-analyze.py"
Cohesion: 0.43
Nodes (3): main(), parse(), pct()

### Community 228 - "kernel/src/fs.rs"
Cohesion: 0.18
Nodes (11): Attributes, .DEVICE, .KERNEL_DATA, .KERNEL_RODATA, .KERNEL_TEXT, .USER_DATA, .USER_RODATA, .USER_TEXT (+3 more)

### Community 229 - "VirtioBlk<T, M>"
Cohesion: 0.19
Nodes (4): an_abandoned_request_resets_the_device(), reads_whole_sectors(), VirtioBlk<T, M>, writes_reach_the_disk_and_read_back()

### Community 230 - "Event"
Cohesion: 0.18
Nodes (10): Event, event(), Irq, Panic, Sleep, Stopped, Switch, Syscall (+2 more)

### Community 231 - "ZoneError"
Cohesion: 0.07
Nodes (27): clock_frequency(), clock_ticks(), close(), display_info(), dup(), fb_flush(), fb_map(), fill_rect() (+19 more)

### Community 232 - "gic_cpu.rs"
Cohesion: 0.33
Nodes (5): enable_group1(), enable_system_registers(), end_of_interrupt(), isb(), send_sgi1()

### Community 233 - "writes_reach_the_disk_and_read_back"
Cohesion: 0.23
Nodes (9): a_full_queue_drops_and_counts_and_never_grows(), devices_are_listed_in_order_and_ids_are_not_reused(), Fake, Id, one(), only_the_last_removal_wakes_the_reader(), queued_events_are_delivered_in_order_up_to_max(), queued_events_survive_the_last_removal() (+1 more)

### Community 234 - "5. Архитектура мобильной ОС"
Cohesion: 0.50
Nodes (4): 5.1 Микроядра и монолитные ядра (вопрос 12), 5.2 iOS и Android: безопасность и энергоменеджмент (вопрос 13), 5.3 Открытые мобильные UI-стеки (вопрос 14), 5. Архитектура мобильной ОС

### Community 235 - "Threads, futexes, pipes and signals (P3)"
Cohesion: 0.15
Nodes (13): Decisions (2026-12-27: all as recommended), Goal, Not included, Order, P3.0: load programs piece by piece, P3.1: address space for several threads, P3.2: threads, P3.3: futexes (+5 more)

### Community 236 - "bench-versions.sh"
Cohesion: 0.80
Nodes (4): boot(), build(), remove_tree(), bench-versions.sh script

### Community 237 - "Node"
Cohesion: 0.22
Nodes (4): Node, NodePath, phandle_list(), PropIter

### Community 238 - "ordering"
Cohesion: 0.31
Nodes (4): DEPTH, KEEP_GOING, recurse(), thread()

### Community 239 - "align_down"
Cohesion: 0.29
Nodes (15): errors(), hang(), KERNEL, killed(), expect!, main(), MOST, orphans() (+7 more)

### Community 240 - "block_requests_stay_inside_their_regions"
Cohesion: 0.21
Nodes (6): driver_crates(), drivers_dir(), every_driver_forbids_unsafe_code(), every_driver_has_host_tests(), every_driver_is_a_workspace_member(), every_driver_uses_the_workspace_lints_and_not_the_trusted_core()

### Community 244 - "fill_write_pattern"
Cohesion: 0.21
Nodes (5): Class<R>, Poll, NoDevice, Ready, Sleep

### Community 245 - "Programs from disk: spawn, wait, exec, fork (P2)"
Cohesion: 0.15
Nodes (13): Arguments and names, exec, fork, init, Kernel heap, Loading, Parents, wait and removal, Placement (+5 more)

### Community 246 - "Words"
Cohesion: 0.22
Nodes (10): CHILDREN, FOUND, MOST, Pages, PIDS, REPORTS, SHARED, TOPS (+2 more)

### Community 247 - "Address"
Cohesion: 0.16
Nodes (14): is_online(), kcore_secondary_main(), kernel_secondary_main(), ONLINE, SECONDARIES_STARTED, SecondaryBoot, STACK_PAGES, start_cpu() (+6 more)

### Community 249 - "println"
Cohesion: 0.25
Nodes (7): full(), main(), digits(), main(), push(), main(), tpidr()

### Community 250 - "Region"
Cohesion: 0.25
Nodes (8): Benefits, risks and decisions for each item, Considered and rejected for now, E. Roadmap, Phase 0. Trustworthy measurements, Phase 1. High-confidence, contained, Phase 2. Data structures, Phase 3. Architecture and compiler, Phase 4. Research

### Community 251 - "be32"
Cohesion: 0.15
Nodes (10): be32(), Error, BadLayout, BadMagic, Truncated, UnsupportedVersion, InterruptMap<'a>, Interrupts (+2 more)

### Community 252 - "ext2-common.sh"
Cohesion: 0.36
Nodes (7): make-root-image.sh script, ext2_content(), ext2_fixed(), find_e2fsprogs(), ext2-common.sh script, image(), make-ext2-images.sh script

### Community 253 - "fault.rs"
Cohesion: 0.09
Nodes (19): CELL_ID0, decodes_ids(), DESIGNER_ARM, expect(), fake_id(), id_word(), identify(), PERIPH_ID0 (+11 more)

### Community 254 - "cross_child"
Cohesion: 0.22
Nodes (9): atomics(), cross(), cross_child(), end_of(), expected(), Store, Stp, Str (+1 more)

### Community 255 - "fail"
Cohesion: 0.22
Nodes (16): adds(), changes_in_gap(), fail(), get(), joins_too(), leaves_words(), left_by(), Random (+8 more)

### Community 256 - "Files from disk, read-only (P1)"
Cohesion: 0.22
Nodes (9): crates/fs/ext2, crates/vfs, Disk requests per call, Files from disk, read-only (P1), Kernel, Shape, System calls, Tasks (+1 more)

### Community 257 - "Pages"
Cohesion: 0.28
Nodes (9): BIG, BUFFER, CROSS, DIRECTORY, FEW, PAGE, Pages, STAT (+1 more)

### Community 258 - "word"
Cohesion: 0.20
Nodes (9): data_holds(), holds_all(), isolation(), level(), oom_fork(), Pages<N>, word(), write_all() (+1 more)

### Community 259 - "main"
Cohesion: 0.40
Nodes (5): UserFault, Exception, OutOfMemory, 9. Repository evidence still needed, user_fault()

### Community 260 - "C. Ranked findings"
Cohesion: 0.15
Nodes (13): C.1 Defects (wrong or misleading, not merely slow), C.2 Performance findings, C.3 Examined and accepted: bounded, no change recommended, C. Ranked findings, F1. Directory listing rereads the block for every entry, F2. File reads repeat metadata requests, F3. Context-switch regression, F4. Bitmap search examines used units one at a time (+5 more)

### Community 261 - "Algorithmic complexity and performance audit of the Rust kernel"
Cohesion: 0.25
Nodes (6): B. Scope and coverage, Coverage, Environment, Statements in the request that were checked, entry(), main()

### Community 262 - ".new"
Cohesion: 0.18
Nodes (11): a_device_that_needs_a_reset_fails_the_request(), a_failed_initialisation_leaves_the_device_reset(), a_smaller_buffer_does_when_memory_is_fragmented(), allocation_failure_is_an_error_not_a_panic(), bad_requests_never_reach_the_device(), disk(), NotABlockDevice, Fragmented (+3 more)

### Community 263 - "fresh.rs"
Cohesion: 0.29
Nodes (8): raw_call(), Sweep, sys_sweep(), BSS, check(), DATA, fresh_main(), Registers

### Community 264 - "TableMemory"
Cohesion: 0.33
Nodes (5): clean_dcache(), dcache_line(), invalidate_dcache(), phys_to_virt(), PhysTables<A>

### Community 266 - "irq.rs"
Cohesion: 0.43
Nodes (5): are_masked(), DAIF_I, disable(), enable(), without_interrupts()

### Community 267 - "wc.rs"
Cohesion: 0.26
Nodes (6): copy(), failed(), main(), count(), failed(), main()

### Community 268 - "Verification record: sleep deadlines, SYS-001, SCH-003, FUZ-001, SCH-001"
Cohesion: 0.40
Nodes (4): Limits of this evidence, The tests, Verification record: sleep deadlines, SYS-001, SCH-003, FUZ-001, SCH-001, What was found

### Community 269 - "Output"
Cohesion: 0.18
Nodes (8): Console, Output, .ROOM, write_all(), write(), write_raw(), write_to(), write_to_raw()

### Community 270 - "Policy"
Cohesion: 0.33
Nodes (6): Policy, Auto, Halt, Legacy, PowerOff, Reset

### Community 271 - "parse.rs"
Cohesion: 0.33
Nodes (8): assert_safe(), boundary(), byte_flips_in_a_real_header_are_harmless(), iterations(), mutate(), Rng, structure_aware_mutations_never_panic_hang_or_yield_an_unsafe_image(), the_oracle_rejects_images_the_loader_must_never_see()

### Community 272 - "close"
Cohesion: 0.33
Nodes (9): close(), closes(), own_reader(), own_writer(), Random, reach(), read_full(), reads_numbers() (+1 more)

### Community 273 - "Address"
Cohesion: 0.25
Nodes (4): Address, addresses_follow_the_ecam_and_rid_layouts(), enumerate(), enumeration_finds_functions_and_skips_empty_slots()

### Community 274 - "large.rs"
Cohesion: 0.28
Nodes (7): DATA, main(), REFS, TABLE, target(), word(), WORDS

### Community 276 - "Q9–Q11: Rust OS papers, Rust-for-Linux mainline status, Rust vs C/C++ memory-safety data"
Cohesion: 0.15
Nodes (12): 1. Research matrix, 2. Evidence ledger, 3. Paper table (Q9), 4. Rust-for-Linux mainline drivers (Q10), verified at v7.4-rc7 (commit 21eda3ea57c5), 5. Memory-safety metrics (Q11), 6. Unknowns / gaps, 7. Sources actually opened in this session, Paper details: measured results kept separate from interpretation (+4 more)

### Community 277 - "Next-generation test plan"
Cohesion: 0.50
Nodes (3): exit(), println!, panic()

### Community 278 - "enabled"
Cohesion: 0.29
Nodes (7): a_stream_reaches_only_what_its_context_maps(), dropping_the_driver_leaves_the_smmu_aborting(), enabled(), events_are_decoded_and_acknowledged(), reset_enables_with_every_stream_aborting(), streams_outside_the_table_and_stall_capable_smmus(), TestSmmu

### Community 279 - "Mapping"
Cohesion: 0.13
Nodes (13): apart(), zero(), exec(), exec_raw(), Mapping, spawn(), spawn_at(), spawn_joinable() (+5 more)

### Community 280 - "State"
Cohesion: 0.18
Nodes (8): Entry, State, Blocked, Exited, Runnable, Running, Sleeping, Thread

### Community 281 - "start_asleep"
Cohesion: 0.50
Nodes (4): Entry, start_asleep(), until(), woken()

### Community 282 - "devices.rs"
Cohesion: 0.07
Nodes (42): Unmanaged, Fdt, virtual_timer_cells(), Cmdline, add_function(), bind(), budget(), Devices (+34 more)

### Community 284 - "UnmapError"
Cohesion: 0.50
Nodes (4): UnmapError, InBlock, NotCanonical, NotMapped

### Community 287 - "getdents"
Cohesion: 0.29
Nodes (5): Dirent, Dirents, Dirents<'a>, getdents(), getdents_raw()

### Community 288 - "AtomicU32"
Cohesion: 0.40
Nodes (5): futex_wait(), futex_wait_raw(), futex_wake(), futex_wake_raw(), join()

### Community 289 - "spawner.rs"
Cohesion: 0.52
Nodes (6): errors(), KERNEL, expect!, main(), one(), UNMAPPED

### Community 290 - "run"
Cohesion: 0.35
Nodes (3): log(), run(), SleepAnalyze

### Community 291 - "shared"
Cohesion: 0.21
Nodes (7): Function, device(), device_id(), initialisation_and_notification_through_the_structures(), Layout, layout_is_read_from_the_capabilities(), Region

### Community 293 - "Typed kernel errors (F6 and F7, risk R8)"
Cohesion: 0.33
Nodes (6): Not done: what is still `&'static str`, Syscall boundary, The rule, Typed kernel errors (F6 and F7, risk R8), Verification, What is typed now

### Community 295 - "Next-generation test plan"
Cohesion: 0.20
Nodes (10): 0. What was inspected, 1. The seven existing benchmarks: what they establish, 2. The sleep discrepancy (investigation, with evidence and a falsifiable prediction), 3. Deliverable 1: coverage gap analysis, 5. Deliverable 3: the first five experiments, 6. Deliverable 4: plan for the sleep result and benchmark reliability, 7. Evidence base and how it applies, 8. Deliverable 5: gate before the first run on the Pixel 6 Pro (+2 more)

### Community 297 - "InputDevice"
Cohesion: 0.25
Nodes (3): InputDevice, first(), register()

### Community 298 - "T"
Cohesion: 0.22
Nodes (6): Inflight, Kind, Flush, Read, Write, VirtioBlk

### Community 299 - "sys_sweep"
Cohesion: 0.29
Nodes (3): FakeMemory, leaves(), TableMemory

### Community 300 - "Pixel 6 Pro: install, test, rollback (simplified)"
Cohesion: 0.33
Nodes (6): 0. Before touching the phone (Mac, safe), 1. Install (one-time unlock, then RAM boot), 2. Test (in order; stop at the first failure), 3. Rollback (least to most drastic), Pixel 6 Pro: install, test, rollback (simplified), Risks

### Community 302 - "Waiter"
Cohesion: 0.40
Nodes (3): an_unknown_id_wakes_nobody_even_with_no_device(), an_unreserved_queue_drops_instead_of_allocating(), no_device_and_nothing_queued()

### Community 303 - "Closed"
Cohesion: 0.29
Nodes (7): Closed, Reader, ReaderAfterData, SameReader, SameWriter, Writer, WriterAfterData

### Community 304 - "with_files"
Cohesion: 0.53
Nodes (5): add_object(), dup(), object(), remove_object(), with_files()

### Community 306 - "PageError"
Cohesion: 0.40
Nodes (5): PageError, InBlock, NotMapped, Occupied, Refused

## Knowledge Gaps
- **394 isolated node(s):** `NotWholeSectors`, `OutOfRange`, `ReadOnly`, `NotBound`, `TimedOut` (+389 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 2607 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **38 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `IrqCell` connect `thread.rs` to `vec`, `selftest.rs`, `input.rs`, `DT Node Navigation`, `timeline.rs`, `sched.rs`, `interrupts.rs`, `vfs/src/tests.rs`, `process.rs`, `BootCell`, `devices.rs`, `Config`, `iommu.rs`, `kernel/src/fs.rs`, `kstack.rs`, `aspace.rs`, `SpinLock`, `Disk`, `user_fault`, `GICv3 Driver Registers`, `me`, `src/pipe.rs`, `Pixel Hardware And Camera Inventory`, `gpio.rs`, `display.rs`, `thread.rs`, `IrqCell`, `rtc.rs`, `tick.rs`, `fstest/pipe.rs`, `displays.rs`, `Tid`?**
  _High betweenness centrality (0.053) - this node is a cross-community bridge._
- **Are the 5 inferred relationships involving `Tid` (e.g. with `.pick()` and `end_readers()`) actually correct?**
  _`Tid` has 5 INFERRED edges - model-reasoned connections that need verification._
- **What connects `NotWholeSectors`, `OutOfRange`, `ReadOnly` to the rest of the system?**
  _394 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `vec` be split into smaller, more focused modules?**
  _Cohesion score 0.08484848484848485 - nodes in this community are weakly interconnected._
- **Why does `Error` connect `vec` to `RamDisk`, `damage.rs`, `displays.rs`, `parse.rs`, `mod.rs`, `inode.rs`, `display.rs`, `.new`, `virtio/src/lib.rs`, `C. Ranked findings`, `mmio.rs`, `vfs/src/tests.rs`, `virtio/src/pci.rs`, `bars_are_sized_and_placed`, `pagetable.rs`, `queue.rs`, `files.rs`, `kernel/src/fs.rs`?**
  _High betweenness centrality (0.037) - this node is a cross-community bridge._
- **Are the 17 inferred relationships involving `Pid` (e.g. with `At` and `Process`) actually correct?**
  _`Pid` has 17 INFERRED edges - model-reasoned connections that need verification._
- **Should `smmu-v3/src/lib.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.02631578947368421 - nodes in this community are weakly interconnected._