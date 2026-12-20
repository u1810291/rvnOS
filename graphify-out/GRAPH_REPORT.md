# Graph Report - OperatingSystems  (2026-12-20)

## Corpus Check
- 110 files · ~149,166 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 10 file(s) not represented in the graph (top: .s 4, (none) 3, .toml 2)

## Summary
- 2151 nodes · 3927 edges · 139 communities (108 shown, 31 thin omitted)
- Extraction: 96% EXTRACTED · 4% INFERRED · 0% AMBIGUOUS · INFERRED: 170 edges (avg confidence: 0.83)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `871c3c5d`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- GS101 Mainline Linux Support
- paging.rs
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
- dt_fixtures.rs
- Rust OS Projects Survey
- Roadmap And Learning Resources
- GS101 UART Driver
- PL011 UART Driver
- MMIO Claim Registry
- PL031 RTC Driver
- DT Structure Parsing
- Graph<T>
- mock.rs
- DT Header And Tokens
- MockIo Register Model
- sched.rs
- ProbeError
- DT Top-Level Queries
- kcore/src/smp.rs
- Fdt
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
- process.rs
- ulib/src/lib.rs
- Architecture: mmbitmap allocator no in
- Proposed 15-milestone roadmap
- Track 2 report: boot path and drivers for Pixel 6 Pro (RU)
- Rust Os Projects: Jeremy Soller
- Cargo: amba
- Lib: ambasrclibrs
- console.rs
- Readme: Device tree fixtures fdt
- elf/src/lib.rs
- Linux kernel licence: GPL-2.0-only WITH Linux-syscall-note
- Devices: claim_mmio
- thread.rs
- AddressSpace
- Architecture: kcoreresourcesclaim_mmio
- Rust Ос Для Pixel 6 Pro: Broadcom BCM4389 WiFiBlu
- init/src/main.rs
- Lib: be32
- Roadmap: Device graph binding dev
- Misc: PIE selfrelocation R_AAR
- Rust Ос Для Pixel 6 Pro: Google Android memorysaf
- Pl061<I>
- Papers Rfl Memsafety: Android memorysafety vul
- Architecture Platforms Ui: Chromium 70 memoryunsafe
- Rust OS for Pixel 6 Pro research report
- Lib: FakeCpu
- OwnedFrames
- StartError
- Attributes
- Roadmap: BootCell
- Rust Ос Для Pixel 6 Pro: Atmosphere Practical Ver
- map_one
- KernelAllocator
- Timeline: timeliners
- T
- Robustness: robustnessrs
- tests/engine.rs
- Architecture: Boot path entrys to kern
- Rust Ос Для Pixel 6 Pro: Bootloader antirollback
- BootCell
- Architecture Platforms Ui: GNOME Calls
- History Timelines: Asahi Linux alpha releas
- parse.rs
- TableMemory
- CLAUDE.md
- Lib: Io
- new_root
- Architecture Platforms Ui: KWin
- Architecture: GICv3 interrupts affinit
- Rust Ос Для Pixel 6 Pro: Apache20 AOSP userspace
- Rust Ос Для Pixel 6 Pro: Asahi Linux
- History Timelines: Jolla
- Cmdline: Cmdlinea
- Test Qemu: testqemush
- Access
- Rust Os Projects: AginxOS Linux  Rust user
- Architecture Platforms Ui: App Standby Buckets
- Architecture Platforms Ui: Lomiri Ubuntu Touch shel
- History Timelines: Boot to Gecko B2G
- MapError
- Build Raven Dtb: buildravendtbsh
- BootCell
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
- Pixel 6 Pro (raven)
- Trigger
- pl031/src/lib.rs
- .write_bytes
- SwitchError
- init

## God Nodes (most connected - your core abstractions)
1. `Q19–Q20 notes: Single-developer porting roadmap (Pixel 6 Pro/GS101) and learning resources` - 39 edges
2. `IrqCell` - 38 edges
3. `PhysRange` - 35 edges
4. `t2-2 Hardware inventory and camera notes` - 32 edges
5. `Fdt` - 31 edges
6. `BootCell` - 31 edges
7. `Track 2 report: boot path and drivers for Pixel 6 Pro (RU)` - 31 edges
8. `Node` - 30 edges
9. `MockIo` - 30 edges
10. `Node<'a>` - 29 edges

