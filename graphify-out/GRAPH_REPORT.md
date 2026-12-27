# Graph Report - wt-docs  (2026-12-27)

## Corpus Check
- 188 files · ~264,196 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 13 file(s) not represented in the graph (top: .s 5, (none) 4, .toml 3)

## Summary
- 4281 nodes · 7528 edges · 244 communities (204 shown, 40 thin omitted)
- Extraction: 99% EXTRACTED · 1% INFERRED · 0% AMBIGUOUS · INFERRED: 80 edges (avg confidence: 0.74)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `e9953f38`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- BlockDevice
- smmu-v3/src/lib.rs
- selftest.rs
- NodeId
- input.rs
- DT Node Navigation
- Scheduler
- CPU And GIC Sysregs
- sched.rs
- vec
- interrupts.rs
- mmio/src/mock.rs
- PL061 GPIO Driver
- with
- cpu.rs
- Rust OS Projects Survey
- PhysRange
- fatal.rs
- benchcore/src/lib.rs
- ulib/src/lib.rs
- PciTransport<I>
- process.rs
- virtio/src/pci.rs
- Node<'a>
- IrqError
- ci.yml
- model_tests.rs
- queue.rs
- Fdt
- thread.rs
- iommu.rs
- wait.rs
- Error
- kstack.rs
- Свой путь загрузки и свои драйверы для Pixel 6 Pro: где граница, что измерять, с чего начинать
- init/src/main.rs
- DT Header And Tokens
- model.rs
- DT Structure Parsing
- MASTER RESEARCH PROMPT: Pixel 6 Pro, Rust Operating Systems, and Custom Mobile OS Development
- sched/src/lib.rs
- block.rs
- Transport
- fdt/src/lib.rs
- GICv3 Driver Registers
- pl011/src/lib.rs
- virtio/src/lib.rs
- MmioTransport<I>
- mmio.rs
- virtio.rs
- pci/src/dt.rs
- pci/src/lib.rs
- template/src/lib.rs
- GIC Errors And Polling
- psci.rs
- MmioRegion
- DmaBuffer
- console.rs
- pagetable.rs
- Fdt<'a>
- MmioRegion
- Pl031
- MockRam
- paging.rs
- 2. Evidence ledger
- FakeFunction
- Per-CPU Timer Tick
- virtio-blk/src/lib.rs
- Pixel Hardware And Camera Inventory
- Sync: atomics_enabled
- Transport
- input.rs
- Function<C>
- &T
- kcore/src/smp.rs
- display.rs
- Error
- Fdt<'a>
- thread.rs
- Q14. Open-source mobile UI stacks
- power.rs
- bench.rs
- Region
- Q18 — Licensing constraints: Linux, AOSP, vendor code, HALs, firmware, libraries/UI
- tests/engine.rs
- kernel/src/pci.rs
- .attach
- super
- Rust mobile OS kernel (README)
- virtio-input/src/lib.rs
- Buffer
- tick.rs
- IoPageTable<M>
- virtio-blk/src/lib.rs
- virtio/src/lib.rs
- Done
- Reliability and energy roadmap (phase 1: proposals only)
- Q15 — Historical mobile operating systems (Firefox OS, Ubuntu Touch, Windows Phone, Tizen, Sailfish OS)
- virtio-blk/src/lib.rs
- user.rs
- super
- plan.rs cluster
- zones.rs
- DmaMemory
- rtc.rs
- kernel/src/watchdog.rs
- sched/src/watchdog.rs
- scripts/build.sh (Image + Image.lz4, header-checked)
- amba/src/lib.rs
- virtio-blk/src/lib.rs
- README.md
- SpinLock
- Attributes
- map_one
- Tid
- process.rs
- BootInfo
- mmio/src/dma.rs
- Driver framework and Linux-parity plan
- DeviceError
- FakeEcam
- History Timelines: Jolla
- MmuError
- Access
- Q19 — Evidence-based milestone roadmap for one developer
- Reliability, energy and performance: architecture research (phase 1)
- 4. Deliverable 2: ranked new scenarios
- Address
- SamsungUart<I>
- Io
- syscall
- Q6: What is the full documented boot process for Pixel 6 Pro, and what restricts custom kernels on it?
- Q2–Q4: Pixel 6 Pro (GS101 / "raven") firmware and redistribution, GPU (Panfrost/Panthor), Exynos 5123 modem interface
- Q7–Q8: ОС, написанные преимущественно на Rust, и Rust-ОС на реальных смартфонах
- timeline.rs
- Q9–Q11: Rust OS papers, Rust-for-Linux mainline status, Rust vs C/C++ memory-safety data
- Lib: Stringsa
- robustness.rs
- 10. Полный реестр источников
- Benchmarks: this kernel against Linux
- rebuild_linux
- enabled
- TableMemory
- super
- new_root
- Rust Ос Для Pixel 6 Pro: Windows Phone  Windows 1
- run
- CpuInterface
- Bar
- virtio-blk/src/lib.rs
- fdt/src/lib.rs
- BootCell
- Kernel architecture
- bench-compare.py
- enable
- BindError
- sys
- ProbeError
- test-qemu.sh
- virtio-blk/src/lib.rs
- super
- Outcome
- Error
- wait.rs
- Cmdline<'a>
- linux-bench/src/main.rs
- interrupts.rs
- Overflow checks and allocation-failure policy (F5)
- Context<M>
- Console
- OwnedMmio
- Soft watchdog (F4)
- A. Rust driver architecture
- Original brief (verbatim)
- SpawnError
- DriverEntry
- .next
- kcore/src/lib.rs
- wait_until
- KernelAllocator
- pixel-bootimg.sh
- Strings<'a>
- Track 2, part 2: Pixel 6 Pro hardware inventory, camera architecture, driver availability
- Next-generation test plan
- devices.rs
- linux-kernel
- build.sh
- qemu.sh
- Handle
- DisplayError
- BindError
- ordering
- &T
- Fatal faults: policy, report and event ring (task F1)
- Documentation
- Driver framework: investigation
- env
- steps
- BindError
- run
- main
- CountdownTimer<I>
- Results
- AtomicU32
- Rng
- ZoneError
- Removing and rebinding virtio drivers (D2.7)
- First boot on the Pixel 6 Pro (experiment E3 / V3)
- Writing a driver
- Track 2, part 1: Pixel 6 Pro boot chain, what can be replaced, and how boot time is measured
- 2. Методология и границы исследования
- 3. Pixel 6 Pro: таблица поддержки
- with
- sleep-analyze.py
- Tickless idle (F2)
- Typed kernel errors (F6 and F7, risk R8)
- Pixel 6 Pro: install, test, rollback (simplified)
- Pixel 6 Pro загружает mainline, но ещё не становится телефоном
- 1. Краткое резюме
- 4. Rust-ОС и исследования ядер на Rust
- bench.yml
- Rng
- 6. Исторический опыт и правовые ограничения
- 7. Практическая дорожная карта (вопрос 19)
- bench
- env
- multi_disk_test
- qmon.py
- make-initramfs.py
- UnmapError
- align_down
- .write64
- .write8
- 5. Архитектура мобильной ОС
- bench_sleep
- sys_sweep
- block_requests_stay_inside_their_regions
- emit
- VirtioInput
- smp_tests
- bench-qemu.sh
- fill_write_pattern
- bench-sleep.sh

## God Nodes (most connected - your core abstractions)
1. `IrqCell` - 57 edges
2. `Node` - 45 edges
3. `MockIo` - 43 edges
4. `ProbeError` - 41 edges
5. `BootCell` - 36 edges
6. `PhysRange` - 35 edges
7. `MockRam` - 35 edges
8. `Tid` - 35 edges
9. `Fdt` - 33 edges
10. `MmioRegion` - 33 edges

## Surprising Connections (you probably didn't know these)
- `Q9–Q11: Rust OS papers, Rust-for-Linux mainline status, Rust vs C/C++ memory-safety data` --references--> `log()`  [INFERRED]
  docs/research/notes/track-1/q09-11_papers_rfl_memsafety.md → tools/test_sleep_analyze.py
- `3. Deliverable A: the 15 most important architectural risks` --references--> `SpinLock`  [EXTRACTED]
  docs/research/reliability-and-energy-analysis.md → crates/kcore/src/sync.rs
- `3. Deliverable A: the 15 most important architectural risks` --references--> `print()`  [EXTRACTED]
  docs/research/reliability-and-energy-analysis.md → kernel/src/console.rs
