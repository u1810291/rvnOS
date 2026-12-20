# Graph Report - OperatingSystems  (2026-12-20)

## Corpus Check
- 100 files · ~141,665 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 9 file(s) not represented in the graph (top: (none) 3, .s 3, .toml 2)

## Summary
- 1941 nodes · 3553 edges · 134 communities (102 shown, 32 thin omitted)
- Extraction: 95% EXTRACTED · 5% INFERRED · 0% AMBIGUOUS · INFERRED: 169 edges (avg confidence: 0.83)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `5fa0b085`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- GS101 Mainline Linux Support
- Page Table Builder
- Kernel MMU And Frame Glue
- Legal And Licensing Risks
- GICv3 Driver Registers
- Bitmap And Heap Allocators
- CPU And GIC Sysregs
- Physical Range Sets
- Pixel Hardware And Camera Inventory
- MMIO Region Access
- PL061 GPIO Driver
- DT Node Navigation
- selftest.rs
- Rust Driver Architecture And REA
- Kernel Interrupt Routing
- Kernel SMP Calls And IPIs
- Graph<T>
- Rust OS Projects Survey
- Roadmap And Learning Resources
- GS101 UART Driver
- PL011 UART Driver
- MMIO Claim Registry
- PL031 RTC Driver
- DT Structure Parsing
- virtio-mmio/src/lib.rs
- DT Graph Builder
- DT Header And Tokens
- MockIo Register Model
- sched/src/lib.rs
- rtc.rs
- DT Top-Level Queries
- kcore/src/smp.rs
- fixtures.rs
- Research Method And Evidence Rules
- GIC Errors And Polling
- Track 1 Report: OS Landscape
- Boot Chain Timing
- Mobile Platform Security
- Rust For Linux Drivers
- Per-CPU Timer Tick
- kcore/src/smp.rs
- Mobile OS History
- GIC CPU Interface Trait
- GIC Driver Tests
- exception.rs
- Roadmap: Planned subsystems pipel
- Research Track 2 Boot Drivers: Rust OS for Pixel 6 Pro
- Papers Rfl Memsafety: Agentic Discovery of Sou
- Sync: atomics_enabled
- BootInfo
- Zones: Ranges
- Architecture: mmbitmap allocator no in
- Proposed 15-milestone roadmap
- Track 2 report: boot path and drivers for Pixel 6 Pro (RU)
- Rust Os Projects: Jeremy Soller
- Cargo: amba
- Lib: ambasrclibrs
- console.rs
- Readme: Device tree fixtures fdt
- IrqCell
- Engine: cell
- Devices: claim_mmio
- thread.rs
- run
- Architecture: kcoreresourcesclaim_mmio
- Rust Ос Для Pixel 6 Pro: Broadcom BCM4389 WiFiBlu
- Fdt
- Lib: be32
- Roadmap: Device graph binding dev
- Misc: PIE selfrelocation R_AAR
- Rust Ос Для Pixel 6 Pro: Google Android memorysaf
- plan.rs
- Papers Rfl Memsafety: Android memorysafety vul
- Architecture Platforms Ui: Chromium 70 memoryunsafe
- Engine: Outcome
- Lib: FakeCpu
- SamsungUart<I>
- Roadmap: BootCell
- Rust Ос Для Pixel 6 Pro: Atmosphere Practical Ver
- Rust OS for Pixel 6 Pro research report
- Timeline: timeliners
- T
- Robustness: robustnessrs
- Esr
- Architecture: Boot path entrys to kern
- Rust Ос Для Pixel 6 Pro: Bootloader antirollback
- Architecture Platforms Ui: GNOME Calls
- History Timelines: Asahi Linux alpha releas
- Ubuntu Touch
- Build and flash Pixel kernels (Kleaf, raviole branches, fastboot)
- Pixel 6 Pro (raven)
- Lib: Io
- 15-milestone single-developer porting roadmap for GS101
- Architecture Platforms Ui: KWin
- Architecture: GICv3 interrupts affinit
- Rust Ос Для Pixel 6 Pro: Apache20 AOSP userspace
- Rust Ос Для Pixel 6 Pro: Asahi Linux
- History Timelines: Jolla
- Cmdline: Cmdlinea
- Test Qemu: testqemush
- Region
- Rust Os Projects: AginxOS Linux  Rust user
- Architecture Platforms Ui: App Standby Buckets
- Architecture Platforms Ui: Lomiri Ubuntu Touch shel
- History Timelines: Boot to Gecko B2G
- align_down
- Build Raven Dtb: buildravendtbsh
- Oriole/Pixel 6 initial board DT patch v2 (boots busybox to shell, 2023-10-10)
- Lib: kcoresrclibrs
- Rust Ос Для Pixel 6 Pro: ACPM firmware interface
- Papers Rfl Memsafety: Rust ashmem module Andro
- Pixel Bootimg: pixelbootimgsh
- Lib: Stringsa
- Rust Ос Для Pixel 6 Pro: Lomiri Ubuntu Touch on M
- Papers Rfl Memsafety: Rust DMA controversy Tor
- Qemu: qemush
- Rust Ос Для Pixel 6 Pro: Firefox OS
- Rust Ос Для Pixel 6 Pro: Plasma Mobile  KWin
- Rust Ос Для Pixel 6 Pro: Sailfish OS Jolla
- Rust Ос Для Pixel 6 Pro: Sxmo
- Rust Ос Для Pixel 6 Pro: Tizen
- Rust Ос Для Pixel 6 Pro: Windows Phone  Windows 1
- Architecture Platforms Ui: Android power profiles b
- Architecture Platforms Ui: Cutie Shell
- Architecture Platforms Ui: The Performance of uKern
- Architecture Platforms Ui: SailfishOS lipstick
- Readme: scriptsqemush interactiv
- Readme: rusttoolchaintoml pinned

## God Nodes (most connected - your core abstractions)
1. `Q19–Q20 notes: Single-developer porting roadmap (Pixel 6 Pro/GS101) and learning resources` - 39 edges
2. `PhysRange` - 35 edges
3. `IrqCell` - 33 edges
4. `t2-2 Hardware inventory and camera notes` - 32 edges
5. `Fdt` - 31 edges
6. `Track 2 report: boot path and drivers for Pixel 6 Pro (RU)` - 31 edges
7. `Node` - 30 edges
8. `MockIo` - 30 edges
9. `Node<'a>` - 29 edges
10. `BootCell` - 28 edges

## Surprising Connections (you probably didn't know these)
- `gic_error()` --references--> `ProbeError`  [EXTRACTED]
  kernel/src/interrupts.rs → crates/devgraph/src/engine.rs
- `OFF_ON_PANIC` --references--> `BootCell`  [EXTRACTED]
  kernel/src/power.rs → crates/kcore/src/sync.rs
- `FREQUENCY` --references--> `BootCell`  [EXTRACTED]
  kernel/src/tick.rs → crates/kcore/src/sync.rs