## Surprising Connections (you probably didn't know these)
- `probe()` --references--> `ProbeError`  [EXTRACTED]
  kernel/src/rtc.rs → crates/devgraph/src/engine.rs
- `init()` --references--> `Fdt`  [EXTRACTED]
  kernel/src/power.rs → crates/fdt/src/lib.rs
- `mmu_tests()` --references--> `Esr`  [INFERRED]
  kernel/src/selftest.rs → crates/kcore/src/exception.rs
- `conduit()` --references--> `Conduit`  [EXTRACTED]
  kernel/src/power.rs → crates/kcore/src/psci.rs
- `run()` --calls--> `claim_mmio()`  [INFERRED]
  kernel/src/selftest.rs → crates/kcore/src/resources.rs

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

## Communities (139 total, 31 thin omitted)

### Community 0 - "GS101 Mainline Linux Support"
Cohesion: 0.05
Nodes (75): Q1 — Mainline Linux support for GS101 (Pixel 6/6 Pro) per subsystem, ACPM firmware IPC (exynos-acpm), ACPM-TMU thermal driver (v7.4-rc1, no DT node), André Draszik (Linaro), clk-gs101 CMU clock driver, CPU DVFS via ACPM clocks + cpufreq-dt OPP tables, Google downstream kernel/gs + kernel/google-modules, Exynos mailbox (google,gs101-mbox) (+67 more)

### Community 1 - "paging.rs"
Cohesion: 0.10
Nodes (18): ADDR_MASK, AF, AP_EL0, AP_READ_ONLY, ATTR_INDEX_DEVICE, ATTR_INDEX_MASK, ATTR_INDEX_NORMAL, ENTRIES (+10 more)

### Community 2 - "Kernel MMU And Frame Glue"
Cohesion: 0.07
Nodes (33): clean_dcache(), __data_start, dcache_line(), EARLY_POOL_PAGES, enable(), enable_mmu(), frame_stats(), FRAMES (+25 more)

### Community 3 - "Legal And Licensing Risks"
Cohesion: 0.09
Nodes (30): Q17–Q18 notes: Legal risks of iOS-like UI; licensing of Linux, AOSP, vendor code, firmware, Android brand guidelines (Android/Google Play trademarks), AOSP licensing policy (Apache-2.0 preferred, avoids LGPL), Apache License 2.0, Apple Guidelines for Using Apple Trademarks and Copyrights, Apple patents '647 quick links / '721 slide-to-unlock / '172 autocorrect, Apple UI utility patents '381 / '915 / '163, Apple v. Microsoft, 35 F.3d 1435 (9th Cir. 1994) - not opened (+22 more)

### Community 4 - "GICv3 Driver Registers"
Cohesion: 0.05
Nodes (32): CTLR, CTLR_ARE_NS, CTLR_ENABLE_G1, CTLR_ENABLE_G1A, CTLR_RWP, DEFAULT_POLL_LIMIT, DEFAULT_PRIORITY, finds_redistributor_by_affinity() (+24 more)

### Community 5 - "Bitmap And Heap Allocators"
Cohesion: 0.11
Nodes (17): alignment_and_contiguity(), alloc_free_round_trip(), allocator(), BitmapAllocator, BitmapAllocator<'a>, double_free_and_bad_reserve_are_rejected(), Error, NotAllocated (+9 more)

### Community 6 - "CPU And GIC Sysregs"
Cohesion: 0.07
Nodes (13): affinity(), mpidr(), SELFTEST_BRK_IMM, enable_group1(), enable_system_registers(), end_of_interrupt(), isb(), send_sgi1() (+5 more)

### Community 7 - "Physical Range Sets"
Cohesion: 0.06
Nodes (31): PAGE_SHIFT, PAGE_SIZE, compute(), MAX_RANGES, Plan, Ranges, Reservation, add_merges_overlapping_and_adjacent() (+23 more)