- `Syscall boundary` --references--> `display_errno()`  [EXTRACTED]
  docs/design/typed-errors.md → kernel/src/process.rs
- `Error classification and propagation (R8, R9)` --references--> `user_fault()`  [EXTRACTED]
  docs/plans/reliability-and-energy-roadmap.md → kernel/src/process.rs

## Import Cycles
- 1-file cycle: `crates/drivers/pci/src/lib.rs -> crates/drivers/pci/src/lib.rs`
- 1-file cycle: `crates/mmio/src/dma.rs -> crates/mmio/src/dma.rs`
- 2-file cycle: `kernel/src/devices.rs -> kernel/src/interrupts.rs -> kernel/src/devices.rs`
- 2-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/mmio.rs -> crates/drivers/virtio/src/lib.rs`
- 2-file cycle: `kernel/src/devices.rs -> kernel/src/pci.rs -> kernel/src/devices.rs`
- 2-file cycle: `crates/kcore/src/mm.rs -> crates/kcore/src/mm/kstack.rs -> crates/kcore/src/mm.rs`
- 2-file cycle: `crates/blockdev/src/lib.rs -> crates/blockdev/src/ram.rs -> crates/blockdev/src/lib.rs`
- 3-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/mock.rs -> crates/drivers/virtio/src/mmio.rs -> crates/drivers/virtio/src/lib.rs`
- 3-file cycle: `crates/drivers/virtio/src/lib.rs -> kernel/src/virtio.rs -> crates/drivers/virtio/src/mmio.rs -> crates/drivers/virtio/src/lib.rs`
- 3-file cycle: `kernel/src/devices.rs -> kernel/src/pci.rs -> kernel/src/virtio.rs -> kernel/src/devices.rs`

## Hyperedges (group relationships)
- **DT fixtures used as untrusted test input** — crates_fdt_tests_fixtures_readme_qemu_virt_gicv3_dtb, crates_fdt_tests_fixtures_readme_qemu_virt_gicv3_el2_dtb, crates_fdt_tests_fixtures_readme_qemu_virt_gicv3_smp4_dtb, crates_fdt_tests_fixtures_readme_qemu_virt_gicv3_smmuv3_dtb, crates_fdt_tests_fixtures_readme_gs101_raven_mainline_dtb [EXTRACTED 1.00]

## Communities (244 total, 40 thin omitted)

### Community 0 - "BlockDevice"
Cohesion: 0.06
Nodes (24): a_consumer_works_through_the_trait_only(), a_handle_outlives_unregistration(), BlockDevice, check_request(), Error, Device, NotBound, NotWholeSectors (+16 more)

### Community 1 - "smmu-v3/src/lib.rs"
Cohesion: 0.03
Nodes (74): ADDR_MASK_51_4, ADDR_MASK_51_5, ADDR_MASK_51_6, CACHE_WB, CD_A, CD_AA64, CD_ASET, CD_EPD1 (+66 more)

### Community 2 - "selftest.rs"
Cohesion: 0.05
Nodes (40): DISK_ID_TAG, DISK_WRITE_TAG, EC_DABT_LOWER, EC_SYSREG_TRAP, EXPECTED_FAULT, FAULT_ESR, FAULT_KERNEL_WRITE, FAULT_UNMAPPED (+32 more)

### Community 3 - "NodeId"
Cohesion: 0.11
Nodes (12): Entry, Graph, Graph<T>, NodeId, RebindError, AlreadyBound, NotProbeable, SupplierNotReady (+4 more)

### Community 4 - "input.rs"
Cohesion: 0.12
Nodes (15): Event, bind(), DEVICE, Input, is_present(), PENDING_PRESS, PRESS, Queue (+7 more)

### Community 5 - "DT Node Navigation"
Cohesion: 0.06
Nodes (32): __data_start, EARLY_POOL_PAGES, enable_mmu(), FRAMES, FrameState, HEAP_MAX, HEAP_MIN, __image_end (+24 more)

### Community 6 - "Scheduler"
Cohesion: 0.19
Nodes (8): Cpu, Error, BadCpu, BadPriority, BadTid, NotCurrent, Scheduler, Thread

### Community 7 - "CPU And GIC Sysregs"
Cohesion: 0.06
Nodes (40): DT_JMPREL, DT_NULL, DT_REL, DT_RELA, DT_RELAENT, DT_RELASZ, DT_RELR, EM_AARCH64 (+32 more)

### Community 8 - "sched.rs"
Cohesion: 0.07
Nodes (30): 2. The sleep discrepancy (investigation, with evidence and a falsifiable prediction), deadline_in(), exit(), init(), IPI_RESCHED, NEED_RESCHED, PANIC_THREADS, park() (+22 more)

### Community 9 - "vec"
Cohesion: 0.15
Nodes (17): Binding, build(), device_of(), DriverMatch, DtGraph, is_within(), CMUS, deps() (+9 more)

### Community 10 - "interrupts.rs"
Cohesion: 0.13
Nodes (16): Distributor, DIST_LOCK, enable(), FRAMES, Gic, GIC, HANDLERS, HandlerTable (+8 more)

### Community 11 - "mmio/src/mock.rs"
Cohesion: 0.08
Nodes (18): aligned_allocations(), allocation_failure_injection(), dma_buffers_share_ram_with_the_device_side(), dma_overrun_panics(), misaligned_access_panics(), misaligned_narrow_access_panics(), MOCK_RAM_BASE, MockDma (+10 more)

### Community 12 - "PL061 GPIO Driver"
Cohesion: 0.05
Nodes (43): CTLR, CTLR_ARE_NS, CTLR_ENABLE_G1, CTLR_ENABLE_G1A, CTLR_RWP, DEFAULT_POLL_LIMIT, DEFAULT_PRIORITY, distributor_init_sequence() (+35 more)

### Community 13 - "with"
Cohesion: 0.06
Nodes (33): concurrency, cancel-in-progress, group, env, CARGO_INCREMENTAL, CARGO_TERM_COLOR, REPEAT, repeat (+25 more)

### Community 14 - "cpu.rs"
Cohesion: 0.06
Nodes (16): affinity(), enable_pan(), has_pan(), mpidr(), pan_active(), SELFTEST_BRK_IMM, enable_group1(), enable_system_registers() (+8 more)

### Community 15 - "Rust OS Projects Survey"
Cohesion: 0.06
Nodes (40): a_silent_device_times_out_and_is_reset(), BYTES_PER_PIXEL, CMD_GET_DISPLAY_INFO, CMD_RESOURCE_ATTACH_BACKING, CMD_RESOURCE_CREATE_2D, CMD_RESOURCE_FLUSH, CMD_SET_SCANOUT, CMD_TRANSFER_TO_HOST_2D (+32 more)

### Community 16 - "PhysRange"
Cohesion: 0.14
Nodes (9): add_merges_overlapping_and_adjacent(), Builder, Builder<N>, capacity_error_leaves_set_unchanged(), CapacityError, PhysRange, r(), RangeSet<N> (+1 more)

### Community 17 - "fatal.rs"
Cohesion: 0.06
Nodes (36): claim(), EVENTS_PER_CPU, fatal(), finish(), IPI_STOP, kprint_regs(), mark_stopped(), on_stop_ipi() (+28 more)

### Community 18 - "benchcore/src/lib.rs"
Cohesion: 0.05
Nodes (26): BLK_1M_OPS, BLK_4K_OPS, CLOCK, DISK_SECTORS, FOLD_START, INT_HASH, ISOLATION_FAULTERS, ISOLATION_ROUNDS (+18 more)

### Community 19 - "ulib/src/lib.rs"
Cohesion: 0.06
Nodes (44): BASE, CLOCK, clock_frequency(), clock_ticks(), Console, DISPLAY_INFO, display_info(), EBUSY (+36 more)

### Community 20 - "PciTransport<I>"
Cohesion: 0.12
Nodes (4): ack_interrupt(), Config, PciTransport<I>, transitional_and_foreign_functions_are_refused()

### Community 21 - "process.rs"
Cohesion: 0.07
Nodes (29): CLOCK, DISPLAY_INFO, EBUSY, EFAULT, EINVAL, EIO, ENODEV, ENOMEM (+21 more)

### Community 22 - "virtio/src/pci.rs"
Cohesion: 0.07
Nodes (27): Function, CACHED_QUEUES, CAP_COMMON, CAP_DEVICE, CAP_ISR, CAP_NOTIFY, COMMON_SIZE, CONFIG_GENERATION (+19 more)