- `PERIOD` --references--> `BootCell`  [EXTRACTED]
  kernel/src/tick.rs → crates/kcore/src/sync.rs
- `UNHANDLED` --references--> `IrqCell`  [EXTRACTED]
  kernel/src/interrupts.rs → crates/kcore/src/sync.rs

## Import Cycles
- None detected.

## Hyperedges (group relationships)
- **ACPM firmware-mediated power management (PMIC, DVFS, thermal)** — docs_research_notes_rust_ос_для_pixel_6_pro_q01_gs101_mainline_acpm_ipc, docs_research_notes_rust_ос_для_pixel_6_pro_q01_gs101_mainline_exynos_mailbox, docs_research_notes_rust_ос_для_pixel_6_pro_q01_gs101_mainline_s2mpg10_s2mpg11_pmic, docs_research_notes_rust_ос_для_pixel_6_pro_q01_gs101_mainline_cpu_dvfs_acpm_cpufreq, docs_research_notes_rust_ос_для_pixel_6_pro_q01_gs101_mainline_acpm_tmu_thermal [EXTRACTED 1.00]
- **Mali-G78 driver gap across Panfrost/Panthor/Tyr/Mesa** — docs_reports_rust_ос_для_pixel_6_pro_mali_g78_gpu, docs_reports_rust_ос_для_pixel_6_pro_panfrost, docs_reports_rust_ос_для_pixel_6_pro_panthor, docs_reports_rust_ос_для_pixel_6_pro_tyr_driver, docs_reports_rust_ос_для_pixel_6_pro_mesa_panfrost [EXTRACTED 1.00]
- **Confirmed blockers to a phone OS on Pixel 6 Pro** — docs_reports_rust_ос_для_pixel_6_pro_decon_trigger_blocker, docs_reports_rust_ос_для_pixel_6_pro_mali_g78_gpu, docs_reports_rust_ос_для_pixel_6_pro_gs101_pcie_controller, docs_reports_rust_ос_для_pixel_6_pro_exynos_5123_modem, docs_reports_rust_ос_для_pixel_6_pro_google_vendor_license, docs_reports_rust_ос_для_pixel_6_pro_anti_rollback, docs_reports_rust_ос_для_pixel_6_pro_gpl_derivation_question [EXTRACTED 1.00]
- **Pixel 6 Pro boot chain for custom kernels** — docs_reports_rust_ос_для_pixel_6_pro_lk_pixel_loader, docs_reports_rust_ос_для_pixel_6_pro_avb_2_0, docs_reports_rust_ос_для_pixel_6_pro_boot_image_v4, docs_reports_rust_ос_для_pixel_6_pro_vendor_boot, docs_reports_rust_ос_для_pixel_6_pro_fastboot_stage_boot, docs_reports_rust_ос_для_pixel_6_pro_anti_rollback, docs_reports_rust_ос_для_pixel_6_pro_linaro_pixelscripts [EXTRACTED 1.00]
- **Framekernel trust layers: unsafe kcore/mmio under safe drivers and kernel** — readme_kcore_crate, readme_mmio_crate, readme_drivers_crate, readme_kernel_crate, docs_kernel_architecture_unsafe_confinement, docs_kernel_architecture_framekernel [EXTRACTED 1.00]
- **GS101/Pixel 6 upstream bring-up sequence (board DT -> 6.8 -> UFS -> simplefb)** — docs_research_notes_rust_ос_для_pixel_6_pro_q19_20_roadmap_resources_oriole_board_dt_patch, docs_research_notes_rust_ос_для_pixel_6_pro_q19_20_roadmap_resources_linux_6_8, docs_research_notes_rust_ос_для_pixel_6_pro_q19_20_roadmap_resources_ufs_exynos_gs101_series, docs_research_notes_rust_ос_для_pixel_6_pro_q19_20_roadmap_resources_pixel6_simplefb_series, docs_research_notes_rust_ос_для_pixel_6_pro_q19_20_roadmap_resources_earlycon [EXTRACTED 1.00]
- **Historical mobile OS outcomes (Firefox OS, Ubuntu Touch, Windows Phone, Tizen, Sailfish OS)** — docs_research_notes_rust_ос_для_pixel_6_pro_q15_16_history_timelines_firefox_os, docs_research_notes_rust_ос_для_pixel_6_pro_q15_16_history_timelines_ubuntu_touch, docs_research_notes_rust_ос_для_pixel_6_pro_q15_16_history_timelines_windows_10_mobile, docs_research_notes_rust_ос_для_pixel_6_pro_q15_16_history_timelines_tizen, docs_research_notes_rust_ос_для_pixel_6_pro_q15_16_history_timelines_sailfish_os [EXTRACTED 1.00]
- **K2 memory bring-up: plan, identity map, MMU enable, frames, heap** — docs_kernel_architecture_memory_plan, docs_kernel_architecture_identity_map, docs_kernel_architecture_mmu_enable_sequence, docs_kernel_architecture_frame_allocator, docs_kernel_architecture_kernel_heap, docs_kernel_architecture_w_x_enforcement [EXTRACTED 1.00]
- **Open-source mobile shells built on Linux/Wayland userspace** — docs_research_notes_rust_ос_для_pixel_6_pro_q12_14_architecture_platforms_ui_phosh, docs_research_notes_rust_ос_для_pixel_6_pro_q12_14_architecture_platforms_ui_plasma_mobile, docs_research_notes_rust_ос_для_pixel_6_pro_q12_14_architecture_platforms_ui_lomiri, docs_research_notes_rust_ос_для_pixel_6_pro_q12_14_architecture_platforms_ui_sxmo [EXTRACTED 1.00]
- **Pixel 6 Pro camera pipeline (sensor → I²C/CSI-2 PHY → CSIS DMA → SysMMU → ISP, programmed via LWIS by Lyric HAL)** — docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_camera_sensors, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_hsi2c_camera_buses, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_combo_dphy_cphy, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_csis_receivers, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_sysmmu_v8, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_isp_pipeline, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_lwis, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_lyric_hal [EXTRACTED 1.00]
- **Pixel 6 Pro experiment and device milestone chain** — docs_kernel_roadmap_e3_v3_first_pixel_boot, docs_kernel_roadmap_e4_s2mpu_sysmmu_dump, docs_kernel_roadmap_e5_v4_splash_fill, docs_kernel_roadmap_v5_cmu_pinctrl_usi_drivers, docs_kernel_roadmap_v6_ufs_usb_console, docs_kernel_roadmap_v7_sec_ts_touch, docs_kernel_roadmap_v8_dpu_panel [EXTRACTED 1.00]
- **Per-artefact licensing of a Pixel 6 Pro OS image** — docs_research_notes_rust_ос_для_pixel_6_pro_q17_18_legal_licensing_linux_kernel_license_gpl2_syscall_note, docs_research_notes_rust_ос_для_pixel_6_pro_q17_18_legal_licensing_apache_2_0, docs_research_notes_rust_ос_для_pixel_6_pro_q17_18_legal_licensing_pixel_vendor_binaries, docs_research_notes_rust_ос_для_pixel_6_pro_q17_18_legal_licensing_linux_firmware_whence, docs_research_notes_rust_ос_для_pixel_6_pro_q17_18_legal_licensing_bionic_libc, docs_research_notes_rust_ос_для_pixel_6_pro_q17_18_legal_licensing_mali_kbase_gpu_driver [EXTRACTED 1.00]
- **Rust drivers in mainline Linux at v7.4-rc7** — docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_ax88796b_phy, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_qt2025_phy, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_drm_panic_qr, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_rnull, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_tyr, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_rust_binder, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_nova_core, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_nova_drm, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_rcpufreq_dt, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_pwm_th1520 [EXTRACTED 1.00]
- **Rust OS boots on commercial smartphones (screen/console only)** — docs_research_notes_rust_ос_для_pixel_6_pro_q07_08_rust_os_projects_redox_pixel3, docs_research_notes_rust_ос_для_pixel_6_pro_q07_08_rust_os_projects_redox_key2le, docs_research_notes_rust_ос_для_pixel_6_pro_q07_08_rust_os_projects_kestrel_oneplus6 [EXTRACTED 1.00]
- **s5123 CP bring-up: GPIO power sequence, SPI boot, PCIe link, SIT/SIPC IPC** — docs_research_notes_rust_ос_для_pixel_6_pro_q02_04_firmware_gpu_modem_cp_gpio_power_sequence, docs_research_notes_rust_ос_для_pixel_6_pro_q02_04_firmware_gpu_modem_cp_spi_boot, docs_research_notes_rust_ос_для_pixel_6_pro_q02_04_firmware_gpu_modem_gs101_pcie_rc, docs_research_notes_rust_ос_для_pixel_6_pro_q02_04_firmware_gpu_modem_sit_sipc5_protocol, docs_research_notes_rust_ос_для_pixel_6_pro_q02_04_firmware_gpu_modem_samsung_cpif, docs_research_notes_rust_ос_для_pixel_6_pro_q02_04_firmware_gpu_modem_exynos_modem_5123 [EXTRACTED 1.00]
- **Boot-time measurement toolkit (stock baseline and own-kernel timestamps)** — docs_research_notes_трек_2_загрузка_и_драйверы_t2_1_boot_chain_timing_ro_boot_boottime, docs_research_notes_трек_2_загрузка_и_драйверы_t2_1_boot_chain_timing_bootstat, docs_research_notes_трек_2_загрузка_и_драйверы_t2_1_boot_chain_timing_boot_analysis_tools, docs_research_notes_трек_2_загрузка_и_драйверы_t2_1_boot_chain_timing_stock_baseline_procedure, docs_reports_трек_2_загрузка_и_драйверы_pixel_6_pro_cntvct_timestamps, docs_reports_трек_2_загрузка_и_драйверы_pixel_6_pro_benchmark_plan [INFERRED 0.85]
- **DMA safety depends on IOMMU control (SysMMU v8 / S2MPU) before driver isolation** — docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_sysmmu_v8, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_s2mpu, docs_research_notes_трек_2_загрузка_и_драйверы_t2_3_rust_driver_arch_rea_rfl_dma_coherent, docs_research_notes_трек_2_загрузка_и_драйверы_t2_3_rust_driver_arch_rea_framekernel, docs_reports_трек_2_загрузка_и_драйверы_pixel_6_pro_e4_dma_state [INFERRED 0.85]
- **Pixel 6 Pro custom kernel boot flow** — docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_bootloader_unlock, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_disable_verification, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_lk_pixel_loader, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_avb2, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_boot_header_v4, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_vendor_boot, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_dtbo_board_id_overlays, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_bootloader_dt_constraints [INFERRED 0.85]