### Community 8 - "Pixel Hardware And Camera Inventory"
Cohesion: 0.13
Nodes (31): Initialization dependency graph (PSCI, CMU, ACPM, SysMMU, UFS, USB, simplefb, touch) (§4.2), deferred_probe_timeout=60 probe-order constraint (T2-B08), t2-2 Hardware inventory and camera notes, ACPM firmware (DVFS, regulators, thermal), AoC (Always-on Compute) DSP + aoc.bin, Wi-Fi/BT Broadcom BCM4389, Pixel 6 Pro camera architecture: I²C control + MIPI CSI-2 data (not PCIe), Camera sensors GN1, IMX663, IMX386, IMX586 (+23 more)

### Community 9 - "MMIO Region Access"
Cohesion: 0.12
Nodes (8): check_access(), MmioRegion, MmioView, read32(), read64(), &T, write32(), write64()

### Community 10 - "PL061 GPIO Driver"
Cohesion: 0.16
Nodes (13): DIR, gpio(), IBE, IC, IE, IEV, IS, masked_data_read() (+5 more)

### Community 11 - "DT Node Navigation"
Cohesion: 0.18
Nodes (3): Interrupts, Node<'a>, Strings

### Community 12 - "selftest.rs"
Cohesion: 0.05
Nodes (54): BOOT_INFO, BootInfo, dtb_slice(), __image_end, kcore_boot_main(), kernel_main(), MAX_DTB_SIZE, banner() (+46 more)

### Community 13 - "Rust Driver Architecture And REA"
Cohesion: 0.20
Nodes (18): Open drivers: licenses and maturity (§5.2), Rust driver architecture recommendation: framekernel (§7.2), t2-3 Rust driver architecture and REA notes, Asterinas framekernel, Kestrel (framekernel, OnePlus 6), Microkernel (drivers as processes) option, MINIX 3 Failure Resilience for Device Drivers (DSN 2007), Monolithic Rust kernel option (+10 more)

### Community 14 - "Kernel Interrupt Routing"
Cohesion: 0.15
Nodes (14): Distributor, FRAMES, Gic, GIC, HANDLERS, HandlerTable, init_secondary(), init_this_cpu() (+6 more)

### Community 15 - "Kernel SMP Calls And IPIs"
Cohesion: 0.13
Nodes (21): Call, call_async(), call(), CpuDesc, cpus(), CPUS, IPI_CALL, IPI_PING (+13 more)

### Community 16 - "dt_fixtures.rs"
Cohesion: 0.17
Nodes (18): Binding, build(), device_of(), DriverMatch, DtGraph, is_within(), Unmanaged, CMUS (+10 more)

### Community 17 - "Rust OS Projects Survey"
Cohesion: 0.11
Nodes (22): Aero, ArceOS, aster-device (safe-Rust device model), Asterinas, Q7-Q8: Rust OS projects and Rust OS on real smartphones, Hermit unikernel, Hubris (Oxide), Kerla (+14 more)

### Community 18 - "Roadmap And Learning Resources"
Cohesion: 0.11
Nodes (31): Q19–Q20 notes: Single-developer porting roadmap (Pixel 6 Pro/GS101) and learning resources, Android bootloader (boot/vendor_boot/init_boot, A/B slots, AVB), android-mainline downstream branch, arm64 Linux boot protocol (MMU off, DTB in x0, EL2/EL1, GICv3 SRE), Arm Architecture Reference Manual A-profile (DDI 0487, Issue L.b), Arm 'Learn the architecture' AArch64 guides (exception model, MMU, GIC, timer), ARM System Developer's Guide (Sloss, Symes, Wright, 2004), The Asterinas Book (Rust framekernel, Linux ABI) (+23 more)

### Community 19 - "GS101 UART Driver"
Cohesion: 0.09
Nodes (20): DEFAULT_SPIN_LIMIT, fifo_mode_waits_for_tx_full_to_clear(), fifo_receive_uses_count_and_full_flag(), fifo_uart(), never_reconfigures_the_port(), non_fifo_mode_waits_for_tx_buffer_empty(), only_32_bit_accesses(), SamsungUart<I> (+12 more)

### Community 20 - "PL011 UART Driver"
Cohesion: 0.07
Nodes (25): CR, CR_RXE, CR_TXE, CR_UARTEN, DEFAULT_SPIN_LIMIT, DR, enable_preserves_other_control_bits(), FR (+17 more)

### Community 21 - "MMIO Claim Registry"
Cohesion: 0.13
Nodes (18): add_ram(), claim_mmio(), ClaimError, AddressOverflow, AlreadyClaimed, Empty, MapFailed, OverlapsRam (+10 more)