### Community 23 - "Node<'a>"
Cohesion: 0.17
Nodes (5): be32(), Interrupts, Node<'a>, phandle_list(), Strings

### Community 24 - "IrqError"
Cohesion: 0.09
Nodes (27): FnHandler, gic_error(), Handler, Shared, Static, install(), IrqError, BadSpecifier (+19 more)

### Community 25 - "ci.yml"
Cohesion: 0.07
Nodes (32): concurrency, cancel-in-progress, group, env, CARGO_INCREMENTAL, CARGO_TERM_COLOR, name, runs-on (+24 more)

### Community 26 - "model_tests.rs"
Cohesion: 0.12
Nodes (21): an_exited_current_thread_between_decisions_is_not_reaped(), generate(), Op, Add, Block, Exit, Reap, Schedule (+13 more)

### Community 27 - "queue.rs"
Cohesion: 0.12
Nodes (15): a_device_naming_a_bad_descriptor_is_caught(), Buffer, chains_are_written_as_the_device_reads_them(), complete(), completion_frees_descriptors_for_reuse(), DESC_F_NEXT, DESC_F_WRITE, DESC_SIZE (+7 more)

### Community 28 - "Fdt"
Cohesion: 0.09
Nodes (14): Fdt, InterruptMap, NodeIter, PropIter, QEMU, QEMU_EL2, RAVEN, raven_uart_depends_on_cmu_pinctrl_and_gic() (+6 more)

### Community 29 - "thread.rs"
Cohesion: 0.12
Nodes (25): ASIDS, HEAP, ROOT, IrqCell, adopt_current(), Context, create(), current() (+17 more)

### Community 30 - "iommu.rs"
Cohesion: 0.07
Nodes (32): attach(), attach_scratch(), Attached, Burst, detach(), Domain, Driver, Fault (+24 more)

### Community 31 - "wait.rs"
Cohesion: 0.18
Nodes (9): Guard, Guard<'_, T>, SleepLock, SleepLock<T>, Slot, Absent, Free, Held (+1 more)

### Community 32 - "Error"
Cohesion: 0.11
Nodes (14): Error, AlreadyMapped, BadAddress, Command, Disabled, OutOfMemory, StreamOutOfRange, Timeout (+6 more)

### Community 33 - "kstack.rs"
Cohesion: 0.10
Nodes (16): alloc_frames(), alloc_pages_raw(), BASE, is_guarded(), KernelStack, LINEAR, remove(), SLOT (+8 more)

### Community 34 - "Свой путь загрузки и свои драйверы для Pixel 6 Pro: где граница, что измерять, с чего начинать"
Cohesion: 0.07
Nodes (28): 10. Реестр рисков (результат 6), 11.1 Вехи, 11.2 Быстрые эксперименты, которые подтверждают или опровергают допущения, 11. Дорожная карта и эксперименты (результаты 7 и 8), 12. Сводка неизвестных, 13. Источники, 1. Краткое резюме, 2. Методология и границы (+20 more)

### Community 35 - "init/src/main.rs"
Cohesion: 0.07
Nodes (28): BENCH_NOOP, BENCH_SLEEP, BENCH_SOLO, BENCH_SURVIVOR, BENCH_YIELD, DOTS, FAULT_KERNEL_WRITE, FAULT_UNMAPPED (+20 more)

### Community 36 - "DT Header And Tokens"
Cohesion: 0.10
Nodes (20): DIR, disabling_a_pin_leaves_the_others_enabled(), Edge, Both, Falling, Rising, gpio(), IBE (+12 more)

### Community 37 - "model.rs"
Cohesion: 0.09
Nodes (18): C_BAD_CD, C_BAD_STE, C_BAD_STREAMID, consume(), F_ACCESS, F_PERMISSION, F_TRANSLATION, MASK_51_4 (+10 more)

### Community 38 - "DT Structure Parsing"
Cohesion: 0.07
Nodes (36): EC_BRK64, EC_DABT_LOWER, EC_IABT_CURRENT, EC_IABT_LOWER, EC_PC_ALIGN, EC_SERROR, EC_SP_ALIGN, EC_SVC64 (+28 more)

### Community 39 - "MASTER RESEARCH PROMPT: Pixel 6 Pro, Rust Operating Systems, and Custom Mobile OS Development"
Cohesion: 0.07
Nodes (27): 10. Execution, 1. Role and Mission, 2. Absolute Rule: Never Invent Information, 3. Source Requirements and Evidence Hierarchy, 4. Mandatory Citation Protocol, 5. Research Methodology, 6. Evidence Classification, 7. Research Questions (+19 more)

### Community 40 - "sched/src/lib.rs"
Cohesion: 0.18
Nodes (18): exit_and_reap(), fairness_simulation(), idle_cannot_block_or_exit(), idle_runs_only_when_nothing_else_can(), next_tid_predicts_add_and_ids_are_not_reused(), next_wake_is_the_earliest_deadline_on_that_cpu(), one_cpu(), per_cpu_queues_are_independent() (+10 more)

### Community 41 - "block.rs"
Cohesion: 0.09
Nodes (25): allocator(), bind(), Blk, blockdev::Error, BlockError, AlreadyBound, Device, Driver (+17 more)

### Community 43 - "fdt/src/lib.rs"
Cohesion: 0.09
Nodes (21): be64(), CELL_LISTS, Children, Cpu, FDT_BEGIN_NODE, FDT_END_NODE, FDT_MAGIC, FDT_NOP (+13 more)

### Community 44 - "GICv3 Driver Registers"
Cohesion: 0.13
Nodes (21): Call, call_async(), call(), CpuDesc, cpus(), CPUS, IPI_CALL, IPI_PING (+13 more)

### Community 45 - "pl011/src/lib.rs"
Cohesion: 0.11
Nodes (16): CR, CR_RXE, CR_TXE, CR_UARTEN, DEFAULT_SPIN_LIMIT, DR, enable_preserves_other_control_bits(), FR (+8 more)

### Community 46 - "virtio/src/lib.rs"
Cohesion: 0.15
Nodes (11): ACKNOWLEDGE, CONFIG_RETRIES, DRIVER, DRIVER_OK, F_VERSION_1, FAILED, FEATURES_OK, INT_CONFIG (+3 more)

### Community 48 - "mmio.rs"
Cohesion: 0.08
Nodes (24): CONFIG, CONFIG_GENERATION, DEVICE_FEATURES, DEVICE_FEATURES_SEL, DEVICE_ID, DRIVER_FEATURES, DRIVER_FEATURES_SEL, INTERRUPT_ACK (+16 more)

### Community 49 - "virtio.rs"
Cohesion: 0.21
Nodes (8): Layout, PciTransport, Region, F_ACCESS_PLATFORM, Binding, Mmio, Pci, window()

### Community 50 - "pci/src/dt.rs"
Cohesion: 0.10
Nodes (18): be32(), cells(), Error, BadRanges, EcamTooSmall, NoEcam, HostBridge<'a>, PLAIN_DT (+10 more)

### Community 51 - "pci/src/lib.rs"
Cohesion: 0.08
Nodes (23): BASE_ADDRESS_0, BUS_CONFIG_SIZE, CAP_ID_VNDR, CAP_TTL, CAPABILITY_LIST, CLASS_REVISION, COMMAND, COMMAND_INTX_DISABLE (+15 more)

### Community 52 - "template/src/lib.rs"
Cohesion: 0.13
Nodes (18): a_zero_count_is_refused_without_touching_the_device(), acknowledge_clears_only_a_pending_expiry(), CountdownTimer, CTRL, CTRL_IRQ, CTRL_RUN, device(), DEVICE_ID (+10 more)

### Community 53 - "GIC Errors And Polling"
Cohesion: 0.19
Nodes (9): Distributor<D>, Error, BadIntId, NoSystemRegisters, Timeout, poll(), Redistributor<R>, set_priority() (+1 more)

### Community 54 - "psci.rs"
Cohesion: 0.22
Nodes (15): call(), call3(), Conduit, Hvc, Smc, cpu_on(), CPU_ON, PSCI_VERSION (+7 more)

### Community 55 - "MmioRegion"
Cohesion: 0.15
Nodes (6): check_access(), PHYS_OFFSET, read16(), read32(), read64(), read8()