## Communities (134 total, 32 thin omitted)

### Community 0 - "GS101 Mainline Linux Support"
Cohesion: 0.05
Nodes (75): Q1 — Mainline Linux support for GS101 (Pixel 6/6 Pro) per subsystem, ACPM firmware IPC (exynos-acpm), ACPM-TMU thermal driver (v7.4-rc1, no DT node), André Draszik (Linaro), clk-gs101 CMU clock driver, CPU DVFS via ACPM clocks + cpufreq-dt OPP tables, Google downstream kernel/gs + kernel/google-modules, Exynos mailbox (google,gs101-mbox) (+67 more)

### Community 1 - "Page Table Builder"
Cohesion: 0.05
Nodes (49): PhysTables<A>, ADDR_MASK, AF, AP_READ_ONLY, ATTR_INDEX_DEVICE, ATTR_INDEX_MASK, ATTR_INDEX_NORMAL, Attributes (+41 more)

### Community 2 - "Kernel MMU And Frame Glue"
Cohesion: 0.05
Nodes (40): alloc_frames(), alloc_pages_raw(), ALLOCATOR, clean_dcache(), __data_start, dcache_line(), EARLY_POOL_PAGES, enable() (+32 more)

### Community 3 - "Legal And Licensing Risks"
Cohesion: 0.07
Nodes (40): Q17–Q18 notes: Legal risks of iOS-like UI; licensing of Linux, AOSP, vendor code, firmware, Android brand guidelines (Android/Google Play trademarks), AOSP licensing policy (Apache-2.0 preferred, avoids LGPL), Apache License 2.0, Apple Guidelines for Using Apple Trademarks and Copyrights, Apple patents '647 quick links / '721 slide-to-unlock / '172 autocorrect, Apple UI utility patents '381 / '915 / '163, Apple v. Microsoft, 35 F.3d 1435 (9th Cir. 1994) - not opened (+32 more)

### Community 4 - "GICv3 Driver Registers"
Cohesion: 0.05
Nodes (32): CTLR, CTLR_ARE_NS, CTLR_ENABLE_G1, CTLR_ENABLE_G1A, CTLR_RWP, DEFAULT_POLL_LIMIT, DEFAULT_PRIORITY, finds_redistributor_by_affinity() (+24 more)

### Community 5 - "Bitmap And Heap Allocators"
Cohesion: 0.11
Nodes (16): alignment_and_contiguity(), alloc_free_round_trip(), allocator(), BitmapAllocator, BitmapAllocator<'a>, double_free_and_bad_reserve_are_rejected(), Error, NotAllocated (+8 more)

### Community 6 - "CPU And GIC Sysregs"
Cohesion: 0.07
Nodes (13): affinity(), mpidr(), SELFTEST_BRK_IMM, enable_group1(), enable_system_registers(), end_of_interrupt(), isb(), send_sgi1() (+5 more)