### Community 22 - "PL031 RTC Driver"
Cohesion: 0.13
Nodes (7): Pl031, Pl031<I>, rtc(), starts_a_stopped_counter_and_arms_alarm(), ALARMS, probe(), RTC

### Community 23 - "DT Structure Parsing"
Cohesion: 0.18
Nodes (8): align4(), Children<'a>, cstr(), Node, NodeIter<'a>, NodePath, Property, PropIter<'a>

### Community 24 - "Graph<T>"
Cohesion: 0.11
Nodes (14): Entry, Graph, Graph<T>, NodeId, Outcome, Absent, Bound, Cycle (+6 more)

### Community 25 - "mock.rs"
Cohesion: 0.17
Nodes (7): misaligned_access_panics(), out_of_bounds_access_panics(), Registers, scripted_reads_then_stored_value(), State, write_hook_models_side_effects(), WriteHook

### Community 26 - "DT Header And Tokens"
Cohesion: 0.10
Nodes (18): be64(), CELL_LISTS, Children, Cpu, FDT_BEGIN_NODE, FDT_END_NODE, FDT_MAGIC, FDT_NOP (+10 more)

### Community 28 - "sched.rs"
Cohesion: 0.05
Nodes (60): Cpu, Error, BadCpu, BadPriority, BadTid, NotCurrent, exit_and_reap(), fairness_simulation() (+52 more)

### Community 29 - "ProbeError"
Cohesion: 0.17
Nodes (12): ProbeError, Absent, Failed, TimedOut, Controller, CONTROLLER, KEY_POWER, KEYS (+4 more)

### Community 31 - "kcore/src/smp.rs"
Cohesion: 0.26
Nodes (13): call(), call3(), Conduit, Hvc, Smc, cpu_on(), CPU_ON, PSCI_VERSION (+5 more)

### Community 32 - "Fdt"
Cohesion: 0.09
Nodes (16): Fdt, NodeIter, PropIter, Region, gic_regions(), QEMU, QEMU_EL2, RAVEN (+8 more)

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
Cohesion: 0.20
Nodes (14): arm_first_tick(), frequency(), FREQUENCY, HZ, on_tick(), PERIOD, period(), probe() (+6 more)

### Community 40 - "kcore/src/smp.rs"
Cohesion: 0.23
Nodes (7): kcore_secondary_main(), kernel_secondary_main(), MAX_CPUS, ONLINE, SECONDARIES_STARTED, SecondaryBoot, STACK_PAGES

### Community 41 - "Mobile OS History"
Cohesion: 0.10
Nodes (25): Q15–Q16 notes: Historical mobile OS outcomes and hardware-enablement timelines, Canonical, GS101 / Pixel 6 device tree in mainline Linux v6.8, Joe Belfiore tweets: new features/hw 'aren't the focus' (2017-10-08), Librem 5 (Purism), Linaro GS101/Oriole minimal support patch series (Peter Griffin, 2023-10-05), Microsoft FY2015 $7.5B Phone Hardware impairment (Form 10-K), Nokia Devices & Services acquisition (2014-04-25) (+17 more)

### Community 42 - "GIC CPU Interface Trait"
Cohesion: 0.14
Nodes (3): CpuInterface, dispatch(), SysregCpuInterface

### Community 43 - "GIC Driver Tests"
Cohesion: 0.16
Nodes (11): distributor_init_sequence(), distributor_reports_rwp_timeout(), enable_sgi(), enable_spi_configures_route_trigger_priority(), enable_virtual_timer_ppi(), find_redistributor(), irouter_value(), Redistributor (+3 more)

### Community 44 - "exception.rs"
Cohesion: 0.10
Nodes (26): EC_BRK64, EC_DABT_LOWER, EC_IABT_CURRENT, EC_IABT_LOWER, EC_PC_ALIGN, EC_SERROR, EC_SP_ALIGN, EC_SVC64 (+18 more)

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

### Community 49 - "process.rs"
Cohesion: 0.06
Nodes (52): before_user_return(), EC_DABT_CURRENT, Esr, fatal(), kcore_exception_entry(), TrapFrame, USER_BASE, USER_TOP (+44 more)