### Community 57 - "console.rs"
Cohesion: 0.16
Nodes (8): CONSOLE, EarlyConsole, Pl011, Samsung, install(), OUTPUT, read_byte(), write_bytes()

### Community 58 - "pagetable.rs"
Cohesion: 0.09
Nodes (20): Access, ReadOnly, ReadWrite, AF, AP_RDONLY, AP_UNPRIV, ATTR_IDX_CACHE, bad_addresses_are_refused() (+12 more)

### Community 60 - "MmioRegion"
Cohesion: 0.20
Nodes (4): MmioRegion, MmioView, write16(), REGS

### Community 61 - "Pl031"
Cohesion: 0.10
Nodes (12): CR, DateTime, DR, ICR, IMSC, MR, PART_NUMBER, Pl031 (+4 more)

### Community 62 - "MockRam"
Cohesion: 0.11
Nodes (13): handle(), respond(), words(), Desc, Handler, MockDevice, process(), push_used() (+5 more)

### Community 63 - "paging.rs"
Cohesion: 0.09
Nodes (19): ADDR_MASK, AF, AP_EL0, AP_READ_ONLY, ATTR_INDEX_DEVICE, ATTR_INDEX_MASK, ATTR_INDEX_NORMAL, ENTRIES (+11 more)

### Community 64 - "2. Evidence ledger"
Cohesion: 0.10
Nodes (20): 0. Method, scope, and access notes, 1. Research matrix, 2.10 Pinctrl, serial, I2C/SPI/USI, watchdog, timer, TRNG, OTP, 2.11 Downstream (strictly separate from upstream), 2.1 Device tree / board support, 2.2 Display, 2.3 Touchscreen, 2.4 USB / Type-C (+12 more)

### Community 65 - "FakeFunction"
Cohesion: 0.18
Nodes (3): bars_are_sized_and_placed(), capability_lists_are_walked_and_loops_stop(), FakeFunction

### Community 66 - "Per-CPU Timer Tick"
Cohesion: 0.12
Nodes (18): DEFAULT_SPIN_LIMIT, fifo_mode_waits_for_tx_full_to_clear(), fifo_receive_uses_count_and_full_flag(), fifo_uart(), never_reconfigures_the_port(), non_fifo_mode_waits_for_tx_buffer_empty(), SamsungUart, UFCON (+10 more)

### Community 67 - "virtio-blk/src/lib.rs"
Cohesion: 0.10
Nodes (17): CFG_CAPACITY, DATA, DEVICE_ID, F_FLUSH, F_RO, HEADER, MAX_SECTORS, QUEUE_SIZE (+9 more)

### Community 68 - "Pixel Hardware And Camera Inventory"
Cohesion: 0.12
Nodes (20): add_ram(), claim_mmio(), claim_owned(), ClaimError, AddressOverflow, AlreadyClaimed, Empty, MapFailed (+12 more)

### Community 70 - "Transport"
Cohesion: 0.19
Nodes (4): each!, Transport, Mmio, Pci

### Community 71 - "input.rs"
Cohesion: 0.15
Nodes (26): amba, benchcore, blockdev, devgraph, driver-template, elf, fdt, gic-v3 (+18 more)

### Community 74 - "kcore/src/smp.rs"
Cohesion: 0.15
Nodes (15): is_online(), kcore_secondary_main(), kernel_secondary_main(), MAX_CPUS, ONLINE, SECONDARIES_STARTED, SecondaryBoot, STACK_PAGES (+7 more)

### Community 75 - "display.rs"
Cohesion: 0.14
Nodes (9): Framebuffer, framebuffer(), Gpu, GPU, SIZE, SPLASH_BACKGROUND, SPLASH_BAR, TIMEOUT_MS (+1 more)

### Community 76 - "Error"
Cohesion: 0.11
Nodes (17): Error, BadCapability, BadMagic, BadQueueSize, BadRequest, BadUsedId, ConfigUnstable, FeaturesRejected (+9 more)

### Community 77 - "Fdt<'a>"
Cohesion: 0.18
Nodes (8): align4(), Children<'a>, cstr(), Node, NodeIter<'a>, NodePath, Property, PropIter<'a>

### Community 78 - "thread.rs"
Cohesion: 0.09
Nodes (12): AddressSpace, alloc_asid(), free_asid(), free_pages_raw(), UserFrames, UserMapError, BadRange, Conflict (+4 more)

### Community 79 - "Q14. Open-source mobile UI stacks"
Cohesion: 0.10
Nodes (20): Cited Findings, Cited Findings, Cited Findings, Comparison table (documented mechanisms only), Gaps, Gaps, Gaps, Inferences (class F) (+12 more)

### Community 80 - "power.rs"
Cohesion: 0.15
Nodes (14): Action, Off, Reset, off(), panic_action(), REPEAT_MS, request(), REQUEST (+6 more)

### Community 81 - "bench.rs"
Cohesion: 0.16
Nodes (16): fold(), BENCH_NOOP, BENCH_SLEEP, BENCH_SOLO, BENCH_SURVIVOR, BENCH_YIELD, block_scenarios(), Console (+8 more)

### Community 82 - "Region"
Cohesion: 0.14
Nodes (11): Region, gic_regions(), init(), MemoryError, BadDtbRange, BadImageRange, Mmu, NoUsableRam (+3 more)

### Community 83 - "Q18 — Licensing constraints: Linux, AOSP, vendor code, HALs, firmware, libraries/UI"
Cohesion: 0.10
Nodes (19): Case table (Q17) — only cases whose primary text was opened, Evidence ledger (Q17), Evidence ledger (Q18), Facts needed for a meaningful Q17 assessment (class F — derived from the opened holdings), Gaps, Gaps, Inferences, Inferences (+11 more)

### Community 84 - "tests/engine.rs"
Cohesion: 0.19
Nodes (16): a_node_added_under_a_failed_supplier_is_skipped(), a_second_run_probes_only_added_nodes(), a_supplier_is_removed_after_and_rebound_before_its_consumer(), absent_devices_block_dependents_but_are_healthy(), an_optional_supplier_in_use_is_not_removed(), clock(), cycles_are_reported_not_probed(), diamond_probes_in_dependency_order_with_waves() (+8 more)

### Community 85 - "kernel/src/pci.rs"
Cohesion: 0.08
Nodes (21): HostBridge, Window, windows_hand_out_aligned_ranges(), bind_virtio(), Bridge, FOUND, is_virtio(), PciError (+13 more)

### Community 86 - ".attach"
Cohesion: 0.30
Nodes (9): a_command_error_stops_the_driver(), cfgi_cd(), cfgi_ste(), Cmd, Context, detaching_cuts_the_stream_off(), tlbi_asid(), tlbi_va() (+1 more)

### Community 87 - "super"
Cohesion: 0.22
Nodes (14): assert_safe(), Builder, dynamic(), parses_pie_with_relative_relocations(), program(), R, rejects_unsafe_layouts(), rejects_unsupported_files_and_relocations() (+6 more)

### Community 88 - "Rust mobile OS kernel (README)"
Cohesion: 0.05
Nodes (40): First time on a new machine, graphify, Pre-commit checks (cargo test, cargo kclippy, test-qemu.sh), Project rules, Device tree fixtures, gs101-raven-mainline.dtb (Pixel 6 Pro DT), qemu-virt-gicv3.dtb, qemu-virt-gicv3-el2.dtb (+32 more)

### Community 89 - "virtio-input/src/lib.rs"
Cohesion: 0.16
Nodes (14): buffers_are_recycled_indefinitely(), DEVICE_ID, EV_ABS, EV_KEY, EV_REL, EV_SYN, EVENT_SIZE, EVENTQ (+6 more)

### Community 90 - "Buffer"
Cohesion: 0.12
Nodes (6): Allocator, Direct, Mapped, Buffer, Direct, Mapped

### Community 91 - "tick.rs"
Cohesion: 0.12
Nodes (20): 3. Deliverable A: the 15 most important architectural risks, idle_main(), arm_first_tick(), CRASH_IN_TICK, frequency(), HZ, idle_enter(), idle_leave() (+12 more)

### Community 92 - "IoPageTable<M>"
Cohesion: 0.24
Nodes (4): index(), IoPageTable<M>, maps_walk_three_levels(), NoAlloc<M>

### Community 93 - "virtio-blk/src/lib.rs"
Cohesion: 0.15
Nodes (12): Error, BadLength, BadStatus, Broken, Busy, DeviceFailed, IoError, NoFlush (+4 more)