### Community 7 - "Physical Range Sets"
Cohesion: 0.14
Nodes (9): add_merges_overlapping_and_adjacent(), Builder, Builder<N>, capacity_error_leaves_set_unchanged(), CapacityError, PhysRange, r(), RangeSet<N> (+1 more)

### Community 8 - "Pixel Hardware And Camera Inventory"
Cohesion: 0.13
Nodes (31): Initialization dependency graph (PSCI, CMU, ACPM, SysMMU, UFS, USB, simplefb, touch) (§4.2), deferred_probe_timeout=60 probe-order constraint (T2-B08), t2-2 Hardware inventory and camera notes, ACPM firmware (DVFS, regulators, thermal), AoC (Always-on Compute) DSP + aoc.bin, Wi-Fi/BT Broadcom BCM4389, Pixel 6 Pro camera architecture: I²C control + MIPI CSI-2 data (not PCIe), Camera sensors GN1, IMX663, IMX386, IMX586 (+23 more)

### Community 9 - "MMIO Region Access"
Cohesion: 0.12
Nodes (8): check_access(), MmioRegion, MmioView, read32(), read64(), &T, write32(), write64()

### Community 10 - "PL061 GPIO Driver"
Cohesion: 0.10
Nodes (19): DIR, Edge, Both, Falling, Rising, gpio(), IBE, IC (+11 more)

### Community 11 - "DT Node Navigation"
Cohesion: 0.17
Nodes (4): be32(), Node<'a>, phandle_list(), Strings

### Community 12 - "selftest.rs"
Cohesion: 0.07
Nodes (19): FRAMES, BRK_HITS, CONTENDED, DATA_PROBE, EXPECTED_FAULT, FAULT_ESR, gone(), HIGH_RAN_AT (+11 more)

### Community 13 - "Rust Driver Architecture And REA"
Cohesion: 0.20
Nodes (18): Open drivers: licenses and maturity (§5.2), Rust driver architecture recommendation: framekernel (§7.2), t2-3 Rust driver architecture and REA notes, Asterinas framekernel, Kestrel (framekernel, OnePlus 6), Microkernel (drivers as processes) option, MINIX 3 Failure Resilience for Device Drivers (DSN 2007), Monolithic Rust kernel option (+10 more)

### Community 14 - "Kernel Interrupt Routing"
Cohesion: 0.14
Nodes (18): decode_specifier(), Trigger, Edge, Level, Gic, GIC, gic_error(), HANDLERS (+10 more)

### Community 15 - "Kernel SMP Calls And IPIs"
Cohesion: 0.13
Nodes (21): Call, call_async(), call(), CpuDesc, cpus(), CPUS, IPI_CALL, IPI_PING (+13 more)

### Community 16 - "Graph<T>"
Cohesion: 0.18
Nodes (5): Entry, Graph, Graph<T>, NodeId, Failed

### Community 17 - "Rust OS Projects Survey"
Cohesion: 0.11
Nodes (22): Aero, ArceOS, aster-device (safe-Rust device model), Asterinas, Q7-Q8: Rust OS projects and Rust OS on real smartphones, Hermit unikernel, Hubris (Oxide), Kerla (+14 more)

### Community 18 - "Roadmap And Learning Resources"
Cohesion: 0.13
Nodes (22): Q19–Q20 notes: Single-developer porting roadmap (Pixel 6 Pro/GS101) and learning resources, Arm Architecture Reference Manual A-profile (DDI 0487, Issue L.b), Arm 'Learn the architecture' AArch64 guides (exception model, MMU, GIC, timer), ARM System Developer's Guide (Sloss, Symes, Wright, 2004), The Asterinas Book (Rust framekernel, Linux ABI), Cortex-X1/A76/A55 Technical Reference Manuals (not opened), Devicetree Specification v0.4 (2023-06-28), docs.kernel.org (built from 7.4.0-rc7) (+14 more)

### Community 19 - "GS101 UART Driver"
Cohesion: 0.12
Nodes (18): DEFAULT_SPIN_LIMIT, fifo_mode_waits_for_tx_full_to_clear(), fifo_receive_uses_count_and_full_flag(), fifo_uart(), never_reconfigures_the_port(), non_fifo_mode_waits_for_tx_buffer_empty(), SamsungUart, UFCON (+10 more)

### Community 20 - "PL011 UART Driver"
Cohesion: 0.12
Nodes (15): CR, CR_RXE, CR_TXE, CR_UARTEN, DEFAULT_SPIN_LIMIT, DR, enable_preserves_other_control_bits(), FR (+7 more)

### Community 21 - "MMIO Claim Registry"
Cohesion: 0.13
Nodes (18): add_ram(), claim_mmio(), ClaimError, AddressOverflow, AlreadyClaimed, Empty, MapFailed, OverlapsRam (+10 more)

### Community 22 - "PL031 RTC Driver"
Cohesion: 0.10
Nodes (13): CR, DateTime, DR, ICR, IMSC, MR, PART_NUMBER, Pl031 (+5 more)

### Community 23 - "DT Structure Parsing"
Cohesion: 0.18
Nodes (8): align4(), Children<'a>, cstr(), Node, NodeIter<'a>, NodePath, Property, PropIter<'a>

### Community 24 - "virtio-mmio/src/lib.rs"
Cohesion: 0.19
Nodes (10): DEVICE_ID, Error, BadMagic, UnsupportedVersion, identify(), Identity, MAGIC, MAGIC_VALUE (+2 more)

### Community 25 - "DT Graph Builder"
Cohesion: 0.17
Nodes (18): Binding, build(), device_of(), DriverMatch, DtGraph, is_within(), Unmanaged, CMUS (+10 more)

### Community 26 - "DT Header And Tokens"
Cohesion: 0.09
Nodes (20): be64(), CELL_LISTS, Children, Cpu, FDT_BEGIN_NODE, FDT_END_NODE, FDT_MAGIC, FDT_NOP (+12 more)

### Community 27 - "MockIo Register Model"
Cohesion: 0.09
Nodes (13): Access, Read32, Read64, Write32, Write64, misaligned_access_panics(), MockIo, out_of_bounds_access_panics() (+5 more)

### Community 28 - "sched/src/lib.rs"
Cohesion: 0.05
Nodes (56): Cpu, Error, BadCpu, BadPriority, BadTid, NotCurrent, exit_and_reap(), fairness_simulation() (+48 more)

### Community 29 - "rtc.rs"
Cohesion: 0.13
Nodes (15): ProbeError, Absent, Failed, TimedOut, Driver, driver(), DRIVERS, no_psci() (+7 more)

### Community 31 - "kcore/src/smp.rs"
Cohesion: 0.16
Nodes (18): call(), call3(), Conduit, Hvc, Smc, cpu_on(), CPU_ON, PSCI_VERSION (+10 more)

### Community 32 - "fixtures.rs"
Cohesion: 0.12
Nodes (5): QEMU, QEMU_EL2, RAVEN, raven_uart_depends_on_cmu_pinctrl_and_gic(), suppliers()