### Community 50 - "ulib/src/lib.rs"
Cohesion: 0.12
Nodes (19): Console, EFAULT, EINVAL, ENOSYS, EXIT, exit(), GETPID, getpid() (+11 more)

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
Cohesion: 0.23
Nodes (16): amba, devgraph, elf, fdt, gic-v3, hal, kcore, kernel (+8 more)

### Community 56 - "Lib: ambasrclibrs"
Cohesion: 0.27
Nodes (10): CELL_ID0, decodes_ids(), DESIGNER_ARM, expect(), fake_id(), id_word(), identify(), PERIPH_ID0 (+2 more)

### Community 57 - "console.rs"
Cohesion: 0.13
Nodes (12): Pl011, SamsungUart, Console, Writer, CONSOLE, EarlyConsole, Pl011, Samsung (+4 more)

### Community 58 - "Readme: Device tree fixtures fdt"
Cohesion: 0.18
Nodes (12): Device tree fixtures (fdt tests), gs101-raven-mainline.dtb (Pixel 6 Pro mainline DT), qemu-virt-gicv3.dtb, qemu-virt-gicv3-el2.dtb (virtualization=on, PSCI over SMC), qemu-virt-gicv3-smp4.dtb, What runs where (QEMU vs Pixel matrix), crates/drivers (pl011, samsung-uart, gic-v3, amba, pl031, pl061, virtio-mmio), crates/fdt (device tree parser, forbid(unsafe_code)) (+4 more)

### Community 59 - "elf/src/lib.rs"
Cohesion: 0.06
Nodes (40): DT_JMPREL, DT_NULL, DT_REL, DT_RELA, DT_RELAENT, DT_RELASZ, DT_RELR, EM_AARCH64 (+32 more)

### Community 60 - "Linux kernel licence: GPL-2.0-only WITH Linux-syscall-note"
Cohesion: 0.17
Nodes (11): kernel/google-modules/raviole-device repository (gs101 branches), GNU GPL version 2, GTK (LGPL-2.1-or-later declared; COPYING inconsistency), Kernel Enforcement Statement (GPLv3-style 30/60-day cure), Linux kernel licence: GPL-2.0-only WITH Linux-syscall-note, Mali kbase GPU kernel driver (GPL-2.0, google-modules/gpu), Phosh (GPL-3.0-or-later), Qt 6 (commercial / LGPLv3 / GPL) (+3 more)

### Community 61 - "Devices: claim_mmio"
Cohesion: 0.20
Nodes (13): Cmdline, Devices, DEVICES, Driver, driver(), DRIVERS, no_psci(), print() (+5 more)

### Community 62 - "thread.rs"
Cohesion: 0.15
Nodes (18): ASIDS, HEAP, ROOT, IrqCell, adopt_current(), Context, create(), current() (+10 more)

### Community 63 - "AddressSpace"
Cohesion: 0.14
Nodes (6): AddressSpace, alloc_asid(), free_asid(), free_pages_raw(), UserFrames, zero_frame()

### Community 64 - "Architecture: kcoreresourcesclaim_mmio"
Cohesion: 0.23
Nodes (10): kcore::resources::claim_mmio (capability issuance), mmio::Io trait (bounds/alignment-checked access), Kernel Architecture, MmioRegion (single ldr/str), mmio::mock::MockIo, simplefb blocked by DECON trigger, EL1 virtual timer (100 Hz, absolute deadlines), GS101 'Non compliant PSCI firmware' risk (Q6-22) (+2 more)

### Community 65 - "Rust Ос Для Pixel 6 Pro: Broadcom BCM4389 WiFiBlu"
Cohesion: 0.20
Nodes (10): Broadcom BCM4389 Wi-Fi/Bluetooth, cpif vendor modem driver, Exynos 5123 modem, Google vendor kernel (google-modules, kernel/gs), Google Developer Software License Agreement (vendor binaries), GS101 PCIe controller (absent in mainline), Google Tensor GS101 SoC, linux-firmware repository (+2 more)

### Community 66 - "init/src/main.rs"
Cohesion: 0.17
Nodes (9): FAULT_KERNEL_WRITE, FAULT_UNMAPPED, HELLO, ISOLATION, MARK, PRIVILEGED_INSTRUCTION, SLEEP, SPIN (+1 more)