### Community 94 - "virtio/src/lib.rs"
Cohesion: 0.13
Nodes (4): Identity, identify(), MAGIC_VALUE, MmioTransport

### Community 95 - "Done"
Cohesion: 0.11
Nodes (18): Boot-time measurement on the device (Track 2 §9), Decisions needed from you, Done, How the QEMU work transfers, K0 — Boots in QEMU, reproducible baseline ✅, K1 — Exceptions, interrupt controller, timer ✅, K2: physical memory, MMU, heap ✅, K3: device dependency graph ✅ (+10 more)

### Community 96 - "Reliability and energy roadmap (phase 1: proposals only)"
Cohesion: 0.11
Nodes (19): 1. Deliverable C: energy-efficiency roadmap, 2. Deliverable D: reliability and fault-handling roadmap, 3. Deliverable E: test plan, 4. Deliverable F: the first five engineering tasks, 5. Acceptance criteria (measurable), 6. Performance and Linux comparison policy, 7. Unknowns and what resolves them, Diagnostics without worsening timing (R13) (+11 more)

### Community 97 - "Q15 — Historical mobile operating systems (Firefox OS, Ubuntu Touch, Windows Phone, Tizen, Sailfish OS)"
Cohesion: 0.11
Nodes (18): Cited Findings, Cited Findings, Evidence ledger (Q15), Evidence ledger (Q16), Gaps, Gaps, Inferences, Inferences (+10 more)

### Community 98 - "virtio-blk/src/lib.rs"
Cohesion: 0.21
Nodes (3): an_abandoned_request_resets_the_device(), one_request_at_a_time(), VirtioBlk<T, M>

### Community 99 - "user.rs"
Cohesion: 0.21
Nodes (13): EC_DABT_CURRENT, USER_BASE, USER_TOP, copy_from_user(), copy_to_user(), enter_user(), Fault, kcore_copy_from_user() (+5 more)

### Community 100 - "super"
Cohesion: 0.18
Nodes (12): alignment_and_contiguity(), alloc_free_round_trip(), allocator(), BitmapAllocator<'a>, double_free_and_bad_reserve_are_rejected(), Error, NotAllocated, NotFree (+4 more)

### Community 101 - "plan.rs cluster"
Cohesion: 0.25
Nodes (7): compute(), MAX_RANGES, Reservation, RangeSet, qemu_plan_excludes_kernel_and_dtb(), raven_no_map_regions_are_never_mapped(), reservations()

### Community 102 - "zones.rs"
Cohesion: 0.23
Nodes (11): Ranges, discontiguous_banks_allocate_only_usable_memory(), layout(), MAX_ZONES, MIB, no_room_for_a_bitmap(), r(), too_many_banks() (+3 more)

### Community 104 - "rtc.rs"
Cohesion: 0.16
Nodes (8): Line, resolve(), alarm_in(), alarms(), now(), Rtc, SYSTEM, system()

### Community 105 - "kernel/src/watchdog.rs"
Cohesion: 0.14
Nodes (6): BEAT, DEFAULT_MS, IDLE, LIMIT, MAX_GAP, SEEN

### Community 106 - "sched/src/watchdog.rs"
Cohesion: 0.12
Nodes (11): counts_to_ms(), MIN_MS, ms_to_counts(), parse(), Setting, Ms, Off, stalled_for() (+3 more)

### Community 107 - "scripts/build.sh (Image + Image.lz4, header-checked)"
Cohesion: 0.67
Nodes (3): scripts/build.sh (Image + Image.lz4, header-checked), tools/check-image.py (Image header/relocation checker), rust-toolchain.toml (pinned toolchain)

### Community 108 - "amba/src/lib.rs"
Cohesion: 0.27
Nodes (10): CELL_ID0, decodes_ids(), DESIGNER_ARM, expect(), fake_id(), id_word(), identify(), PERIPH_ID0 (+2 more)

### Community 109 - "virtio-blk/src/lib.rs"
Cohesion: 0.22
Nodes (8): a_device_that_needs_a_reset_fails_the_request(), a_failed_initialisation_leaves_the_device_reset(), allocation_failure_is_an_error_not_a_panic(), bad_requests_never_reach_the_device(), disk(), NotABlockDevice, read_only_devices_refuse_writes(), reads_into_a_lent_buffer()

### Community 110 - "README.md"
Cohesion: 0.13
Nodes (10): Before and after (R3), Cost (QEMU TCG, 4 CPUs, 5 interleaved pairs, medians; the phone is not measured), Design, Kernel stack guard pages (F3), Limits, Verification, Limits of this evidence, The tests (+2 more)

### Community 111 - "SpinLock"
Cohesion: 0.08
Nodes (19): atomics_enabled(), BootCell<T>, IrqCell<T>, SpinLock, allocfail(), deadlock_a_then_b(), deadlock_b_then_a(), HOLDING (+11 more)

### Community 112 - "Attributes"
Cohesion: 0.17
Nodes (12): Attributes, .DEVICE, .KERNEL_DATA, .KERNEL_RODATA, .KERNEL_TEXT, .USER_DATA, .USER_RODATA, .USER_TEXT (+4 more)

### Community 113 - "map_one"
Cohesion: 0.28
Nodes (11): decode_leaf(), entry_size(), FakeMemory, index(), is_canonical(), is_leaf(), map(), map_one() (+3 more)

### Community 114 - "Tid"
Cohesion: 0.15
Nodes (15): State, Blocked, Exited, Runnable, Running, Sleeping, Tid, current() (+7 more)

### Community 115 - "process.rs"
Cohesion: 0.21
Nodes (13): BY_TID, bytes_written(), kill(), list(), Pid, Process, PROCS, Status (+5 more)

### Community 116 - "BootInfo"
Cohesion: 0.20
Nodes (13): BOOT_INFO, BootInfo, dtb_slice(), __image_end, kcore_boot_main(), kernel_main(), MAX_DTB_SIZE, banner() (+5 more)

### Community 117 - "mmio/src/dma.rs"
Cohesion: 0.25
Nodes (6): check_range(), misaligned_panics(), offset_overflow_panics(), overrun_panics(), PAGE_ALIGN, ranges_inside_pass()

### Community 118 - "Driver framework and Linux-parity plan"
Cohesion: 0.12
Nodes (17): D1: a documented driver contract and a template (done), D2.7: virtio drivers can be removed and bound again (size M), D2.8: device classes for the rest (size S), D2: kernel-side driver API (in progress), D3: clock, reset, regulator, GPIO, pinctrl and power-domain APIs (size L), Decisions (2026-12-27), Driver framework and Linux-parity plan, How each step is done (+9 more)

### Community 119 - "DeviceError"
Cohesion: 0.16
Nodes (11): DEV, DEV, Device, DeviceError, BypassesIommu, Iommu, Irq, IrqSetup (+3 more)

### Community 121 - "History Timelines: Jolla"
Cohesion: 0.21
Nodes (12): before_user_return(), Esr, fatal(), kcore_exception_entry(), record_fatal(), stack_overflow(), TrapFrame, fixup_copy_fault() (+4 more)

### Community 122 - "MmuError"
Cohesion: 0.16
Nodes (13): map_device(), map_linear(), MmuError, AlreadyEnabled, FrameOverlap, NoEarlyPool, NoGranule4K, NoHeapMemory (+5 more)

### Community 123 - "Access"
Cohesion: 0.18
Nodes (9): Access, Read16, Read32, Read64, Read8, Write16, Write32, Write64 (+1 more)

### Community 124 - "Q19 — Evidence-based milestone roadmap for one developer"
Cohesion: 0.12
Nodes (15): Documented comparable timelines (dates from sources; intervals are plain arithmetic = class F), Evidence ledger (Cited Findings), Gaps, Gaps, Inferences, Inferences (class F, labeled), Milestone table (with evidence), Q19 — Evidence-based milestone roadmap for one developer (+7 more)

### Community 125 - "Reliability, energy and performance: architecture research (phase 1)"
Cohesion: 0.12
Nodes (15): 1.2 Implemented but insufficiently tested, 1.3 Designed but not implemented, 1.4 Hardware-dependent and unverified, 1. Architecture inventory, 2. The baseline: which comparisons mean something, 4. Deliverable B: comparison of techniques, 5. Architecture options against our requirements, 6. Source register (+7 more)