### Community 33 - "Research Method And Evidence Rules"
Cohesion: 0.17
Nodes (15): MASTER_RESEARCH_PROMPT, Mandatory Citation Protocol, Evidence Classification A–H, Evidence Ledger, Required final report structure (in Russian), Q12 Microkernels versus monolithic kernels, Q19 Single-developer kernel-porting roadmap, Q1 GS101 mainline Linux support (+7 more)

### Community 34 - "GIC Errors And Polling"
Cohesion: 0.19
Nodes (9): Distributor<D>, Error, BadIntId, NoSystemRegisters, Timeout, poll(), Redistributor<R>, set_priority() (+1 more)

### Community 35 - "Track 1 Report: OS Landscape"
Cohesion: 0.19
Nodes (12): Asterinas framekernel, ASTERINAS framekernel paper (USENIX ATC 2025), Hermit unikernel, Hubris, Kestrel framekernel, moss kernel, RedLeaf: Isolation and Communication in a Safe Operating System (OSDI 2020), Redox OS (+4 more)

### Community 36 - "Boot Chain Timing"
Cohesion: 0.20
Nodes (18): ABL requirements for our image (header v4, /chosen/bootargs, fastboot boot) (§3.2), Benchmark plan M1–M8 (§9), Boot levers sized by Google measurements (§3.4), Boot stages and who controls them (§3.1), t2-1 Boot chain timing notes, ABL (LK-based pixel_loader), Asynchronous probing, AVB ORANGE/YELLOW warning screen (~10 s, T2-B05) (+10 more)

### Community 37 - "Mobile Platform Security"
Cohesion: 0.15
Nodes (10): Zircon (Fuchsia kernel), Android hardware-backed Keystore (TEE), Apple Platform Security guide (Aug 2026), Q12-Q14: Kernel architecture, iOS/Android security and power, mobile UI stacks, DriverKit (user-space drivers), Fuchsia Driver Framework v2 (driver hosts), IOKit, Secure Enclave (+2 more)

### Community 38 - "Rust For Linux Drivers"
Cohesion: 0.13
Nodes (16): Asix AX88796B Rust PHY driver, DRM panic QR code (Rust), Miguel Ojeda, nova-core (NVIDIA GSP), nova-drm, Pixel 6 Pro, T-HEAD TH1520 PWM (Rust), AMCC QT2025 Rust PHY driver (+8 more)

### Community 39 - "Per-CPU Timer Tick"
Cohesion: 0.18
Nodes (14): arm_first_tick(), frequency(), FREQUENCY, HZ, on_tick(), PERIOD, period(), probe() (+6 more)

### Community 40 - "kcore/src/smp.rs"
Cohesion: 0.14
Nodes (15): is_online(), kcore_secondary_main(), kernel_secondary_main(), MAX_CPUS, ONLINE, SECONDARIES_STARTED, SecondaryBoot, STACK_PAGES (+7 more)

### Community 41 - "Mobile OS History"
Cohesion: 0.17
Nodes (13): Q15–Q16 notes: Historical mobile OS outcomes and hardware-enablement timelines, Librem 5 (Purism), Nura Assembly (31 members), Nura v26.12 release (2026-12-18), OnePlus 6 (SDM845) Nura port, PinePhone (postmarketOS Community Edition), Pixel 6 Pro (google-raven) Nura testing port, postmarketOS (renamed Nura, 2026-09-27) (+5 more)

### Community 42 - "GIC CPU Interface Trait"
Cohesion: 0.14
Nodes (3): CpuInterface, dispatch(), SysregCpuInterface

### Community 43 - "GIC Driver Tests"
Cohesion: 0.13
Nodes (12): Distributor, distributor_init_sequence(), distributor_reports_rwp_timeout(), enable_sgi(), enable_spi_configures_route_trigger_priority(), enable_virtual_timer_ppi(), find_redistributor(), irouter_value() (+4 more)

### Community 44 - "exception.rs"
Cohesion: 0.14
Nodes (17): EC_BRK64, EC_DABT_CURRENT, EC_DABT_LOWER, EC_IABT_CURRENT, EC_IABT_LOWER, EC_PC_ALIGN, EC_SERROR, EC_SP_ALIGN (+9 more)

### Community 45 - "Roadmap: Planned subsystems pipel"
Cohesion: 0.21
Nodes (14): Planned subsystems pipeline (frames to compositor), E3/V3: first Pixel boot over UART, E4: S2MPU/SysMMU state dump, E5/V4: cont_splash_mem colour fill, K5: Scheduler, K6: User space (EL0, syscalls, ELF loader), K7: QEMU virtio devices (blk, gpu, input), Roadmap: QEMU to Pixel 6 Pro (+6 more)

### Community 46 - "Research Track 2 Boot Drivers: Rust OS for Pixel 6 Pro"
Cohesion: 0.21
Nodes (9): Hardware and driver compatibility matrix (§5), Where Google can be outperformed (§6), RESEARCH_TRACK_2_BOOT_DRIVERS brief, Investigate real camera communication architecture (not PCIe), Driver implementation categories 1–5 (public spec … unsupported), Brief §6: Actionable engineering plan (8 deliverables), Brief §2: Independently engineered drivers and hardware inventory, Brief §1: Design an optimized boot system (+1 more)

### Community 47 - "Papers Rfl Memsafety: Agentic Discovery of Sou"
Cohesion: 0.16
Nodes (15): Agentic Discovery of Soundness Bugs in Safe Rust Bindings (arXiv 2026), Atmosphere: Practical Verified Kernels with Rust and Verus (SOSP 2025), The Case for Writing a Kernel in Rust (APSys 2017), Q9-Q11: Rust OS papers, Rust-for-Linux status, memory-safety data, FerroLens (arXiv preprint 2026), RedLeaf: Isolation and Communication in a Safe OS (OSDI 2020), Memory-Safety Challenge Considered Solved? Study with All Rust CVEs, Understanding memory and thread safety practices in real-world Rust (PLDI 2020) (+7 more)

### Community 48 - "Sync: atomics_enabled"
Cohesion: 0.26
Nodes (4): atomics_enabled(), SpinLock, OUTPUT, DIST_LOCK

### Community 49 - "BootInfo"
Cohesion: 0.21
Nodes (13): BOOT_INFO, BootInfo, dtb_slice(), __image_end, kcore_boot_main(), kernel_main(), MAX_DTB_SIZE, banner() (+5 more)

### Community 50 - "Zones: Ranges"
Cohesion: 0.25
Nodes (11): words_for(), Ranges, discontiguous_banks_allocate_only_usable_memory(), layout(), MAX_ZONES, MIB, r(), too_many_banks() (+3 more)