### Community 67 - "Lib: be32"
Cohesion: 0.21
Nodes (8): be32(), Error, BadLayout, BadMagic, Truncated, UnsupportedVersion, phandle_list(), Specifier

### Community 68 - "Roadmap: Device graph binding dev"
Cohesion: 0.24
Nodes (7): Device graph binding (devgraph::dt::build), Optional supplier edges, Finding: GS101 DT CMU-sysreg cycles, Candidate: enable MMU earlier from entry.s, devgraph.fail fault injection, K3: Device dependency graph, crates/devgraph (device dependency graph from the DT)

### Community 69 - "Misc: PIE selfrelocation R_AAR"
Cohesion: 0.22
Nodes (5): PIE self-relocation (R_AARCH64_RELATIVE only), K0: Boots in QEMU, reproducible baseline, kernel/ (boot orchestration + services, deny(unsafe_code)), link.ld (PIE link at 0, Image layout, NOLOAD BSS + boot stack), build.sh script

### Community 70 - "Rust Ос Для Pixel 6 Pro: Google Android memorysaf"
Cohesion: 0.22
Nodes (11): Google Android memory-safety vulnerability data, FerroLens preprint (arXiv 2612.15912), Mali-G78 GPU (Valhall JM), Mesa Panfrost (pan_model.c), Panfrost driver, Panthor driver, Rust for Linux: Understanding the Security Impact (ACSAC 2024), An Empirical Study of Rust-for-Linux (USENIX ATC 2024) (+3 more)

### Community 71 - "Pl061<I>"
Cohesion: 0.24
Nodes (6): Edge, Both, Falling, Rising, Pl061<I>, rising_edge_input_on_pin_3()

### Community 72 - "Papers Rfl Memsafety: Android memorysafety vul"
Cohesion: 0.22
Nodes (8): Android memory-safety vulnerability metrics (Google, 2022-2025), CVE-2025-48530 (CrabbyAVIF near-miss), Memory Safe Languages in Android 13 (Google, Dec 2022), Eliminating Memory Safety Vulnerabilities at the Source (Google, Sep 2024), Rust in Android: move fast and fix things (Google, Nov 2025), GS101 (Google Tensor) GPU question, panfrost driver (Mali-G68/G78), Tyr (Rust Arm Mali CSF GPU driver)

### Community 73 - "Architecture Platforms Ui: Chromium 70 memoryunsafe"
Cohesion: 0.22
Nodes (10): Chromium ~70% memory-unsafety bugs, MSRC ~70% of CVEs (unverified), Rust for Linux: Security Impact of Rust in the Linux Kernel (ACSAC 2024), The jury is in: Monolithic OS design is flawed (Biggs, Lee, Heiser 2018), Tensor GS101 (Pixel 6 Pro SoC), OKL4 on Motorola Evoke QA4, seL4 microkernel, seL4: Formal Verification of an OS Kernel (SOSP 2009) (+2 more)

### Community 74 - "Rust OS for Pixel 6 Pro research report"
Cohesion: 0.22
Nodes (7): Rust OS for Pixel 6 Pro research report, GPL-2.0 (Linux kernel license), Linux mainline v7.4-rc7, Linux-syscall-note boundary, GS101 power domains series v8, SFC v. Vizio, UFS storage (google,gs101-ufs)

### Community 77 - "StartError"
Cohesion: 0.29
Nodes (8): is_online(), start_cpu(), StartError, BadCpuId, MmuOff, NoMemory, Psci, Timeout

### Community 78 - "Attributes"
Cohesion: 0.17
Nodes (12): Attributes, .DEVICE, .KERNEL_DATA, .KERNEL_RODATA, .KERNEL_TEXT, .USER_DATA, .USER_RODATA, .USER_TEXT (+4 more)

### Community 79 - "Roadmap: BootCell"
Cohesion: 0.22
Nodes (6): BootCell, Probe waves, FIFO ticket spinlocks (IrqCell, SpinLock), Cross-CPU call mailbox and IPI ping, K4: SMP, Secondary CPU bring-up via PSCI CPU_ON