### Community 126 - "4. Deliverable 2: ranked new scenarios"
Cohesion: 0.12
Nodes (16): 10. MEM-003: allocator properties, Miri and bounded model checking (now, host), 11. SCH-002: SMP wake-up and sleep race stress (now), 12. MEM-002: stack overflow behaviour (user now; kernel blocked), 13. EXC-002: kernel panic and diagnostic capture (now, destructive), 14. PRF-001: benchmark v2: distributions, tail latency, footprint, instruction counts (now), 15. HW-002: caches and memory ordering on real cores (HVF only; device later), 1. TMR-001: sleep-latency sweep with phase control (now), 2. SYS-001: syscall ABI and pointer-boundary robustness (now) (+8 more)

### Community 127 - "Address"
Cohesion: 0.27
Nodes (3): Address, addresses_follow_the_ecam_and_rid_layouts(), enumerate()

### Community 128 - "SamsungUart<I>"
Cohesion: 0.31
Nodes (3): only_32_bit_accesses(), SamsungUart<I>, wedged_uart_drops_output()

### Community 130 - "syscall"
Cohesion: 0.21
Nodes (15): Syscall boundary, before_user_return(), current_pid(), display_errno(), fb_flush(), fb_map(), fill_rect(), finish() (+7 more)

### Community 131 - "Q6: What is the full documented boot process for Pixel 6 Pro, and what restricts custom kernels on it?"
Cohesion: 0.13
Nodes (14): Cited Findings (evidence ledger, Q5), Cited Findings (evidence ledger, Q6), Gaps (Q5), Gaps (Q6), Inferences (Q5), Inferences (Q6), Pixel 6 Pro (raven / GS101): debug UART access (Q5) and boot chain and bootloader restrictions (Q6), Q5: Is there an official, documented method to get a debug serial console on Pixel 6 Pro (raven)? What is official and what is only community reverse engineering? (+6 more)

### Community 132 - "Q2–Q4: Pixel 6 Pro (GS101 / "raven") firmware and redistribution, GPU (Panfrost/Panthor), Exynos 5123 modem interface"
Cohesion: 0.14
Nodes (13): 0. Exact versions checked, 1. Research matrix, 2. Evidence ledger, 3.1 Firmware (Q2), 3.2 GPU (Q3), 3.3 Modem (Q4), 3. Summary tables, 4. Unknowns and what would resolve them (+5 more)

### Community 133 - "Q7–Q8: ОС, написанные преимущественно на Rust, и Rust-ОС на реальных смартфонах"
Cohesion: 0.14
Nodes (13): 0. Ключевые выводы (только то, что подтверждено ниже), 1. Research matrix, 2. Evidence ledger, 3.1 Определение «primarily written in Rust» (рабочее, класс F), 3.2 Сравнительная таблица (Q7), 3.3 Лестница смартфонных достижений (Q8), 3. Сравнение, 4. Smartphone search log (Q8) (+5 more)

### Community 134 - "timeline.rs"
Cohesion: 0.29
Nodes (8): mark(), MAX, print(), record(), since_entry_us(), snapshot(), Timeline, TIMELINE

### Community 135 - "Q9–Q11: Rust OS papers, Rust-for-Linux mainline status, Rust vs C/C++ memory-safety data"
Cohesion: 0.15
Nodes (12): 1. Research matrix, 2. Evidence ledger, 3. Paper table (Q9), 4. Rust-for-Linux mainline drivers (Q10), verified at v7.4-rc7 (commit 21eda3ea57c5), 5. Memory-safety metrics (Q11), 6. Unknowns / gaps, 7. Sources actually opened in this session, Paper details: measured results kept separate from interpretation (+4 more)

### Community 137 - "robustness.rs"
Cohesion: 0.16
Nodes (12): be32(), corrupted_inputs_do_not_panic(), exercise(), HEADER_FIELDS, iterations(), mutate(), pick_boundary(), put_be32() (+4 more)

### Community 138 - "10. Полный реестр источников"
Cohesion: 0.15
Nodes (13): 10.10 История и сроки (вопросы 15–16), 10.11 Право и лицензии (вопросы 17–18) и ресурсы (вопрос 20), 10.12 Не открытые, заблокированные и известные только по сниппетам источники (не используются как доказательство), 10.1 Ядро Linux (torvalds/linux.git, v7.4-rc7 @ 21eda3ea57c5, и GitHub-зеркало), 10.2 Рассылки, конференции, СМИ о ядре, 10.3 Google / AOSP: документация и исходники, 10.4 GPU, модем, производители, 10.5 Rust-ОС (вопросы 7–8) (+5 more)