### Community 51 - "Architecture: mmbitmap allocator no in"
Cohesion: 0.20
Nodes (12): mm::bitmap allocator (no in-band metadata), Frame allocator (4 KiB zones per RAM range), TTBR0 identity map (4 KiB granule, 48-bit VA), Kernel heap (16-byte units, next-fit), Memory plan (ram / map / usable sets), MMU enable sequence (kcore::mm::enable), kcore::mm::OwnedFrames, W^X enforcement (mapping API, descriptors, SCTLR_EL1.WXN) (+4 more)

### Community 52 - "Proposed 15-milestone roadmap"
Cohesion: 0.18
Nodes (11): arm64 Linux boot protocol, Arm Architecture Reference Manual (DDI 0487), CS140e (Rust on AArch64 course), fastboot stage + fastboot boot (RAM boot), GICv3 interrupt controller, Recommended learning resources, Linaro pixelscripts, MIT 6.1810 / xv6 (+3 more)

### Community 53 - "Track 2 report: boot path and drivers for Pixel 6 Pro (RU)"
Cohesion: 0.18
Nodes (14): Track 2 report: boot path and drivers for Pixel 6 Pro (RU), CNTVCT_EL0 phase timestamps (T0) built-in measurement, E3: ABL boots non-Linux image, report CurrentEL over UART, E4: read S2MPU/SysMMU state at kernel entry, Quick validation experiments E1–E8 (§11.2), Proposed boot architecture phases 0–4 (§4.1), REA usefulness assessment (§8), Boot safety and recovery: avb_custom_key, A/B slots, ramoops, fastboot (+6 more)

### Community 54 - "Rust Os Projects: Jeremy Soller"
Cohesion: 0.16
Nodes (13): Jeremy Soller, Kestrel on OnePlus 6 (SDM845, enchilada), Orbital (Redox display/login), Paul Sajna (sajattack), postmarketOS, Redox issue #367 / 2015 Lumia photo, Redox OS on BlackBerry KEY2 LE (Sep 2025), Redox OS (+5 more)

### Community 55 - "Cargo: amba"
Cohesion: 0.26
Nodes (15): amba, devgraph, fdt, gic-v3, hal, kcore, kernel, mm (+7 more)

### Community 56 - "Lib: ambasrclibrs"
Cohesion: 0.24
Nodes (10): CELL_ID0, decodes_ids(), DESIGNER_ARM, expect(), fake_id(), id_word(), identify(), PERIPH_ID0 (+2 more)

### Community 57 - "console.rs"
Cohesion: 0.11
Nodes (11): Pl011, Console, Writer, Writer<'_, C>, CONSOLE, EarlyConsole, Pl011, Samsung (+3 more)

### Community 58 - "Readme: Device tree fixtures fdt"
Cohesion: 0.18
Nodes (12): Device tree fixtures (fdt tests), gs101-raven-mainline.dtb (Pixel 6 Pro mainline DT), qemu-virt-gicv3.dtb, qemu-virt-gicv3-el2.dtb (virtualization=on, PSCI over SMC), qemu-virt-gicv3-smp4.dtb, What runs where (QEMU vs Pixel matrix), crates/drivers (pl011, samsung-uart, gic-v3, amba, pl031, pl061, virtio-mmio), crates/fdt (device tree parser, forbid(unsafe_code)) (+4 more)

### Community 59 - "IrqCell"
Cohesion: 0.15
Nodes (12): HEAP, ROOT, ATOMICS, BootCell, IrqCell, Controller, CONTROLLER, KEY_POWER (+4 more)

### Community 60 - "Engine: cell"
Cohesion: 0.27
Nodes (8): absent_devices_block_dependents_but_are_healthy(), clock(), cycles_are_reported_not_probed(), diamond_probes_in_dependency_order_with_waves(), early_nodes_satisfy_dependents_and_are_not_probed(), failure_skips_only_dependents(), optional_edge_on_a_cycle_is_relaxed(), optional_edges_order_but_never_block()

### Community 61 - "Devices: claim_mmio"
Cohesion: 0.27
Nodes (8): Summary, Cmdline, Devices, DEVICES, print(), print_devices(), probe_all(), PROBE_BUDGET_MS

### Community 62 - "thread.rs"
Cohesion: 0.15
Nodes (17): adopt_current(), Context, create(), current(), CURRENT, ENTRIES, EntryTable, finish_switch() (+9 more)

### Community 63 - "run"
Cohesion: 0.40
Nodes (10): devgraph_test(), frame_test(), heap_test(), mmu_tests(), Results, rtc_tests(), run(), sched_tests() (+2 more)

### Community 64 - "Architecture: kcoreresourcesclaim_mmio"
Cohesion: 0.23
Nodes (10): kcore::resources::claim_mmio (capability issuance), mmio::Io trait (bounds/alignment-checked access), Kernel Architecture, MmioRegion (single ldr/str), mmio::mock::MockIo, simplefb blocked by DECON trigger, EL1 virtual timer (100 Hz, absolute deadlines), GS101 'Non compliant PSCI firmware' risk (Q6-22) (+2 more)

### Community 65 - "Rust Ос Для Pixel 6 Pro: Broadcom BCM4389 WiFiBlu"
Cohesion: 0.20
Nodes (10): Broadcom BCM4389 Wi-Fi/Bluetooth, cpif vendor modem driver, Exynos 5123 modem, Google vendor kernel (google-modules, kernel/gs), Google Developer Software License Agreement (vendor binaries), GS101 PCIe controller (absent in mainline), Google Tensor GS101 SoC, linux-firmware repository (+2 more)

### Community 66 - "Fdt"
Cohesion: 0.23
Nodes (11): Fdt, NodeIter, PropIter, gic_regions(), virtual_timer_cells(), init(), plan(), range() (+3 more)

### Community 67 - "Lib: be32"
Cohesion: 0.38
Nodes (5): Error, BadLayout, BadMagic, Truncated, UnsupportedVersion

### Community 68 - "Roadmap: Device graph binding dev"
Cohesion: 0.24
Nodes (7): Device graph binding (devgraph::dt::build), Optional supplier edges, Finding: GS101 DT CMU-sysreg cycles, Candidate: enable MMU earlier from entry.s, devgraph.fail fault injection, K3: Device dependency graph, crates/devgraph (device dependency graph from the DT)

### Community 69 - "Misc: PIE selfrelocation R_AAR"
Cohesion: 0.22
Nodes (5): PIE self-relocation (R_AARCH64_RELATIVE only), K0: Boots in QEMU, reproducible baseline, kernel/ (boot orchestration + services, deny(unsafe_code)), link.ld (PIE link at 0, Image layout, NOLOAD BSS + boot stack), build.sh script

### Community 70 - "Rust Ос Для Pixel 6 Pro: Google Android memorysaf"
Cohesion: 0.22
Nodes (11): Google Android memory-safety vulnerability data, FerroLens preprint (arXiv 2612.15912), Mali-G78 GPU (Valhall JM), Mesa Panfrost (pan_model.c), Panfrost driver, Panthor driver, Rust for Linux: Understanding the Security Impact (ACSAC 2024), An Empirical Study of Rust-for-Linux (USENIX ATC 2024) (+3 more)