### Community 80 - "Rust Ос Для Pixel 6 Pro: Atmosphere Practical Ver"
Cohesion: 0.29
Nodes (7): The jury is in: Monolithic OS design is flawed (Biggs, Lee, Heiser 2018), The Performance of u-Kernel-Based Systems (L4Linux, SOSP 1997), OKL4 on Motorola Evoke, seL4 microkernel, seL4: Formal Verification of an OS Kernel (SOSP 2009), XNU hybrid kernel, Zircon (Fuchsia kernel)

### Community 81 - "map_one"
Cohesion: 0.28
Nodes (9): decode_leaf(), entry_size(), FakeMemory, index(), is_leaf(), map(), map_one(), shift() (+1 more)

### Community 82 - "KernelAllocator"
Cohesion: 0.20
Nodes (6): alloc_frames(), alloc_pages_raw(), ALLOCATOR, KernelAllocator, map_device(), map_identity()

### Community 83 - "Timeline: timeliners"
Cohesion: 0.33
Nodes (8): mark(), MAX, print(), record(), since_entry_us(), snapshot(), Timeline, TIMELINE

### Community 85 - "Robustness: robustnessrs"
Cohesion: 0.31
Nodes (5): corrupted_inputs_do_not_panic(), exercise(), SEEDS, truncated_inputs_do_not_panic(), XorShift

### Community 86 - "tests/engine.rs"
Cohesion: 0.27
Nodes (8): absent_devices_block_dependents_but_are_healthy(), clock(), cycles_are_reported_not_probed(), diamond_probes_in_dependency_order_with_waves(), early_nodes_satisfy_dependents_and_are_not_probed(), failure_skips_only_dependents(), optional_edge_on_a_cycle_is_relaxed(), optional_edges_order_but_never_block()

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
Cohesion: 0.20
Nodes (10): Asahi Linux alpha release (2022-03-18), Asahi Apple GPU driver (OpenGL/ES, Vulkan 1.3 Honeykrisp), Asahi leadership change: marcan resigns, 7-person group (2025-02), Asahi Linux, Asahi M3 support merged into installer (2026-09-06), Fedora Asahi Remix, m1n1 bootloader, Asahi Linux M1 bring-up order (m1n1, USB-PD serial, AIC, FB console) (+2 more)

### Community 92 - "parse.rs"
Cohesion: 0.26
Nodes (11): Builder, dynamic(), parses_pie_with_relative_relocations(), program(), R, rejects_unsafe_layouts(), rejects_unsupported_files_and_relocations(), rela() (+3 more)

### Community 94 - "CLAUDE.md"
Cohesion: 0.40
Nodes (3): First time on a new machine, graphify, Project rules

### Community 96 - "new_root"
Cohesion: 0.43
Nodes (7): identity_map_uses_blocks_and_pages(), new_root(), one_gib_block_when_aligned(), remapping_identically_is_allowed_differently_is_a_conflict(), reports_table_exhaustion(), user_descriptor_encoding(), w_xor_x_and_device_rules()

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

### Community 104 - "Access"
Cohesion: 0.29
Nodes (5): Access, Read32, Read64, Write32, Write64

### Community 105 - "Rust Os Projects: AginxOS Linux  Rust user"
Cohesion: 0.50
Nodes (3): AginxOS (Linux + Rust userspace, Pixel 5), GitHub linguist language shares, Rust Binder (adjacent, Rust in Linux)

### Community 107 - "Architecture Platforms Ui: Lomiri Ubuntu Touch shel"
Cohesion: 0.50
Nodes (4): Lomiri (Ubuntu Touch shell), lomiri-ui-toolkit, Mir display server (Rust crates evdev-rs, wayland_rs), qtmir

### Community 108 - "History Timelines: Boot to Gecko B2G"
Cohesion: 0.50
Nodes (4): Boot to Gecko (B2G), Firefox OS (Mozilla), Firefox OS pivot to Connected Devices (Ari Jaaksi, 2015-12-09), Mozilla

### Community 109 - "MapError"
Cohesion: 0.25
Nodes (8): MapError, Conflict, ExecutableDevice, OutOfRange, OutOfTables, Unaligned, UserDevice, WritableAndExecutable

### Community 110 - "Build Raven Dtb: buildravendtbsh"
Cohesion: 1.00
Nodes (3): fetch(), build-raven-dtb.sh script, try_fetch()

### Community 111 - "BootCell"
Cohesion: 0.25
Nodes (6): conduit(), CONDUIT, init(), off(), OFF_ON_PANIC, panic_action()