### Community 139 - "Benchmarks: this kernel against Linux"
Cohesion: 0.15
Nodes (12): After the fix: absolute counter deadlines, Android kernels: not covered yet, Benchmarks: this kernel against Linux, Linux twice, and why, Process, isolation and block scenarios, Results (medians; min-max in the tool's output), Running it, Sleep sweep (TMR-001) (+4 more)

### Community 140 - "rebuild_linux"
Cohesion: 0.15
Nodes (13): linux_version, rebuild_linux, repeat, default, description, on, workflow_dispatch, default (+5 more)

### Community 141 - "enabled"
Cohesion: 0.29
Nodes (7): a_stream_reaches_only_what_its_context_maps(), dropping_the_driver_leaves_the_smmu_aborting(), enabled(), events_are_decoded_and_acknowledged(), reset_enables_with_every_stream_aborting(), streams_outside_the_table_and_stall_capable_smmus(), TestSmmu

### Community 144 - "new_root"
Cohesion: 0.33
Nodes (10): identity_map_uses_blocks_and_pages(), new_root(), one_gib_block_when_aligned(), remapping_identically_is_allowed_differently_is_a_conflict(), reports_table_exhaustion(), unmap_page_refuses_blocks_and_missing_tables_without_changing_anything(), unmap_page_removes_only_that_page_and_the_address_can_be_mapped_again(), upper_half_maps_and_translates() (+2 more)

### Community 145 - "Rust Ос Для Pixel 6 Pro: Windows Phone  Windows 1"
Cohesion: 0.25
Nodes (8): MapError, Conflict, ExecutableDevice, OutOfRange, OutOfTables, Unaligned, UserDevice, WritableAndExecutable

### Community 146 - "run"
Cohesion: 0.35
Nodes (3): log(), run(), SleepAnalyze

### Community 147 - "CpuInterface"
Cohesion: 0.13
Nodes (3): CpuInterface, dispatch(), SysregCpuInterface

### Community 148 - "Bar"
Cohesion: 0.29
Nodes (5): Bar, BarKind, Io, Memory32, Memory64

### Community 149 - "virtio-blk/src/lib.rs"
Cohesion: 0.29
Nodes (6): Inflight, Kind, Flush, Read, Write, VirtioBlk

### Community 150 - "fdt/src/lib.rs"
Cohesion: 0.38
Nodes (5): Error, BadLayout, BadMagic, Truncated, UnsupportedVersion

### Community 151 - "BootCell"
Cohesion: 0.15
Nodes (9): ATOMICS, BootCell, MAX_WAIT, SPINS_PER_CHECK, WAIT_LIMIT, PHANDLE, OFF_ON_PANIC, FREQUENCY (+1 more)

### Community 152 - "Kernel architecture"
Cohesion: 0.17
Nodes (11): 1. Shape: a framekernel, 2. Boot path (implemented), 3. Memory management (K2, implemented), 3b. Threads and scheduling (K5, implemented), 3c. User space (K6, implemented), 3d. Devices and DMA (K7, implemented), 3e. DMA isolation (K8, implemented), 4. Hardware abstraction and drivers (+3 more)

### Community 153 - "bench-compare.py"
Cohesion: 0.24
Nodes (6): Cost, collect(), main(), parse(), span(), spread()

### Community 154 - "enable"
Cohesion: 0.13
Nodes (13): clean_dcache(), dcache_line(), enable(), frame_stats(), init_frames(), init_heap(), invalidate_dcache(), is_enabled() (+5 more)

### Community 155 - "BindError"
Cohesion: 0.23
Nodes (7): bind(), BindError, Block, Display, Input, drives(), probe()

### Community 156 - "sys"
Cohesion: 0.21
Nodes (3): disk(), disk_id(), screen()

### Community 157 - "ProbeError"
Cohesion: 0.14
Nodes (12): ProbeError, Absent, Failed, TimedOut, no_psci(), Probe, secondary_uart(), CONTROLLERS (+4 more)

### Community 158 - "test-qemu.sh"
Cohesion: 0.42
Nodes (8): check(), fatal_case(), layout(), median(), power_key(), session(), test-qemu.sh script, watchdog_case()

### Community 159 - "virtio-blk/src/lib.rs"
Cohesion: 0.40
Nodes (4): Blk, reads_whole_sectors(), wait(), writes_reach_the_disk_and_read_back()

### Community 160 - "super"
Cohesion: 0.50
Nodes (3): BitmapAllocator, GRANULE, Heap

### Community 161 - "Outcome"
Cohesion: 0.18
Nodes (10): Outcome, Absent, Bound, Cycle, Early, Failed, Pending, Removed (+2 more)

### Community 162 - "Error"
Cohesion: 0.24
Nodes (4): Error, NotAnInputDevice, Transport, VirtioInput<T, M>

### Community 165 - "linux-bench/src/main.rs"
Cohesion: 0.07
Nodes (22): driver_crates(), drivers_dir(), every_driver_forbids_unsafe_code(), every_driver_has_host_tests(), every_driver_is_a_workspace_member(), every_driver_uses_the_workspace_lints_and_not_the_trusted_core(), Aligned, block_scenarios() (+14 more)

### Community 166 - "interrupts.rs"
Cohesion: 0.40
Nodes (5): decode_specifier(), Trigger, Edge, Level, LOCAL

### Community 167 - "Overflow checks and allocation-failure policy (F5)"
Cohesion: 0.18
Nodes (10): 1. Integer overflow (R10), 2. Allocation failure (R9), Audit, Limits, Overflow checks and allocation-failure policy (F5), Planted-bug controls, Policy, Verification (+2 more)

### Community 170 - "Console"
Cohesion: 0.17
Nodes (4): Console, Writer, Writer<'_, C>, print()

### Community 172 - "Soft watchdog (F4)"
Cohesion: 0.20
Nodes (9): Controls, Cost, Not done, and limits, Planted-bug controls, Report from the induced masked loop (`-smp 2`, `watchdog=200`), Soft watchdog (F4), Verification, What it does (+1 more)

### Community 173 - "A. Rust driver architecture"
Cohesion: 0.20
Nodes (9): A.1 Evidence ledger, A.2 How the GS101 facts constrain the architecture (F), A.3 Options compared (F, with evidence pointers), A.4 Testing strategy evidence, A. Rust driver architecture, B.1 Facts, B.2 Which questions REA can and cannot answer (F), B. REA (Reverse Engineer Anything) (+1 more)

### Community 174 - "Original brief (verbatim)"
Cohesion: 0.20
Nodes (9): 1. Design an optimized boot system, 2. Build independently engineered drivers for each supported device, 3. Determine where we can outperform Google's implementation, 4. Research a modern Rust driver architecture, 5. Use REA for evidence-driven hardware and software investigation, 6. Produce an actionable engineering plan, Original brief (verbatim), RESEARCH TRACK 2: Faster Boot System and Independently Engineered Device Drivers (+1 more)

### Community 175 - "SpawnError"
Cohesion: 0.15
Nodes (10): attrs_for(), load(), spawn(), SpawnError, BadSegment, Map, NoAddressSpace, NotElf (+2 more)

### Community 176 - "DriverEntry"
Cohesion: 0.33
Nodes (10): driver(), DriverEntry, DRIVERS, entry(), fixed(), fixed_pci(), ProbeFn, Fixed (+2 more)

### Community 179 - "wait_until"
Cohesion: 0.29
Nodes (10): alarm_arrives(), faults_at(), gone(), kstack_tests(), sched_tests(), stacks_released(), stale_stack_faults(), thread_names() (+2 more)

### Community 180 - "KernelAllocator"
Cohesion: 0.25
Nodes (5): ALLOCATOR, inject_hit(), KernelAllocator, Error classification and propagation (R8, R9), 1.5 Unknown for lack of evidence

### Community 183 - "Track 2, part 2: Pixel 6 Pro hardware inventory, camera architecture, driver availability"
Cohesion: 0.22
Nodes (8): 1.1 Components and buses (from `gs101-raven-camera.dtsi`, `gs101-isp.dtsi`), 1.2 Who programs what: LWIS + proprietary HAL, 1. Camera architecture (the brief's specific question), 2. Hardware inventory and driver availability, 3. Facts that change the plan (F), 4. Gaps, Sources and method, Track 2, part 2: Pixel 6 Pro hardware inventory, camera architecture, driver availability

### Community 184 - "Next-generation test plan"
Cohesion: 0.22
Nodes (8): 0. What was inspected, 1. The seven existing benchmarks: what they establish, 3. Deliverable 1: coverage gap analysis, 5. Deliverable 3: the first five experiments, 6. Deliverable 4: plan for the sleep result and benchmark reliability, 7. Evidence base and how it applies, 8. Deliverable 5: gate before the first run on the Pixel 6 Pro, Next-generation test plan

### Community 185 - "devices.rs"
Cohesion: 0.09
Nodes (29): Unmanaged, Cmdline, add_function(), bind(), budget(), Devices, DEVICES, Driver (+21 more)

### Community 186 - "linux-kernel"
Cohesion: 0.22
Nodes (9): linux-kernel, name, outputs, permissions, runs-on, timeout-minutes, reused, permissions (+1 more)

### Community 190 - "DisplayError"
Cohesion: 0.25
Nodes (8): bind(), Gpu, DisplayError, Gpu, NoDisplay, fill(), flush(), deadline_ms()

### Community 191 - "BindError"
Cohesion: 0.28
Nodes (5): BindError, AlreadyBound, Device, Driver, NoMemory

### Community 192 - "ordering"
Cohesion: 0.31
Nodes (4): DEPTH, KEEP_GOING, recurse(), thread()

### Community 194 - "Fatal faults: policy, report and event ring (task F1)"
Cohesion: 0.25
Nodes (7): Boot arguments, Fatal faults: policy, report and event ring (task F1), Limits, The event ring, The report, Verification, What changed

### Community 195 - "Documentation"
Cohesion: 0.25
Nodes (8): Adding a document, design, Documentation, guides, plans, research, Step and task IDs, testing

### Community 196 - "Driver framework: investigation"
Cohesion: 0.25
Nodes (7): Beyond drivers, Decision on loadable modules, Driver framework: investigation, Gaps against Linux's driver model, How a driver works today, What is good, What was read

### Community 197 - "env"
Cohesion: 0.25
Nodes (8): env, GH_REPO, GH_TOKEN, LINUX_VERSION, REBUILD, REPEAT, REUSED, env

### Community 198 - "steps"
Cohesion: 0.36
Nodes (8): steps, steps, id, if, name, run, uses, working-directory

### Community 199 - "BindError"
Cohesion: 0.36
Nodes (3): BindError, AlreadyBound, Device

### Community 201 - "main"
Cohesion: 0.39
Nodes (8): bench_solo(), bench_survivor(), bench_yield(), fp_state(), main(), report(), session(), timed()

### Community 203 - "Results"
Cohesion: 0.24
Nodes (23): alloc_failure_tests(), block_class_test(), block_tests(), devgraph_test(), device_tests(), disk_pattern(), disk_shutdown_test(), display_test() (+15 more)

### Community 204 - "AtomicU32"
Cohesion: 0.20
Nodes (6): BRK_HITS, CONTENDED, CountingIrq, DATA_PROBE, SLOW, SlowIrq

### Community 205 - "Rng"
Cohesion: 0.48
Nodes (5): boundary(), iterations(), mutate(), Rng, structure_aware_mutations_never_panic_hang_or_yield_an_unsafe_image()

### Community 206 - "ZoneError"
Cohesion: 0.33
Nodes (4): ZoneError, NoBitmapStorage, RangeCapacity, TooManyRanges

### Community 207 - "Removing and rebinding virtio drivers (D2.7)"
Cohesion: 0.29
Nodes (7): Disk (task A), Display (task B), Driver trait, Input (task C), Ownership, Removing and rebinding virtio drivers (D2.7), Tests

### Community 208 - "First boot on the Pixel 6 Pro (experiment E3 / V3)"
Cohesion: 0.29
Nodes (7): 1. Packaging (host only, measured 2026-12-26), 2. What you need before touching the phone, 3. Procedure (sourced, never run on this phone), 4. Checklist: what each outcome tells you, 5. Debugging a silent kernel, 6. Not in scope for E3, First boot on the Pixel 6 Pro (experiment E3 / V3)

### Community 209 - "Writing a driver"
Cohesion: 0.29
Nodes (6): Checklist before a pull request, Limits today, Pitfalls, Recipe, Rules, Writing a driver

### Community 210 - "Track 2, part 1: Pixel 6 Pro boot chain, what can be replaced, and how boot time is measured"
Cohesion: 0.29
Nodes (6): Evidence ledger, Gaps, Measurement procedures for the stock baseline (to be run by the device owner; nothing was run in this research), Takeaway, Track 2, part 1: Pixel 6 Pro boot chain, what can be replaced, and how boot time is measured, What a custom OS can and cannot change (F, from the ledger)

### Community 211 - "2. Методология и границы исследования"
Cohesion: 0.29
Nodes (7): 2.1 Дата отсечения и проверенные снимки, 2.2 Как устанавливался статус, 2.3 Классы доказательств, 2.4 Ограничения доступа и исполнения, 2.5 Межзаметочные противоречия и их обработка, 2.6 Итоги финальной проверки (этап E брифа), 2. Методология и границы исследования

### Community 212 - "3. Pixel 6 Pro: таблица поддержки"
Cohesion: 0.29
Nodes (7): 3.1 Поддержка подсистем в mainline v7.4-rc7 (вопрос 1), 3.2 Проприетарные прошивки и распространение (вопрос 2), 3.3 GPU GS101: Panfrost и Panthor (вопрос 3), 3.4 Интерфейс модема Exynos 5123 (вопрос 4), 3.5 Отладочный UART (вопрос 5), 3.6 Цепочка загрузки и ограничения (вопрос 6), 3. Pixel 6 Pro: таблица поддержки

### Community 213 - "with"
Cohesion: 0.29
Nodes (7): with, if-no-files-found, key, name, path, restore-keys, retention-days

### Community 214 - "sleep-analyze.py"
Cohesion: 0.43
Nodes (3): main(), parse(), pct()

### Community 215 - "Tickless idle (F2)"
Cohesion: 0.33
Nodes (5): Behaviour, Limits, Measurement (ENR-001, QEMU TCG, 4 CPUs), Tickless idle (F2), Verification

### Community 216 - "Typed kernel errors (F6 and F7, risk R8)"
Cohesion: 0.33
Nodes (5): Not done: what is still `&'static str`, The rule, Typed kernel errors (F6 and F7, risk R8), Verification, What is typed now

### Community 217 - "Pixel 6 Pro: install, test, rollback (simplified)"
Cohesion: 0.33
Nodes (6): 0. Before touching the phone (Mac, safe), 1. Install (one-time unlock, then RAM boot), 2. Test (in order; stop at the first failure), 3. Rollback (least to most drastic), Pixel 6 Pro: install, test, rollback (simplified), Risks

### Community 218 - "Pixel 6 Pro загружает mainline, но ещё не становится телефоном"
Cohesion: 0.33
Nodes (5): 8.1 Последовательность обучения [F — выведено из покрытия тем, а не из источника], 8.2 Таблица ресурсов, 8. Рекомендуемые ресурсы (вопрос 20), 9. Сводная таблица неизвестных, Pixel 6 Pro загружает mainline, но ещё не становится телефоном

### Community 219 - "1. Краткое резюме"
Cohesion: 0.33
Nodes (6): 1. Краткое резюме, Наиболее существенные подтверждённые блокеры, Что зависит от проверки на устройстве, Что остаётся неизвестным, Что технически установлено, Что требует юридической оценки

### Community 220 - "4. Rust-ОС и исследования ядер на Rust"
Cohesion: 0.33
Nodes (6): 4.1 Существующие Rust-ОС (вопрос 7), 4.2 Rust-ОС на реальных смартфонах (вопрос 8), 4.3 Исследовательские статьи о ядрах на Rust (вопрос 9), 4.4 Rust-for-Linux в mainline (вопрос 10), 4.5 Данные о безопасности памяти: Rust против C/C++ (вопрос 11), 4. Rust-ОС и исследования ядер на Rust

### Community 221 - "bench.yml"
Cohesion: 0.33
Nodes (5): concurrency, cancel-in-progress, group, jobs, name

### Community 223 - "6. Исторический опыт и правовые ограничения"
Cohesion: 0.40
Nodes (5): 6.1 Исторические мобильные ОС: пять разных исходов (вопрос 15), 6.2 Сроки, команды и вехи повседневного использования (вопрос 16), 6.3 Правовые риски интерфейса в стиле iOS (вопрос 17), 6.4 Лицензирование Android/AOSP, Linux, vendor-кода, HAL и прошивок (вопрос 18), 6. Исторический опыт и правовые ограничения

### Community 224 - "7. Практическая дорожная карта (вопрос 19)"
Cohesion: 0.40
Nodes (5): 7.1 О сроках: ни одна заметка не подтверждает длительность для одного разработчика, 7.2 Продемонстрированные вехи с датами, 7.3 Предлагаемые вехи (это не продемонстрированный путь для raven), 7.4 Proof of concept против безопасной ежедневной ОС, 7. Практическая дорожная карта (вопрос 19)

### Community 225 - "bench"
Cohesion: 0.40
Nodes (5): name, needs, runs-on, timeout-minutes, bench

### Community 226 - "env"
Cohesion: 0.40
Nodes (5): env, CARGO_INCREMENTAL, CARGO_TERM_COLOR, DEFAULT_LINUX_SHA256, DEFAULT_LINUX_VERSION

### Community 227 - "multi_disk_test"
Cohesion: 0.50
Nodes (4): disk_identity(), identity_reader(), identity_reads(), multi_disk_test()

### Community 230 - "UnmapError"
Cohesion: 0.50
Nodes (4): UnmapError, InBlock, NotCanonical, NotMapped

### Community 234 - "5. Архитектура мобильной ОС"
Cohesion: 0.50
Nodes (4): 5.1 Микроядра и монолитные ядра (вопрос 12), 5.2 iOS и Android: безопасность и энергоменеджмент (вопрос 13), 5.3 Открытые мобильные UI-стеки (вопрос 14), 5. Архитектура мобильной ОС

### Community 236 - "sys_sweep"
Cohesion: 0.67
Nodes (3): raw_call(), Sweep, sys_sweep()

### Community 237 - "block_requests_stay_inside_their_regions"
Cohesion: 0.67
Nodes (3): block_requests_stay_inside_their_regions(), read_sector(), write_sector()

### Community 240 - "smp_tests"
Cohesion: 0.67
Nodes (3): on_all_cpus(), percpu_checks(), smp_tests()

## Knowledge Gaps
- **272 isolated node(s):** `blockdev`, `NotWholeSectors`, `OutOfRange`, `ReadOnly`, `NotBound` (+267 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1881 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **40 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `IrqCell` connect `thread.rs` to `BlockDevice`, `input.rs`, `DT Node Navigation`, `timeline.rs`, `sched.rs`, `interrupts.rs`, `process.rs`, `BootCell`, `ProbeError`, `iommu.rs`, `wait.rs`, `kstack.rs`, `wait.rs`, `interrupts.rs`, `block.rs`, `GICv3 Driver Registers`, `devices.rs`, `Pixel Hardware And Camera Inventory`, `thread.rs`, `kernel/src/pci.rs`, `tick.rs`, `rtc.rs`, `SpinLock`, `Tid`, `process.rs`?**
  _High betweenness centrality (0.101) - this node is a cross-community bridge._
- **What connects `blockdev`, `NotWholeSectors`, `OutOfRange` to the rest of the system?**
  _272 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `BlockDevice` be split into smaller, more focused modules?**
  _Cohesion score 0.059907834101382486 - nodes in this community are weakly interconnected._
- **Why does `3. Deliverable A: the 15 most important architectural risks` connect `tick.rs` to `Console`, `Reliability, energy and performance: architecture research (phase 1)`, `SpinLock`?**
  _High betweenness centrality (0.041) - this node is a cross-community bridge._
- **Should `smmu-v3/src/lib.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.02631578947368421 - nodes in this community are weakly interconnected._
- **Why does `Reliability, energy and performance: architecture research (phase 1)` connect `Reliability, energy and performance: architecture research (phase 1)` to `tick.rs`?**
  _High betweenness centrality (0.041) - this node is a cross-community bridge._
- **Should `selftest.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.047402597402597405 - nodes in this community are weakly interconnected._