### Community 71 - "plan.rs"
Cohesion: 0.17
Nodes (11): init_frames(), PAGE_SHIFT, PAGE_SIZE, compute(), MAX_RANGES, Plan, Reservation, RangeSet (+3 more)

### Community 72 - "Papers Rfl Memsafety: Android memorysafety vul"
Cohesion: 0.22
Nodes (8): Android memory-safety vulnerability metrics (Google, 2022-2025), CVE-2025-48530 (CrabbyAVIF near-miss), Memory Safe Languages in Android 13 (Google, Dec 2022), Eliminating Memory Safety Vulnerabilities at the Source (Google, Sep 2024), Rust in Android: move fast and fix things (Google, Nov 2025), GS101 (Google Tensor) GPU question, panfrost driver (Mali-G68/G78), Tyr (Rust Arm Mali CSF GPU driver)

### Community 73 - "Architecture Platforms Ui: Chromium 70 memoryunsafe"
Cohesion: 0.22
Nodes (10): Chromium ~70% memory-unsafety bugs, MSRC ~70% of CVEs (unverified), Rust for Linux: Security Impact of Rust in the Linux Kernel (ACSAC 2024), The jury is in: Monolithic OS design is flawed (Biggs, Lee, Heiser 2018), Tensor GS101 (Pixel 6 Pro SoC), OKL4 on Motorola Evoke QA4, seL4 microkernel, seL4: Formal Verification of an OS Kernel (SOSP 2009) (+2 more)

### Community 74 - "Engine: Outcome"
Cohesion: 0.22
Nodes (8): Outcome, Absent, Bound, Cycle, Early, Pending, Skipped, TimedOut

### Community 77 - "SamsungUart<I>"
Cohesion: 0.31
Nodes (3): only_32_bit_accesses(), SamsungUart<I>, wedged_uart_drops_output()

### Community 79 - "Roadmap: BootCell"
Cohesion: 0.22
Nodes (6): BootCell, Probe waves, FIFO ticket spinlocks (IrqCell, SpinLock), Cross-CPU call mailbox and IPI ping, K4: SMP, Secondary CPU bring-up via PSCI CPU_ON

### Community 80 - "Rust Ос Для Pixel 6 Pro: Atmosphere Practical Ver"
Cohesion: 0.29
Nodes (7): The jury is in: Monolithic OS design is flawed (Biggs, Lee, Heiser 2018), The Performance of u-Kernel-Based Systems (L4Linux, SOSP 1997), OKL4 on Motorola Evoke, seL4 microkernel, seL4: Formal Verification of an OS Kernel (SOSP 2009), XNU hybrid kernel, Zircon (Fuchsia kernel)

### Community 82 - "Rust OS for Pixel 6 Pro research report"
Cohesion: 0.22
Nodes (7): Rust OS for Pixel 6 Pro research report, GPL-2.0 (Linux kernel license), Linux mainline v7.4-rc7, Linux-syscall-note boundary, GS101 power domains series v8, SFC v. Vizio, UFS storage (google,gs101-ufs)

### Community 83 - "Timeline: timeliners"
Cohesion: 0.33
Nodes (8): mark(), MAX, print(), record(), since_entry_us(), snapshot(), Timeline, TIMELINE

### Community 85 - "Robustness: robustnessrs"
Cohesion: 0.36
Nodes (5): corrupted_inputs_do_not_panic(), exercise(), SEEDS, truncated_inputs_do_not_panic(), XorShift

### Community 86 - "Esr"
Cohesion: 0.36
Nodes (5): Esr, fatal(), kcore_exception_entry(), TrapFrame, sync_hook()

### Community 87 - "Architecture: Boot path entrys to kern"
Cohesion: 0.29
Nodes (8): Boot path (entry.s to kernel_main phases), BootInfo hand-off to kernel_main, EL2 to EL1 drop, Linux arm64 Image header, T0 CNTVCT_EL0 capture, TrapFrame (288-byte) and exception vectors, Boot-time measurement on device (Track 2 §9), Track 2 report: boot chain, hardware inventory, driver plan

### Community 88 - "Rust Ос Для Pixel 6 Pro: Bootloader antirollback"
Cohesion: 0.29
Nodes (7): Bootloader anti-rollback (May 2025), Android Verified Boot 2.0, avb_custom_key, Boot image header v4, iOS vs Android security and power management, LK-based Pixel bootloader (ABL, slider-*), vendor_boot partition (DTB)

### Community 90 - "Architecture Platforms Ui: GNOME Calls"
Cohesion: 0.33
Nodes (7): GNOME Calls, GTK3, phoc compositor, Phosh, Squeekboard (Rust OSK, unmaintained), Stevia OSK (phosh-osk-stevia), wlroots

### Community 91 - "History Timelines: Asahi Linux alpha releas"
Cohesion: 0.29
Nodes (7): Asahi Linux alpha release (2022-03-18), Asahi Apple GPU driver (OpenGL/ES, Vulkan 1.3 Honeykrisp), Asahi leadership change: marcan resigns, 7-person group (2025-02), Asahi Linux, Asahi M3 support merged into installer (2026-09-06), Fedora Asahi Remix, m1n1 bootloader

### Community 92 - "Ubuntu Touch"
Cohesion: 0.22
Nodes (8): Canonical, Joe Belfiore tweets: new features/hw 'aren't the focus' (2017-10-08), Microsoft FY2015 $7.5B Phone Hardware impairment (Form 10-K), Nokia Devices & Services acquisition (2014-04-25), UBports Foundation, Ubuntu Touch, Unity8 / phone convergence vision, Windows Phone / Windows 10 Mobile

### Community 93 - "Build and flash Pixel kernels (Kleaf, raviole branches, fastboot)"
Cohesion: 0.25
Nodes (8): Android bootloader (boot/vendor_boot/init_boot, A/B slots, AVB), android-mainline downstream branch, arm64 Linux boot protocol (MMU off, DTB in x0, EL2/EL1, GICv3 SRE), Android boot image header v3/v4, Arm GICv3 interrupt controller, LPC 2023 'Pixel 6 support on android-mainline' (McVicker & Griffin), Build and flash Pixel kernels (Kleaf, raviole branches, fastboot), UEFI Specification 2.11

### Community 94 - "Pixel 6 Pro (raven)"
Cohesion: 0.33
Nodes (7): Bootloader disables DECON hardware trigger, gs101-pixel-common.dtsi, gs101-raven.dts, MAX77759 TCPCI (USB-PD disabled), Pixel 6 Pro (raven), simple-framebuffer (simplefb), USB DWC3 + USB31DRD PHY