### Community 113 - "Rust Ос Для Pixel 6 Pro: ACPM firmware interface"
Cohesion: 0.67
Nodes (3): ACPM firmware interface, ACPM-TMU thermal driver, S2MPG10/S2MPG11 PMIC

### Community 114 - "Papers Rfl Memsafety: Rust ashmem module Andro"
Cohesion: 0.67
Nodes (3): Rust ashmem module (Android Common Kernel), 2025 Maintainers Summit (LWN), Minimum Rust toolchain (rustc 1.85.0, bindgen 0.71.1)

### Community 133 - "Pixel 6 Pro (raven)"
Cohesion: 0.33
Nodes (7): Bootloader disables DECON hardware trigger, gs101-pixel-common.dtsi, gs101-raven.dts, MAX77759 TCPCI (USB-PD disabled), Pixel 6 Pro (raven), simple-framebuffer (simplefb), USB DWC3 + USB31DRD PHY

### Community 134 - "Trigger"
Cohesion: 0.40
Nodes (5): decode_specifier(), Trigger, Edge, Level, LOCAL

### Community 135 - "pl031/src/lib.rs"
Cohesion: 0.14
Nodes (8): CR, DateTime, DR, ICR, IMSC, MR, PART_NUMBER, RIS

### Community 137 - "SwitchError"
Cohesion: 0.50
Nodes (4): SwitchError, AlreadyRunning, InterruptsEnabled, NoCurrentThread

## Ambiguous Edges - Review These
- `Apple v. Microsoft, 35 F.3d 1435 (9th Cir. 1994) - not opened` → `Google v. Oracle, No. 18-956 (SCOTUS, 2021-04-05)`  [AMBIGUOUS]
  docs/research_notes/Rust ОС для Pixel 6 Pro/q17-18_legal_licensing.md · relation: semantically_similar_to
- `Pixel 6 Pro (raven)` → `Rust Android Binder`  [AMBIGUOUS]
  docs/reports/Rust ОС для Pixel 6 Pro.md · relation: references
- `Maliit keyboard` → `Plasma Mobile`  [AMBIGUOUS]
  docs/research_notes/Rust ОС для Pixel 6 Pro/q12-14_architecture_platforms_ui.md · relation: conceptually_related_to

## Knowledge Gaps
- **260 isolated node(s):** `Absent`, `Failed`, `TimedOut`, `Pending`, `Early` (+255 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 716 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **31 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `IrqCell` connect `thread.rs` to `Kernel MMU And Frame Glue`, `Trigger`, `Per-CPU Timer Tick`, `Kernel Interrupt Routing`, `Kernel SMP Calls And IPIs`, `Sync: atomics_enabled`, `process.rs`, `Timeline: timeliners`, `T`, `MMIO Claim Registry`, `PL031 RTC Driver`, `BootCell`, `sched.rs`, `ProbeError`, `AddressSpace`?**
  _High betweenness centrality (0.077) - this node is a cross-community bridge._
- **What connects `Absent`, `Failed`, `TimedOut` to the rest of the system?**
  _260 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `GS101 Mainline Linux Support` be split into smaller, more focused modules?**
  _Cohesion score 0.05058717253839205 - nodes in this community are weakly interconnected._
- **Why does `Node` connect `DT Structure Parsing` to `Fdt`, `Lib: be32`, `DT Node Navigation`, `Kernel Interrupt Routing`, `dt_fixtures.rs`, `DT Header And Tokens`, `Devices: claim_mmio`, `DT Top-Level Queries`?**
  _High betweenness centrality (0.055) - this node is a cross-community bridge._
- **Should `paging.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.09523809523809523 - nodes in this community are weakly interconnected._

### Low-confidence Hints
_AMBIGUOUS edges — the extractor was unsure. Verify before acting on these._

- **What is the exact relationship between `Apple v. Microsoft, 35 F.3d 1435 (9th Cir. 1994) - not opened` and `Google v. Oracle, No. 18-956 (SCOTUS, 2021-04-05)`?**
  _Edge tagged AMBIGUOUS (relation: semantically_similar_to) - confidence is low._
- **What is the exact relationship between `Pixel 6 Pro (raven)` and `Rust Android Binder`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._