### Community 96 - "15-milestone single-developer porting roadmap for GS101"
Cohesion: 0.38
Nodes (5): Asahi Linux M1 bring-up order (m1n1, USB-PD serial, AIC, FB console), Linux and the Device Tree usage model (/chosen bootargs, initrd), earlycon serial early console (exynos4210), Physical UART access on Pixel 6/6 Pro (not found), Pixel 6/6 Pro simple-framebuffer series (applied 2025-01-24)

### Community 97 - "Architecture Platforms Ui: KWin"
Cohesion: 0.33
Nodes (6): KWin, Maliit keyboard, ModemManager, plasma-dialer, Plasma Mobile, Spacebar (SMS)

### Community 98 - "Architecture: GICv3 interrupts affinit"
Cohesion: 0.50
Nodes (5): GICv3 interrupts (affinity routing, Group 1), IrqCell, K1: Exceptions, interrupt controller, timer, SELFTEST suite (boot self-tests), scripts/test-qemu.sh (acceptance suite)

### Community 99 - "Rust Ос Для Pixel 6 Pro: Apache20 AOSP userspace"
Cohesion: 0.40
Nodes (5): Apache-2.0 (AOSP userspace), Google v. Oracle (API fair use), iOS-style GUI legal risk, Samsung v. Apple (design patent D604,305), SF Pro font license

### Community 100 - "Rust Ос Для Pixel 6 Pro: Asahi Linux"
Cohesion: 0.40
Nodes (5): Asahi Linux, Atmosphere: Practical Verified Kernels with Rust and Verus (SOSP 2025), Nura (formerly postmarketOS), Phosh / phoc, Squeekboard (Rust, unmaintained)

### Community 101 - "History Timelines: Jolla"
Cohesion: 0.40
Nodes (5): Jolla, Jolla Phone 2025 (Sailfish OS 5), Jolla court-ordered restructuring (2023), MeeGo, Sailfish OS

### Community 103 - "Test Qemu: testqemush"
Cohesion: 0.70
Nodes (4): check(), layout(), median(), test-qemu.sh script

### Community 105 - "Rust Os Projects: AginxOS Linux  Rust user"
Cohesion: 0.50
Nodes (3): AginxOS (Linux + Rust userspace, Pixel 5), GitHub linguist language shares, Rust Binder (adjacent, Rust in Linux)

### Community 107 - "Architecture Platforms Ui: Lomiri Ubuntu Touch shel"
Cohesion: 0.50
Nodes (4): Lomiri (Ubuntu Touch shell), lomiri-ui-toolkit, Mir display server (Rust crates evdev-rs, wayland_rs), qtmir

### Community 108 - "History Timelines: Boot to Gecko B2G"
Cohesion: 0.50
Nodes (4): Boot to Gecko (B2G), Firefox OS (Mozilla), Firefox OS pivot to Connected Devices (Ari Jaaksi, 2015-12-09), Mozilla

### Community 110 - "Build Raven Dtb: buildravendtbsh"
Cohesion: 1.00
Nodes (3): fetch(), build-raven-dtb.sh script, try_fetch()

### Community 111 - "Oriole/Pixel 6 initial board DT patch v2 (boots busybox to shell, 2023-10-10)"
Cohesion: 0.67
Nodes (4): GS101 / Pixel 6 device tree in mainline Linux v6.8, Linaro GS101/Oriole minimal support patch series (Peter Griffin, 2023-10-05), Linux 6.8 (GS101 + Oriole DT, 2024-03-10), Oriole/Pixel 6 initial board DT patch v2 (boots busybox to shell, 2023-10-10)

### Community 113 - "Rust Ос Для Pixel 6 Pro: ACPM firmware interface"
Cohesion: 0.67
Nodes (3): ACPM firmware interface, ACPM-TMU thermal driver, S2MPG10/S2MPG11 PMIC

### Community 114 - "Papers Rfl Memsafety: Rust ashmem module Andro"
Cohesion: 0.67
Nodes (3): Rust ashmem module (Android Common Kernel), 2025 Maintainers Summit (LWN), Minimum Rust toolchain (rustc 1.85.0, bindgen 0.71.1)

## Ambiguous Edges - Review These
- `Apple v. Microsoft, 35 F.3d 1435 (9th Cir. 1994) - not opened` → `Google v. Oracle, No. 18-956 (SCOTUS, 2021-04-05)`  [AMBIGUOUS]
  docs/research_notes/Rust ОС для Pixel 6 Pro/q17-18_legal_licensing.md · relation: semantically_similar_to
- `Rust Android Binder` → `Pixel 6 Pro (raven)`  [AMBIGUOUS]
  docs/reports/Rust ОС для Pixel 6 Pro.md · relation: references
- `Maliit keyboard` → `Plasma Mobile`  [AMBIGUOUS]
  docs/research_notes/Rust ОС для Pixel 6 Pro/q12-14_architecture_platforms_ui.md · relation: conceptually_related_to

## Knowledge Gaps
- **242 isolated node(s):** `Runnable`, `Running`, `Blocked`, `Sleeping`, `Exited` (+237 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 625 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **32 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `IrqCell` connect `IrqCell` to `Kernel MMU And Frame Glue`, `Per-CPU Timer Tick`, `Kernel Interrupt Routing`, `Kernel SMP Calls And IPIs`, `Sync: atomics_enabled`, `Timeline: timeliners`, `T`, `MMIO Claim Registry`, `sched/src/lib.rs`, `rtc.rs`, `thread.rs`?**
  _High betweenness centrality (0.064) - this node is a cross-community bridge._
- **What connects `Runnable`, `Running`, `Blocked` to the rest of the system?**
  _242 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `GS101 Mainline Linux Support` be split into smaller, more focused modules?**
  _Cohesion score 0.05058717253839205 - nodes in this community are weakly interconnected._
- **Why does `Fdt` connect `Fdt` to `fixtures.rs`, `plan.rs`, `selftest.rs`, `Kernel SMP Calls And IPIs`, `BootInfo`, `rtc.rs`, `run`, `MMIO Claim Registry`, `DT Structure Parsing`, `DT Graph Builder`, `DT Header And Tokens`, `Devices: claim_mmio`, `kcore/src/smp.rs`?**
  _High betweenness centrality (0.052) - this node is a cross-community bridge._
- **Should `Page Table Builder` be split into smaller, more focused modules?**
  _Cohesion score 0.05325140809011777 - nodes in this community are weakly interconnected._

### Low-confidence Hints
_AMBIGUOUS edges — the extractor was unsure. Verify before acting on these._

- **What is the exact relationship between `Apple v. Microsoft, 35 F.3d 1435 (9th Cir. 1994) - not opened` and `Google v. Oracle, No. 18-956 (SCOTUS, 2021-04-05)`?**
  _Edge tagged AMBIGUOUS (relation: semantically_similar_to) - confidence is low._
- **What is the exact relationship between `Rust Android Binder` and `Pixel 6 Pro (raven)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._