# Graph Report - OperatingSystems  (2026-12-25)

## Corpus Check
- 139 files · ~187,217 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 10 file(s) not represented in the graph (top: .s 4, (none) 3, .toml 2)

## Summary
- 3338 nodes · 6141 edges · 217 communities (150 shown, 67 thin omitted)
- Extraction: 97% EXTRACTED · 3% INFERRED · 0% AMBIGUOUS · INFERRED: 208 edges (avg confidence: 0.83)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `7dfcb049`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- GS101 Mainline Linux Support
- PhysRange
- process.rs
- super
- GICv3 Driver Registers
- selftest.rs
- CPU And GIC Sysregs
- ulib/src/lib.rs
- Pixel Hardware And Camera Inventory
- interrupts.rs
- PL061 GPIO Driver
- DT Node Navigation
- Fdt
- check_access
- Kernel Interrupt Routing
- Kernel SMP Calls And IPIs
- sched.rs
- Rust OS Projects Survey
- Roadmap And Learning Resources
- smmu-v3/src/lib.rs
- PL011 UART Driver
- pagetable.rs
- psci.rs
- DT Structure Parsing
- Q15–Q16 notes: Historical mobile OS outcomes and hardware-enablement timelines
- init/src/main.rs
- DT Header And Tokens
- Fdt<'a>
- mmio/src/mock.rs
- pl031/src/lib.rs
- MockRam
- fdt/src/lib.rs
- thread.rs
- Research Method And Evidence Rules
- GIC Errors And Polling
- virtio-input/src/lib.rs
- iommu.rs
- Fdt<'a>
- Rust For Linux Drivers
- Per-CPU Timer Tick
- paging.rs
- Mobile OS History
- GIC CPU Interface Trait
- K7: QEMU virtio devices (blk, gpu, input)
- Graph<T>
- Fdt
- Research Track 2 Boot Drivers: Rust OS for Pixel 6 Pro
- rtc.rs
- Sync: atomics_enabled
- display.rs
- kcore/src/smp.rs
- Architecture: mmbitmap allocator no in
- t2-1 Boot chain timing notes
- t2-3 Rust driver architecture and REA notes
- VirtioBlk<T, M>
- Cargo: amba
- pl011/src/lib.rs
- virtio/src/pci.rs
- AddressSpace
- wait.rs
- MASTER_RESEARCH_PROMPT
- Track 2 report: boot path and drivers for Pixel 6 Pro (RU)
- input.rs
- Pl031
- Results
- Rust Ос Для Pixel 6 Pro: Broadcom BCM4389 WiFiBlu
- Rust-for-Linux (mainline, v7.4-rc7)
- queue.rs
- .new
- SamsungUart<I>
- Rust Ос Для Pixel 6 Pro: Google Android memorysaf
- DmaBuffer
- Papers Rfl Memsafety: Android memorysafety vul
- Architecture Platforms Ui: Chromium 70 memoryunsafe
- K1: Exceptions, interrupt controller, timer
- gpio.rs
- user.rs
- zones.rs
- RESEARCH_TRACK_2_BOOT_DRIVERS brief
- Roadmap: BootCell
- Rust Ос Для Pixel 6 Pro: Atmosphere Practical Ver
- K0: Boots in QEMU, reproducible baseline
- Error
- Timeline: timeliners
- IoPageTable<M>
- MockRam
- mmio/src/mock.rs
- Architecture: Boot path entrys to kern
- Proposed 15-milestone roadmap
- Primarily-written-in-Rust OS definition
- Node<'a>
- model.rs
- cpu.rs
- Transport
- DmaMemory
- &T
- Architecture Platforms Ui: KWin
- OwnedFrames
- Rust Ос Для Pixel 6 Pro: Apache20 AOSP userspace
- Rust Ос Для Pixel 6 Pro: Asahi Linux
- History Timelines: Jolla
- Cmdline: Cmdlinea
- Test Qemu: testqemush
- BootCell
- Rust Os Projects: AginxOS Linux  Rust user
- .new
- mmio.rs
- Console
- mmio/src/dma.rs
- pci/src/lib.rs
- Google Tensor GS101 SoC
- Lib: kcoresrclibrs
- Rust Ос Для Pixel 6 Pro: ACPM firmware interface
- Papers Rfl Memsafety: Rust ashmem module Andro
- pci/src/dt.rs
- Lib: Stringsa
- PciTransport<I>
- Papers Rfl Memsafety: Rust DMA controversy Tor
- Qemu: qemush
- FakeFunction
- Transport
- Function<C>
- writes_reach_the_disk_and_read_back
- Rust Ос Для Pixel 6 Pro: Windows Phone  Windows 1
- Architecture Platforms Ui: Android power profiles b
- Error
- CpuInterface
- Error
- mmio/src/mock.rs
- Readme: rusttoolchaintoml pinned
- MmioTransport<I>
- Phosh
- Buffer
- Formatter
- Nura (formerly postmarketOS)
- Plasma Mobile
- test-qemu.sh
- CLAUDE.md
- iOS-style GUI legal risk
- Sailfish OS
- Cmdline<'a>
- virtio.rs
- tick.rs
- TableMemory
- Definition of 'primarily written in Rust'
- Doze and App Standby
- Lomiri (Ubuntu Touch shell)
- Firefox OS (Mozilla)
- console.rs
- kcore/src/lib.rs
- ACPM firmware interface
- 2025 Maintainers Summit (LWN)
- pixel-bootimg.sh
- Strings<'a>
- Lomiri (Ubuntu Touch) on Mir
- Rust DMA controversy (Torvalds, Feb 2025)
- init
- build.sh
- qemu.sh
- Firefox OS
- Plasma Mobile / KWin
- Sailfish OS (Jolla)
- Sxmo
- Tizen
- Windows Phone / Windows 10 Mobile
- Android power profiles (battery accounting)
- Cutie Shell
- The Performance of u-Kernel-Based Systems (L4Linux, SOSP 1997)
- SailfishOS lipstick
- amba/src/lib.rs
- enabled
- kernel/src/pci.rs
- FakeEcam
- map_one
- virtio/src/lib.rs
- MmioRegion
- Address
- Io
- Pl061<I>
- robustness.rs
- Recommended learning resources
- Edge
- Bar
- capability_lists_are_walked_and_loops_stop
- .read8
- Event
- .io
- Context<M>
- new_root
- &T
- plan_fixtures.rs
- Trigger
- .read32
- .write64

## God Nodes (most connected - your core abstractions)
1. `IrqCell` - 47 edges
2. `MockIo` - 44 edges
3. `BootCell` - 40 edges
4. `Node` - 39 edges
5. `Q19–Q20 notes: Single-developer porting roadmap (Pixel 6 Pro/GS101) and learning resources` - 39 edges
6. `MockRam` - 36 edges
7. `PhysRange` - 35 edges
8. `MmioRegion` - 34 edges
9. `Fdt` - 34 edges
10. `Transport` - 33 edges

## Surprising Connections (you probably didn't know these)
- `Rule: unsafe only in kcore, mmio (and ulib svc)` --semantically_similar_to--> `Unsafe confined to kcore and mmio (compiler-enforced)`  [INFERRED] [semantically similar]
  CLAUDE.md → docs/kernel/ARCHITECTURE.md
- `Rule: no hard-coded board addresses (discover from DT)` --semantically_similar_to--> `No board addresses in code (all from device tree)`  [INFERRED] [semantically similar]
  CLAUDE.md → docs/kernel/ARCHITECTURE.md
- `run()` --calls--> `claim_mmio()`  [INFERRED]
  kernel/src/selftest.rs → crates/kcore/src/resources.rs
- `mmu_tests()` --references--> `Esr`  [INFERRED]
  kernel/src/selftest.rs → crates/kcore/src/exception.rs
- `PHANDLE` --references--> `BootCell`  [EXTRACTED]
  kernel/src/iommu.rs → crates/kcore/src/sync.rs

## Import Cycles
- 1-file cycle: `crates/drivers/pci/src/lib.rs -> crates/drivers/pci/src/lib.rs`
- 1-file cycle: `crates/mmio/src/dma.rs -> crates/mmio/src/dma.rs`
- 2-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/pci.rs -> crates/drivers/virtio/src/lib.rs`
- 2-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/mmio.rs -> crates/drivers/virtio/src/lib.rs`
- 2-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/queue.rs -> crates/drivers/virtio/src/lib.rs`
- 2-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/transport.rs -> crates/drivers/virtio/src/lib.rs`
- 2-file cycle: `crates/drivers/smmu-v3/src/lib.rs -> crates/drivers/smmu-v3/src/pagetable.rs -> crates/drivers/smmu-v3/src/lib.rs`
- 3-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/pci.rs -> crates/drivers/virtio/src/queue.rs -> crates/drivers/virtio/src/lib.rs`
- 3-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/pci.rs -> crates/drivers/virtio/src/transport.rs -> crates/drivers/virtio/src/lib.rs`
- 3-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/mock.rs -> crates/drivers/virtio/src/transport.rs -> crates/drivers/virtio/src/lib.rs`
- 3-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/mock.rs -> crates/drivers/virtio/src/mmio.rs -> crates/drivers/virtio/src/lib.rs`
- 3-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/mmio.rs -> crates/drivers/virtio/src/transport.rs -> crates/drivers/virtio/src/lib.rs`
- 3-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/transport.rs -> crates/drivers/virtio/src/queue.rs -> crates/drivers/virtio/src/lib.rs`
- 4-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/pci.rs -> crates/drivers/virtio/src/transport.rs -> crates/drivers/virtio/src/queue.rs -> crates/drivers/virtio/src/lib.rs`
- 4-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/mock.rs -> crates/drivers/virtio/src/transport.rs -> crates/drivers/virtio/src/queue.rs -> crates/drivers/virtio/src/lib.rs`
- 4-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/mock.rs -> crates/drivers/virtio/src/mmio.rs -> crates/drivers/virtio/src/transport.rs -> crates/drivers/virtio/src/lib.rs`
- 4-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/mmio.rs -> crates/drivers/virtio/src/transport.rs -> crates/drivers/virtio/src/queue.rs -> crates/drivers/virtio/src/lib.rs`
- 5-file cycle: `crates/drivers/virtio/src/lib.rs -> crates/drivers/virtio/src/mock.rs -> crates/drivers/virtio/src/mmio.rs -> crates/drivers/virtio/src/transport.rs -> crates/drivers/virtio/src/queue.rs -> crates/drivers/virtio/src/lib.rs`

## Hyperedges (group relationships)
- **ACPM firmware-mediated power management (PMIC, DVFS, thermal)** — docs_research_notes_rust_ос_для_pixel_6_pro_q01_gs101_mainline_acpm_ipc, docs_research_notes_rust_ос_для_pixel_6_pro_q01_gs101_mainline_exynos_mailbox, docs_research_notes_rust_ос_для_pixel_6_pro_q01_gs101_mainline_s2mpg10_s2mpg11_pmic, docs_research_notes_rust_ос_для_pixel_6_pro_q01_gs101_mainline_cpu_dvfs_acpm_cpufreq, docs_research_notes_rust_ос_для_pixel_6_pro_q01_gs101_mainline_acpm_tmu_thermal [EXTRACTED 1.00]
- **Mali-G78 driver gap across Panfrost/Panthor/Tyr/Mesa** — docs_reports_rust_ос_для_pixel_6_pro_mali_g78_gpu, docs_reports_rust_ос_для_pixel_6_pro_panfrost, docs_reports_rust_ос_для_pixel_6_pro_panthor, docs_reports_rust_ос_для_pixel_6_pro_tyr_driver, docs_reports_rust_ос_для_pixel_6_pro_mesa_panfrost [EXTRACTED 1.00]
- **Confirmed blockers to a phone OS on Pixel 6 Pro** — docs_reports_rust_ос_для_pixel_6_pro_decon_trigger_blocker, docs_reports_rust_ос_для_pixel_6_pro_mali_g78_gpu, docs_reports_rust_ос_для_pixel_6_pro_gs101_pcie_controller, docs_reports_rust_ос_для_pixel_6_pro_exynos_5123_modem, docs_reports_rust_ос_для_pixel_6_pro_google_vendor_license, docs_reports_rust_ос_для_pixel_6_pro_anti_rollback, docs_reports_rust_ос_для_pixel_6_pro_gpl_derivation_question [EXTRACTED 1.00]
- **Pixel 6 Pro boot chain for custom kernels** — docs_reports_rust_ос_для_pixel_6_pro_lk_pixel_loader, docs_reports_rust_ос_для_pixel_6_pro_avb_2_0, docs_reports_rust_ос_для_pixel_6_pro_boot_image_v4, docs_reports_rust_ос_для_pixel_6_pro_vendor_boot, docs_reports_rust_ос_для_pixel_6_pro_fastboot_stage_boot, docs_reports_rust_ос_для_pixel_6_pro_anti_rollback, docs_reports_rust_ос_для_pixel_6_pro_linaro_pixelscripts [EXTRACTED 1.00]
- **GS101/Pixel 6 upstream bring-up sequence (board DT -> 6.8 -> UFS -> simplefb)** — docs_research_notes_rust_ос_для_pixel_6_pro_q19_20_roadmap_resources_oriole_board_dt_patch, docs_research_notes_rust_ос_для_pixel_6_pro_q19_20_roadmap_resources_linux_6_8, docs_research_notes_rust_ос_для_pixel_6_pro_q19_20_roadmap_resources_ufs_exynos_gs101_series, docs_research_notes_rust_ос_для_pixel_6_pro_q19_20_roadmap_resources_pixel6_simplefb_series, docs_research_notes_rust_ос_для_pixel_6_pro_q19_20_roadmap_resources_earlycon [EXTRACTED 1.00]
- **Historical mobile OS outcomes (Firefox OS, Ubuntu Touch, Windows Phone, Tizen, Sailfish OS)** — docs_research_notes_rust_ос_для_pixel_6_pro_q15_16_history_timelines_firefox_os, docs_research_notes_rust_ос_для_pixel_6_pro_q15_16_history_timelines_ubuntu_touch, docs_research_notes_rust_ос_для_pixel_6_pro_q15_16_history_timelines_windows_10_mobile, docs_research_notes_rust_ос_для_pixel_6_pro_q15_16_history_timelines_tizen, docs_research_notes_rust_ос_для_pixel_6_pro_q15_16_history_timelines_sailfish_os [EXTRACTED 1.00]
- **K7 virtio device stack (DMA memory, transport, drivers, test models)** — docs_kernel_architecture_dmamemory_trait, docs_kernel_architecture_dmabuffer, docs_kernel_architecture_virtio_mmio_transport, docs_kernel_architecture_mockdevice, docs_kernel_architecture_mockram, docs_kernel_roadmap_virtio_blk_driver, docs_kernel_roadmap_virtio_gpu_driver, docs_kernel_roadmap_virtio_input_driver [EXTRACTED 1.00]
- **MMIO capability model (Io trait, MmioRegion, claim_mmio, MockIo, driver pattern)** — docs_kernel_architecture_io_trait, docs_kernel_architecture_mmioregion, docs_kernel_architecture_claim_mmio, docs_kernel_architecture_mockio, docs_kernel_architecture_driver_pattern [EXTRACTED 1.00]
- **Open-source mobile shells built on Linux/Wayland userspace** — docs_research_notes_rust_ос_для_pixel_6_pro_q12_14_architecture_platforms_ui_phosh, docs_research_notes_rust_ос_для_pixel_6_pro_q12_14_architecture_platforms_ui_plasma_mobile, docs_research_notes_rust_ос_для_pixel_6_pro_q12_14_architecture_platforms_ui_lomiri, docs_research_notes_rust_ос_для_pixel_6_pro_q12_14_architecture_platforms_ui_sxmo [EXTRACTED 1.00]
- **Pixel 6 Pro camera pipeline (sensor → I²C/CSI-2 PHY → CSIS DMA → SysMMU → ISP, programmed via LWIS by Lyric HAL)** — docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_camera_sensors, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_hsi2c_camera_buses, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_combo_dphy_cphy, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_csis_receivers, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_sysmmu_v8, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_isp_pipeline, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_lwis, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_lyric_hal [EXTRACTED 1.00]
- **Pixel experiments before drivers (E3, E4, E5, V5-V8)** — docs_kernel_roadmap_e3_v3_first_pixel_boot, docs_kernel_roadmap_e4_s2mpu_sysmmu_dump, docs_kernel_roadmap_e5_v4_splash_fill, docs_kernel_roadmap_v5_cmu_pinctrl_usi_drivers, docs_kernel_roadmap_v6_ufs_usb_console, docs_kernel_roadmap_v7_sec_ts_touch, docs_kernel_roadmap_v8_dpu_panel [EXTRACTED 1.00]
- **Per-artefact licensing of a Pixel 6 Pro OS image** — docs_research_notes_rust_ос_для_pixel_6_pro_q17_18_legal_licensing_linux_kernel_license_gpl2_syscall_note, docs_research_notes_rust_ос_для_pixel_6_pro_q17_18_legal_licensing_apache_2_0, docs_research_notes_rust_ос_для_pixel_6_pro_q17_18_legal_licensing_pixel_vendor_binaries, docs_research_notes_rust_ос_для_pixel_6_pro_q17_18_legal_licensing_linux_firmware_whence, docs_research_notes_rust_ос_для_pixel_6_pro_q17_18_legal_licensing_bionic_libc, docs_research_notes_rust_ос_для_pixel_6_pro_q17_18_legal_licensing_mali_kbase_gpu_driver [EXTRACTED 1.00]
- **Rust drivers in mainline Linux at v7.4-rc7** — docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_ax88796b_phy, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_qt2025_phy, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_drm_panic_qr, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_rnull, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_tyr, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_rust_binder, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_nova_core, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_nova_drm, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_rcpufreq_dt, docs_research_notes_rust_ос_для_pixel_6_pro_q09_11_papers_rfl_memsafety_pwm_th1520 [EXTRACTED 1.00]
- **Rust OS boots on commercial smartphones (screen/console only)** — docs_research_notes_rust_ос_для_pixel_6_pro_q07_08_rust_os_projects_redox_pixel3, docs_research_notes_rust_ос_для_pixel_6_pro_q07_08_rust_os_projects_redox_key2le, docs_research_notes_rust_ос_для_pixel_6_pro_q07_08_rust_os_projects_kestrel_oneplus6 [EXTRACTED 1.00]
- **s5123 CP bring-up: GPIO power sequence, SPI boot, PCIe link, SIT/SIPC IPC** — docs_research_notes_rust_ос_для_pixel_6_pro_q02_04_firmware_gpu_modem_cp_gpio_power_sequence, docs_research_notes_rust_ос_для_pixel_6_pro_q02_04_firmware_gpu_modem_cp_spi_boot, docs_research_notes_rust_ос_для_pixel_6_pro_q02_04_firmware_gpu_modem_gs101_pcie_rc, docs_research_notes_rust_ос_для_pixel_6_pro_q02_04_firmware_gpu_modem_sit_sipc5_protocol, docs_research_notes_rust_ос_для_pixel_6_pro_q02_04_firmware_gpu_modem_samsung_cpif, docs_research_notes_rust_ос_для_pixel_6_pro_q02_04_firmware_gpu_modem_exynos_modem_5123 [EXTRACTED 1.00]
- **Boot-time measurement toolkit (stock baseline and own-kernel timestamps)** — docs_research_notes_трек_2_загрузка_и_драйверы_t2_1_boot_chain_timing_ro_boot_boottime, docs_research_notes_трек_2_загрузка_и_драйверы_t2_1_boot_chain_timing_bootstat, docs_research_notes_трек_2_загрузка_и_драйверы_t2_1_boot_chain_timing_boot_analysis_tools, docs_research_notes_трек_2_загрузка_и_драйверы_t2_1_boot_chain_timing_stock_baseline_procedure, docs_reports_трек_2_загрузка_и_драйверы_pixel_6_pro_cntvct_timestamps, docs_reports_трек_2_загрузка_и_драйверы_pixel_6_pro_benchmark_plan [INFERRED 0.85]
- **DMA safety depends on IOMMU control (SysMMU v8 / S2MPU) before driver isolation** — docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_sysmmu_v8, docs_research_notes_трек_2_загрузка_и_драйверы_t2_2_hardware_inventory_camera_s2mpu, docs_research_notes_трек_2_загрузка_и_драйверы_t2_3_rust_driver_arch_rea_rfl_dma_coherent, docs_research_notes_трек_2_загрузка_и_драйверы_t2_3_rust_driver_arch_rea_framekernel, docs_reports_трек_2_загрузка_и_драйверы_pixel_6_pro_e4_dma_state [INFERRED 0.85]
- **Pixel 6 Pro custom kernel boot flow** — docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_bootloader_unlock, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_disable_verification, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_lk_pixel_loader, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_avb2, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_boot_header_v4, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_vendor_boot, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_dtbo_board_id_overlays, docs_research_notes_rust_ос_для_pixel_6_pro_q05_06_uart_bootchain_bootloader_dt_constraints [INFERRED 0.85]

## Communities (217 total, 67 thin omitted)

### Community 0 - "GS101 Mainline Linux Support"
Cohesion: 0.05
Nodes (75): Q1 — Mainline Linux support for GS101 (Pixel 6/6 Pro) per subsystem, ACPM firmware IPC (exynos-acpm), ACPM-TMU thermal driver (v7.4-rc1, no DT node), André Draszik (Linaro), clk-gs101 CMU clock driver, CPU DVFS via ACPM clocks + cpufreq-dt OPP tables, Google downstream kernel/gs + kernel/google-modules, Exynos mailbox (google,gs101-mbox) (+67 more)

### Community 1 - "PhysRange"
Cohesion: 0.11
Nodes (14): compute(), MAX_RANGES, add_merges_overlapping_and_adjacent(), align_down(), align_up(), Builder, Builder<N>, capacity_error_leaves_set_unchanged() (+6 more)

### Community 2 - "process.rs"
Cohesion: 0.06
Nodes (45): attrs_for(), before_user_return(), BY_TID, bytes_written(), current_pid(), DISPLAY_INFO, EFAULT, EINVAL (+37 more)

### Community 3 - "super"
Cohesion: 0.08
Nodes (28): Builder, dynamic(), parses_pie_with_relative_relocations(), program(), R, rejects_unsafe_layouts(), rejects_unsupported_files_and_relocations(), rela() (+20 more)

### Community 4 - "GICv3 Driver Registers"
Cohesion: 0.13
Nodes (21): Call, call_async(), call(), CpuDesc, cpus(), CPUS, IPI_CALL, IPI_PING (+13 more)

### Community 5 - "selftest.rs"
Cohesion: 0.06
Nodes (29): BRK_HITS, CONTENDED, DATA_PROBE, DISK_WRITE_TAG, EC_DABT_LOWER, EC_SYSREG_TRAP, EXPECTED_FAULT, FAULT_ESR (+21 more)

### Community 6 - "CPU And GIC Sysregs"
Cohesion: 0.06
Nodes (40): DT_JMPREL, DT_NULL, DT_REL, DT_RELA, DT_RELAENT, DT_RELASZ, DT_RELR, EM_AARCH64 (+32 more)

### Community 7 - "ulib/src/lib.rs"
Cohesion: 0.08
Nodes (31): Console, DISPLAY_INFO, display_info(), EFAULT, EINVAL, EIO, ENODEV, ENOSYS (+23 more)

### Community 8 - "Pixel Hardware And Camera Inventory"
Cohesion: 0.15
Nodes (16): add_ram(), ClaimError, AddressOverflow, AlreadyClaimed, Empty, MapFailed, OverlapsRam, TableFull (+8 more)

### Community 9 - "interrupts.rs"
Cohesion: 0.15
Nodes (15): Redistributor, FRAMES, Gic, GIC, HANDLERS, HandlerTable, init_secondary(), init_this_cpu() (+7 more)

### Community 10 - "PL061 GPIO Driver"
Cohesion: 0.05
Nodes (32): CTLR, CTLR_ARE_NS, CTLR_ENABLE_G1, CTLR_ENABLE_G1A, CTLR_RWP, DEFAULT_POLL_LIMIT, DEFAULT_PRIORITY, finds_redistributor_by_affinity() (+24 more)

### Community 11 - "DT Node Navigation"
Cohesion: 0.06
Nodes (40): alloc_frames(), alloc_pages_raw(), ALLOCATOR, clean_dcache(), __data_start, dcache_line(), EARLY_POOL_PAGES, enable() (+32 more)

### Community 12 - "Fdt"
Cohesion: 0.08
Nodes (16): Fdt, InterruptMap, PropIter, Region, gic_regions(), QEMU, QEMU_EL2, RAVEN (+8 more)

### Community 13 - "check_access"
Cohesion: 0.16
Nodes (5): check_access(), read16(), read64(), read8(), write32()

### Community 14 - "Kernel Interrupt Routing"
Cohesion: 0.13
Nodes (32): Hardware and driver compatibility matrix (§5), E4: read S2MPU/SysMMU state at kernel entry, t2-2 Hardware inventory and camera notes, ACPM firmware (DVFS, regulators, thermal), AoC (Always-on Compute) DSP + aoc.bin, Wi-Fi/BT Broadcom BCM4389, Pixel 6 Pro camera architecture: I²C control + MIPI CSI-2 data (not PCIe), Camera sensors GN1, IMX663, IMX386, IMX586 (+24 more)

### Community 15 - "Kernel SMP Calls And IPIs"
Cohesion: 0.11
Nodes (31): Q19–Q20 notes: Single-developer porting roadmap (Pixel 6 Pro/GS101) and learning resources, Android bootloader (boot/vendor_boot/init_boot, A/B slots, AVB), android-mainline downstream branch, arm64 Linux boot protocol (MMU off, DTB in x0, EL2/EL1, GICv3 SRE), Arm Architecture Reference Manual A-profile (DDI 0487, Issue L.b), Arm 'Learn the architecture' AArch64 guides (exception model, MMU, GIC, timer), ARM System Developer's Guide (Sloss, Symes, Wright, 2004), The Asterinas Book (Rust framekernel, Linux ABI) (+23 more)

### Community 16 - "sched.rs"
Cohesion: 0.05
Nodes (60): Cpu, Error, BadCpu, BadPriority, BadTid, NotCurrent, exit_and_reap(), fairness_simulation() (+52 more)

### Community 17 - "Rust OS Projects Survey"
Cohesion: 0.08
Nodes (26): BYTES_PER_PIXEL, CMD_GET_DISPLAY_INFO, CMD_RESOURCE_ATTACH_BACKING, CMD_RESOURCE_CREATE_2D, CMD_RESOURCE_FLUSH, CMD_SET_SCANOUT, CMD_TRANSFER_TO_HOST_2D, CONTROLQ (+18 more)

### Community 18 - "Roadmap And Learning Resources"
Cohesion: 0.09
Nodes (30): Q17–Q18 notes: Legal risks of iOS-like UI; licensing of Linux, AOSP, vendor code, firmware, Android brand guidelines (Android/Google Play trademarks), AOSP licensing policy (Apache-2.0 preferred, avoids LGPL), Apache License 2.0, Apple Guidelines for Using Apple Trademarks and Copyrights, Apple patents '647 quick links / '721 slide-to-unlock / '172 autocorrect, Apple UI utility patents '381 / '915 / '163, Apple v. Microsoft, 35 F.3d 1435 (9th Cir. 1994) - not opened (+22 more)

### Community 19 - "smmu-v3/src/lib.rs"
Cohesion: 0.03
Nodes (74): ADDR_MASK_51_4, ADDR_MASK_51_5, ADDR_MASK_51_6, CACHE_WB, CD_A, CD_AA64, CD_ASET, CD_EPD1 (+66 more)

### Community 20 - "PL011 UART Driver"
Cohesion: 0.12
Nodes (17): a_silent_device_times_out_and_is_reset(), device_errors_are_reported(), Display<M>, drawing_and_flushing_clip_to_the_screen(), Error, Device, NoDisplay, NotAGpu (+9 more)

### Community 21 - "pagetable.rs"
Cohesion: 0.10
Nodes (20): Access, ReadOnly, ReadWrite, AF, AP_RDONLY, AP_UNPRIV, ATTR_IDX_CACHE, bad_addresses_are_refused() (+12 more)

### Community 22 - "psci.rs"
Cohesion: 0.15
Nodes (19): call(), call3(), Conduit, Hvc, Smc, cpu_on(), CPU_ON, PSCI_VERSION (+11 more)

### Community 23 - "DT Structure Parsing"
Cohesion: 0.10
Nodes (26): EC_BRK64, EC_DABT_LOWER, EC_IABT_CURRENT, EC_IABT_LOWER, EC_PC_ALIGN, EC_SERROR, EC_SP_ALIGN, EC_SVC64 (+18 more)

### Community 24 - "Q15–Q16 notes: Historical mobile OS outcomes and hardware-enablement timelines"
Cohesion: 0.10
Nodes (25): Q15–Q16 notes: Historical mobile OS outcomes and hardware-enablement timelines, Canonical, GS101 / Pixel 6 device tree in mainline Linux v6.8, Joe Belfiore tweets: new features/hw 'aren't the focus' (2017-10-08), Librem 5 (Purism), Linaro GS101/Oriole minimal support patch series (Peter Griffin, 2023-10-05), Microsoft FY2015 $7.5B Phone Hardware impairment (Form 10-K), Nokia Devices & Services acquisition (2014-04-25) (+17 more)

### Community 25 - "init/src/main.rs"
Cohesion: 0.08
Nodes (16): disk(), screen(), FAULT_KERNEL_WRITE, FAULT_UNMAPPED, HELLO, ISOLATION, KEY_COLOURS, main() (+8 more)

### Community 26 - "DT Header And Tokens"
Cohesion: 0.16
Nodes (13): DIR, gpio(), IBE, IC, IE, IEV, IS, masked_data_read() (+5 more)

### Community 27 - "Fdt<'a>"
Cohesion: 0.22
Nodes (7): align4(), Children<'a>, cstr(), Fdt<'a>, NodeIter<'a>, Property, PropIter<'a>

### Community 28 - "mmio/src/mock.rs"
Cohesion: 0.24
Nodes (3): dma_buffers_share_ram_with_the_device_side(), MockDma, write_hook_models_side_effects()

### Community 29 - "pl031/src/lib.rs"
Cohesion: 0.13
Nodes (8): CR, DateTime, DR, ICR, IMSC, MR, PART_NUMBER, RIS

### Community 30 - "MockRam"
Cohesion: 0.20
Nodes (4): aligned_allocations(), allocation_failure_injection(), dma_overrun_panics(), MockRam

### Community 31 - "fdt/src/lib.rs"
Cohesion: 0.09
Nodes (19): be64(), CELL_LISTS, FDT_BEGIN_NODE, FDT_END_NODE, FDT_MAGIC, FDT_NOP, FDT_PROP, HEADER_SIZE (+11 more)

### Community 32 - "thread.rs"
Cohesion: 0.11
Nodes (24): ASIDS, HEAP, ROOT, IrqCell, adopt_current(), Context, create(), current() (+16 more)

### Community 33 - "Research Method And Evidence Rules"
Cohesion: 0.11
Nodes (22): Aero, ArceOS, aster-device (safe-Rust device model), Asterinas, Q7-Q8: Rust OS projects and Rust OS on real smartphones, Hermit unikernel, Hubris (Oxide), Kerla (+14 more)

### Community 34 - "GIC Errors And Polling"
Cohesion: 0.19
Nodes (9): Distributor<D>, Error, BadIntId, NoSystemRegisters, Timeout, poll(), Redistributor<R>, set_priority() (+1 more)

### Community 35 - "virtio-input/src/lib.rs"
Cohesion: 0.10
Nodes (19): buffers_are_recycled_indefinitely(), DEVICE_ID, Error, NotAnInputDevice, Transport, EV_ABS, EV_KEY, EV_REL (+11 more)

### Community 36 - "iommu.rs"
Cohesion: 0.09
Nodes (23): DOMAIN, attach(), attach_scratch(), Attached, Burst, detach(), Domain, Driver (+15 more)

### Community 37 - "Fdt<'a>"
Cohesion: 0.17
Nodes (5): Children, Cpu, Node, NodeIter, phandle_list()

### Community 38 - "Rust For Linux Drivers"
Cohesion: 0.17
Nodes (21): Planned subsystems pipeline (frames to compositor), simplefb blocked by DECON trigger, T0 CNTVCT_EL0 capture, What runs where (QEMU vs Pixel matrix), Boot-time measurement on device (Track 2 §9), E3/V3: first Pixel boot over UART, E4: S2MPU/SysMMU state dump, E5/V4: cont_splash_mem colour fill (+13 more)

### Community 39 - "Per-CPU Timer Tick"
Cohesion: 0.12
Nodes (18): DEFAULT_SPIN_LIMIT, fifo_mode_waits_for_tx_full_to_clear(), fifo_receive_uses_count_and_full_flag(), fifo_uart(), never_reconfigures_the_port(), non_fifo_mode_waits_for_tx_buffer_empty(), SamsungUart, UFCON (+10 more)

### Community 40 - "paging.rs"
Cohesion: 0.10
Nodes (18): ADDR_MASK, AF, AP_EL0, AP_READ_ONLY, ATTR_INDEX_DEVICE, ATTR_INDEX_MASK, ATTR_INDEX_NORMAL, ENTRIES (+10 more)

### Community 41 - "Mobile OS History"
Cohesion: 0.14
Nodes (18): Binding, build(), device_of(), DriverMatch, DtGraph, is_within(), Unmanaged, CMUS (+10 more)

### Community 42 - "GIC CPU Interface Trait"
Cohesion: 0.10
Nodes (19): allocator(), attach(), bind(), Blk, CAPACITY, DEV, DISK, domain() (+11 more)

### Community 43 - "K7: QEMU virtio devices (blk, gpu, input)"
Cohesion: 0.18
Nodes (21): Devices and DMA (K7), Display: guest framebuffer on host resource 1 / scanout 0, mmio::dma::DmaMemory trait, QEMU metrics M2/M3/M4, virtio_mmio::mock::MockDevice, mmio MockRam (fake physical memory), SleepLock and Waiter::step (park until device IRQ), Boot timeline (timestamped phase boundaries) (+13 more)

### Community 44 - "Graph<T>"
Cohesion: 0.11
Nodes (14): Entry, Graph, Graph<T>, NodeId, Outcome, Absent, Bound, Cycle (+6 more)

### Community 45 - "Fdt"
Cohesion: 0.21
Nodes (13): BOOT_INFO, BootInfo, dtb_slice(), __image_end, kcore_boot_main(), kernel_main(), MAX_DTB_SIZE, banner() (+5 more)

### Community 46 - "Research Track 2 Boot Drivers: Rust OS for Pixel 6 Pro"
Cohesion: 0.10
Nodes (17): CFG_CAPACITY, DATA, DEVICE_ID, F_FLUSH, F_RO, HEADER, MAX_SECTORS, QUEUE_SIZE (+9 more)

### Community 49 - "display.rs"
Cohesion: 0.15
Nodes (10): bind(), fill(), Gpu, GPU, SIZE, SPLASH_BACKGROUND, SPLASH_BAR, TIMEOUT_MS (+2 more)

### Community 50 - "kcore/src/smp.rs"
Cohesion: 0.15
Nodes (15): is_online(), kcore_secondary_main(), kernel_secondary_main(), MAX_CPUS, ONLINE, SECONDARIES_STARTED, SecondaryBoot, STACK_PAGES (+7 more)

### Community 51 - "Architecture: mmbitmap allocator no in"
Cohesion: 0.15
Nodes (18): EL0 fault kills only the faulting process, GICv3 interrupts (affinity routing, Group 1), High-half kernel in TTBR1, KPTI-style user tables (planned), IrqCell, Preemption at end of IRQ dispatch after EOI, Safe context switch (refcounted contexts, CAS running flag), Per-CPU thread pinning with SGI 2 wake-ups, Threads and scheduling: policy (sched) vs mechanism (kcore::thread) (+10 more)

### Community 52 - "t2-1 Boot chain timing notes"
Cohesion: 0.23
Nodes (16): Boot levers sized by Google measurements (§3.4), Boot stages and who controls them (§3.1), t2-1 Boot chain timing notes, ABL (LK-based pixel_loader), Asynchronous probing, AVB ORANGE/YELLOW warning screen (~10 s, T2-B05), Boot analysis tools: bootchart, systrace, bootanalyze.py (T2-B04), bootstat (GetAbsoluteBootTime excludes SW) (+8 more)

### Community 53 - "t2-3 Rust driver architecture and REA notes"
Cohesion: 0.14
Nodes (23): Open drivers: licenses and maturity (§5.2), REA usefulness assessment (§8), Risk register R1–R12 (§10), Rust driver architecture recommendation: framekernel (§7.2), t2-3 Rust driver architecture and REA notes, Asterinas framekernel, Kestrel (framekernel, OnePlus 6), Microkernel (drivers as processes) option (+15 more)

### Community 54 - "VirtioBlk<T, M>"
Cohesion: 0.21
Nodes (3): an_abandoned_request_resets_the_device(), one_request_at_a_time(), VirtioBlk<T, M>

### Community 55 - "Cargo: amba"
Cohesion: 0.19
Nodes (14): Project rules, ELF loading into processes (process.rs), Kernel Architecture, copy_from_user/copy_to_user via LDTRB/STTRB with fault fix-up, crates/devgraph (device dependency graph from the DT), crates/elf (ELF64 load plans, fuzzed), crates/fdt (device tree parser, forbid(unsafe_code)), crates/hal (hardware abstraction traits) (+6 more)

### Community 56 - "pl011/src/lib.rs"
Cohesion: 0.12
Nodes (15): CR, CR_RXE, CR_TXE, CR_UARTEN, DEFAULT_SPIN_LIMIT, DR, enable_preserves_other_control_bits(), FR (+7 more)

### Community 57 - "virtio/src/pci.rs"
Cohesion: 0.07
Nodes (27): Function, dropping_the_transport_resets_the_device(), CACHED_QUEUES, CAP_COMMON, CAP_DEVICE, CAP_ISR, CAP_NOTIFY, COMMON_SIZE (+19 more)

### Community 58 - "AddressSpace"
Cohesion: 0.14
Nodes (6): AddressSpace, alloc_asid(), free_asid(), free_pages_raw(), UserFrames, zero_frame()

### Community 59 - "wait.rs"
Cohesion: 0.11
Nodes (10): Guard, Guard<'_, T>, SleepLock, SleepLock<T>, Slot, Absent, Free, Held (+2 more)

### Community 60 - "MASTER_RESEARCH_PROMPT"
Cohesion: 0.17
Nodes (15): MASTER_RESEARCH_PROMPT, Mandatory Citation Protocol, Evidence Classification A–H, Evidence Ledger, Required final report structure (in Russian), Q12 Microkernels versus monolithic kernels, Q19 Single-developer kernel-porting roadmap, Q1 GS101 mainline Linux support (+7 more)

### Community 61 - "Track 2 report: boot path and drivers for Pixel 6 Pro (RU)"
Cohesion: 0.24
Nodes (12): Track 2 report: boot path and drivers for Pixel 6 Pro (RU), ABL requirements for our image (header v4, /chosen/bootargs, fastboot boot) (§3.2), Benchmark plan M1–M8 (§9), CNTVCT_EL0 phase timestamps (T0) built-in measurement, E3: ABL boots non-Linux image, report CurrentEL over UART, Quick validation experiments E1–E8 (§11.2), Initialization dependency graph (PSCI, CMU, ACPM, SysMMU, UFS, USB, simplefb, touch) (§4.2), Proposed boot architecture phases 0–4 (§4.1) (+4 more)

### Community 62 - "input.rs"
Cohesion: 0.09
Nodes (33): Event, bind(), DEVICE, Input, is_present(), PENDING_PRESS, PRESS, Queue (+25 more)

### Community 63 - "Pl031"
Cohesion: 0.24
Nodes (5): Pl031, Pl031<I>, rtc(), starts_a_stopped_counter_and_arms_alarm(), RTC

### Community 64 - "Results"
Cohesion: 0.28
Nodes (17): block_tests(), devgraph_test(), device_tests(), disk_pattern(), display_test(), frame_test(), heap_test(), iommu_tests() (+9 more)

### Community 65 - "Rust Ос Для Pixel 6 Pro: Broadcom BCM4389 WiFiBlu"
Cohesion: 0.15
Nodes (10): Zircon (Fuchsia kernel), Android hardware-backed Keystore (TEE), Apple Platform Security guide (Aug 2026), Q12-Q14: Kernel architecture, iOS/Android security and power, mobile UI stacks, DriverKit (user-space drivers), Fuchsia Driver Framework v2 (driver hosts), IOKit, Secure Enclave (+2 more)

### Community 66 - "Rust-for-Linux (mainline, v7.4-rc7)"
Cohesion: 0.13
Nodes (16): Asix AX88796B Rust PHY driver, DRM panic QR code (Rust), Miguel Ojeda, nova-core (NVIDIA GSP), nova-drm, Pixel 6 Pro, T-HEAD TH1520 PWM (Rust), AMCC QT2025 Rust PHY driver (+8 more)

### Community 67 - "queue.rs"
Cohesion: 0.11
Nodes (15): a_device_naming_a_bad_descriptor_is_caught(), Buffer, chains_are_written_as_the_device_reads_them(), complete(), completion_frees_descriptors_for_reuse(), DESC_F_NEXT, DESC_F_WRITE, DESC_SIZE (+7 more)

### Community 68 - ".new"
Cohesion: 0.22
Nodes (8): a_device_that_needs_a_reset_fails_the_request(), a_failed_initialisation_leaves_the_device_reset(), allocation_failure_is_an_error_not_a_panic(), bad_requests_never_reach_the_device(), disk(), NotABlockDevice, read_only_devices_refuse_writes(), reads_into_a_lent_buffer()

### Community 69 - "SamsungUart<I>"
Cohesion: 0.31
Nodes (3): only_32_bit_accesses(), SamsungUart<I>, wedged_uart_drops_output()

### Community 70 - "Rust Ос Для Pixel 6 Pro: Google Android memorysaf"
Cohesion: 0.15
Nodes (12): BootCell, Device graph binding (devgraph::dt::build), Optional supplier edges, Probe waves, Finding: GS101 DT CMU-sysreg cycles, Cross-CPU call mailbox and IPI ping, Candidate: enable MMU earlier from entry.s, devgraph.fail fault injection (+4 more)

### Community 72 - "Papers Rfl Memsafety: Android memorysafety vul"
Cohesion: 0.16
Nodes (15): Agentic Discovery of Soundness Bugs in Safe Rust Bindings (arXiv 2026), Atmosphere: Practical Verified Kernels with Rust and Verus (SOSP 2025), The Case for Writing a Kernel in Rust (APSys 2017), Q9-Q11: Rust OS papers, Rust-for-Linux status, memory-safety data, FerroLens (arXiv preprint 2026), RedLeaf: Isolation and Communication in a Safe OS (OSDI 2020), Memory-Safety Challenge Considered Solved? Study with All Rust CVEs, Understanding memory and thread safety practices in real-world Rust (PLDI 2020) (+7 more)

### Community 73 - "Architecture Platforms Ui: Chromium 70 memoryunsafe"
Cohesion: 0.17
Nodes (11): kernel/google-modules/raviole-device repository (gs101 branches), GNU GPL version 2, GTK (LGPL-2.1-or-later declared; COPYING inconsistency), Kernel Enforcement Statement (GPLv3-style 30/60-day cure), Linux kernel licence: GPL-2.0-only WITH Linux-syscall-note, Mali kbase GPU kernel driver (GPL-2.0, google-modules/gpu), Phosh (GPL-3.0-or-later), Qt 6 (commercial / LGPLv3 / GPL) (+3 more)

### Community 74 - "K1: Exceptions, interrupt controller, timer"
Cohesion: 0.16
Nodes (12): Pre-commit checks (cargo test, cargo kclippy, test-qemu.sh), kcore::resources::claim_mmio (capability issuance), mmio::Io trait (bounds/alignment-checked access), MmioRegion (single ldr/str), mmio::mock::MockIo, SVC syscall ABI (x8 number, x0-x2 args), TrapFrame (288-byte) and exception vectors, EL1 virtual timer (100 Hz, absolute deadlines) (+4 more)

### Community 75 - "gpio.rs"
Cohesion: 0.17
Nodes (12): ProbeError, Absent, Failed, TimedOut, Controller, CONTROLLER, KEY_POWER, KEYS (+4 more)

### Community 76 - "user.rs"
Cohesion: 0.24
Nodes (11): EC_DABT_CURRENT, USER_BASE, USER_TOP, copy_from_user(), copy_to_user(), enter_user(), Fault, kcore_copy_from_user() (+3 more)

### Community 77 - "zones.rs"
Cohesion: 0.20
Nodes (12): PAGE_SHIFT, PAGE_SIZE, Ranges, discontiguous_banks_allocate_only_usable_memory(), layout(), MAX_ZONES, MIB, r() (+4 more)

### Community 78 - "RESEARCH_TRACK_2_BOOT_DRIVERS brief"
Cohesion: 0.18
Nodes (8): Rust OS for Pixel 6 Pro research report, Where Google can be outperformed (§6), RESEARCH_TRACK_2_BOOT_DRIVERS brief, Investigate real camera communication architecture (not PCIe), Brief §6: Actionable engineering plan (8 deliverables), Brief §2: Independently engineered drivers and hardware inventory, Brief §1: Design an optimized boot system, Brief §3: Where to outperform Google's implementation

### Community 79 - "Roadmap: BootCell"
Cohesion: 0.16
Nodes (13): Jeremy Soller, Kestrel on OnePlus 6 (SDM845, enchilada), Orbital (Redox display/login), Paul Sajna (sajattack), postmarketOS, Redox issue #367 / 2015 Lumia photo, Redox OS on BlackBerry KEY2 LE (Sep 2025), Redox OS (+5 more)

### Community 80 - "Rust Ос Для Pixel 6 Pro: Atmosphere Practical Ver"
Cohesion: 0.17
Nodes (13): Cmdline, Devices, DEVICES, Driver, driver(), DRIVERS, no_psci(), print() (+5 more)

### Community 81 - "K0: Boots in QEMU, reproducible baseline"
Cohesion: 0.22
Nodes (9): Boot path (entry.s to kernel_main phases), BootInfo hand-off to kernel_main, EL2 to EL1 drop, Linux arm64 Image header, PIE self-relocation (R_AARCH64_RELATIVE only), K0: Boots in QEMU, reproducible baseline, scripts/build.sh (Image + Image.lz4, header-checked), tools/check-image.py (Image header/relocation checker) (+1 more)

### Community 82 - "Error"
Cohesion: 0.15
Nodes (12): Error, BadLength, BadStatus, Broken, Busy, DeviceFailed, IoError, NoFlush (+4 more)

### Community 83 - "Timeline: timeliners"
Cohesion: 0.17
Nodes (12): Attributes, .DEVICE, .KERNEL_DATA, .KERNEL_RODATA, .KERNEL_TEXT, .USER_DATA, .USER_RODATA, .USER_TEXT (+4 more)

### Community 84 - "IoPageTable<M>"
Cohesion: 0.27
Nodes (3): index(), IoPageTable<M>, maps_walk_three_levels()

### Community 85 - "MockRam"
Cohesion: 0.08
Nodes (12): MAGIC_VALUE, Desc, Handler, MockDevice, process(), push_used(), Queue, RAM_SIZE (+4 more)

### Community 86 - "mmio/src/mock.rs"
Cohesion: 0.20
Nodes (8): misaligned_access_panics(), misaligned_narrow_access_panics(), MOCK_RAM_BASE, narrow_accesses_are_logged_with_their_width(), out_of_bounds_access_panics(), PAGE, Ram, scripted_reads_then_stored_value()

### Community 87 - "Architecture: Boot path entrys to kern"
Cohesion: 0.27
Nodes (10): mm::bitmap allocator (no in-band metadata), kcore::dma::DmaBuffer (owned coherent frames), Frame allocator (4 KiB zones per RAM range), TTBR0 identity map (4 KiB granule, 48-bit VA), Kernel heap (16-byte units, next-fit), Memory plan (ram / map / usable sets), MMU enable sequence (kcore::mm::enable), kcore::mm::OwnedFrames (+2 more)

### Community 88 - "Proposed 15-milestone roadmap"
Cohesion: 0.19
Nodes (12): arm64 Linux boot protocol, fastboot stage + fastboot boot (RAM boot), GICv3 interrupt controller, gs101-pixel-common.dtsi, Linaro pixelscripts, Linux mainline v7.4-rc7, MAX77759 TCPCI (USB-PD disabled), GS101 power domains series v8 (+4 more)

### Community 89 - "Primarily-written-in-Rust OS definition"
Cohesion: 0.15
Nodes (15): Asterinas framekernel, ASTERINAS framekernel paper (USENIX ATC 2025), GPL-2.0 (Linux kernel license), Hermit unikernel, Hubris, Kestrel framekernel, Linux-syscall-note boundary, moss kernel (+7 more)

### Community 90 - "Node<'a>"
Cohesion: 0.15
Nodes (5): be32(), InterruptMap<'a>, Interrupts, Node<'a>, Strings

### Community 91 - "model.rs"
Cohesion: 0.09
Nodes (18): C_BAD_CD, C_BAD_STE, C_BAD_STREAMID, consume(), F_ACCESS, F_PERMISSION, F_TRANSLATION, MASK_51_4 (+10 more)

### Community 92 - "cpu.rs"
Cohesion: 0.07
Nodes (13): affinity(), mpidr(), SELFTEST_BRK_IMM, enable_group1(), enable_system_registers(), end_of_interrupt(), isb(), send_sgi1() (+5 more)

### Community 95 - "&T"
Cohesion: 0.13
Nodes (3): NoAlloc<M>, DmaAllocator, &T

### Community 97 - "Architecture Platforms Ui: KWin"
Cohesion: 0.31
Nodes (8): absent_devices_block_dependents_but_are_healthy(), clock(), cycles_are_reported_not_probed(), diamond_probes_in_dependency_order_with_waves(), early_nodes_satisfy_dependents_and_are_not_probed(), failure_skips_only_dependents(), optional_edge_on_a_cycle_is_relaxed(), optional_edges_order_but_never_block()

### Community 99 - "Rust Ос Для Pixel 6 Pro: Apache20 AOSP userspace"
Cohesion: 0.29
Nodes (6): Inflight, Kind, Flush, Read, Write, VirtioBlk

### Community 100 - "Rust Ос Для Pixel 6 Pro: Asahi Linux"
Cohesion: 0.38
Nodes (5): Error, BadLayout, BadMagic, Truncated, UnsupportedVersion

### Community 101 - "History Timelines: Jolla"
Cohesion: 0.28
Nodes (8): before_user_return(), Esr, fatal(), kcore_exception_entry(), TrapFrame, fixup_copy_fault(), user_fault(), sync_hook()

### Community 102 - "Cmdline: Cmdlinea"
Cohesion: 0.26
Nodes (4): atomics_enabled(), SpinLock, OUTPUT, DIST_LOCK

### Community 103 - "Test Qemu: testqemush"
Cohesion: 0.22
Nodes (11): Google Android memory-safety vulnerability data, FerroLens preprint (arXiv 2612.15912), Mali-G78 GPU (Valhall JM), Mesa Panfrost (pan_model.c), Panfrost driver, Panthor driver, Rust for Linux: Understanding the Security Impact (ACSAC 2024), An Empirical Study of Rust-for-Linux (USENIX ATC 2024) (+3 more)

### Community 105 - "Rust Os Projects: AginxOS Linux  Rust user"
Cohesion: 0.29
Nodes (8): mark(), MAX, print(), record(), since_entry_us(), snapshot(), Timeline, TIMELINE

### Community 106 - ".new"
Cohesion: 0.22
Nodes (5): Distributor, distributor_reports_rwp_timeout(), enable_spi_configures_route_trigger_priority(), irouter_value(), redistributor_wake_timeout()

### Community 107 - "mmio.rs"
Cohesion: 0.07
Nodes (29): Identity, ack_interrupt(), CONFIG, CONFIG_GENERATION, DEVICE_FEATURES, DEVICE_FEATURES_SEL, DEVICE_ID, DRIVER_FEATURES (+21 more)

### Community 108 - "Console"
Cohesion: 0.17
Nodes (4): Console, Writer, Writer<'_, C>, print()

### Community 109 - "mmio/src/dma.rs"
Cohesion: 0.25
Nodes (6): check_range(), misaligned_panics(), offset_overflow_panics(), overrun_panics(), PAGE_ALIGN, ranges_inside_pass()

### Community 110 - "pci/src/lib.rs"
Cohesion: 0.08
Nodes (23): BASE_ADDRESS_0, BUS_CONFIG_SIZE, CAP_ID_VNDR, CAP_TTL, CAPABILITY_LIST, CLASS_REVISION, COMMAND, COMMAND_INTX_DISABLE (+15 more)

### Community 111 - "Google Tensor GS101 SoC"
Cohesion: 0.18
Nodes (12): Broadcom BCM4389 Wi-Fi/Bluetooth, cpif vendor modem driver, Exynos 5123 modem, Google vendor kernel (google-modules, kernel/gs), Google Developer Software License Agreement (vendor binaries), GS101 PCIe controller (absent in mainline), gs101-raven.dts, Google Tensor GS101 SoC (+4 more)

### Community 112 - "Lib: kcoresrclibrs"
Cohesion: 0.22
Nodes (8): Android memory-safety vulnerability metrics (Google, 2022-2025), CVE-2025-48530 (CrabbyAVIF near-miss), Memory Safe Languages in Android 13 (Google, Dec 2022), Eliminating Memory Safety Vulnerabilities at the Source (Google, Sep 2024), Rust in Android: move fast and fix things (Google, Nov 2025), GS101 (Google Tensor) GPU question, panfrost driver (Mali-G68/G78), Tyr (Rust Arm Mali CSF GPU driver)

### Community 113 - "Rust Ос Для Pixel 6 Pro: ACPM firmware interface"
Cohesion: 0.22
Nodes (10): Chromium ~70% memory-unsafety bugs, MSRC ~70% of CVEs (unverified), Rust for Linux: Security Impact of Rust in the Linux Kernel (ACSAC 2024), The jury is in: Monolithic OS design is flawed (Biggs, Lee, Heiser 2018), Tensor GS101 (Pixel 6 Pro SoC), OKL4 on Motorola Evoke QA4, seL4 microkernel, seL4: Formal Verification of an OS Kernel (SOSP 2009) (+2 more)

### Community 114 - "Papers Rfl Memsafety: Rust ashmem module Andro"
Cohesion: 0.20
Nodes (10): Asahi Linux alpha release (2022-03-18), Asahi Apple GPU driver (OpenGL/ES, Vulkan 1.3 Honeykrisp), Asahi leadership change: marcan resigns, 7-person group (2025-02), Asahi Linux, Asahi M3 support merged into installer (2026-09-06), Fedora Asahi Remix, m1n1 bootloader, Asahi Linux M1 bring-up order (m1n1, USB-PD serial, AIC, FB console) (+2 more)

### Community 115 - "pci/src/dt.rs"
Cohesion: 0.10
Nodes (17): be32(), cells(), Error, BadRanges, EcamTooSmall, NoEcam, HostBridge<'a>, PLAIN_DT (+9 more)

### Community 117 - "PciTransport<I>"
Cohesion: 0.11
Nodes (5): ack_interrupt(), Config, layout_is_read_from_the_capabilities(), PciTransport<I>, transitional_and_foreign_functions_are_refused()

### Community 118 - "Papers Rfl Memsafety: Rust DMA controversy Tor"
Cohesion: 0.31
Nodes (8): Device tree fixtures (fdt tests), gs101-raven-mainline.dtb (Pixel 6 Pro mainline DT), qemu-virt-gicv3.dtb, qemu-virt-gicv3-el2.dtb (virtualization=on, PSCI over SMC), qemu-virt-gicv3-smp4.dtb, fetch(), build-raven-dtb.sh script, try_fetch()

### Community 123 - "Transport"
Cohesion: 0.19
Nodes (4): each!, Transport, Mmio, Pci

### Community 124 - "Function<C>"
Cohesion: 0.24
Nodes (3): bars_are_sized_and_placed(), Capabilities, Function<C>

### Community 125 - "writes_reach_the_disk_and_read_back"
Cohesion: 0.40
Nodes (4): Blk, reads_whole_sectors(), wait(), writes_reach_the_disk_and_read_back()

### Community 126 - "Rust Ос Для Pixel 6 Pro: Windows Phone  Windows 1"
Cohesion: 0.25
Nodes (8): MapError, Conflict, ExecutableDevice, OutOfRange, OutOfTables, Unaligned, UserDevice, WritableAndExecutable

### Community 127 - "Architecture Platforms Ui: Android power profiles b"
Cohesion: 0.25
Nodes (8): Atmosphere: Practical Verified Kernels with Rust and Verus (SOSP 2025), The jury is in: Monolithic OS design is flawed (Biggs, Lee, Heiser 2018), The Performance of u-Kernel-Based Systems (L4Linux, SOSP 1997), OKL4 on Motorola Evoke, seL4 microkernel, seL4: Formal Verification of an OS Kernel (SOSP 2009), XNU hybrid kernel, Zircon (Fuchsia kernel)

### Community 128 - "Error"
Cohesion: 0.11
Nodes (17): Error, BadCapability, BadMagic, BadQueueSize, BadRequest, BadUsedId, ConfigUnstable, FeaturesRejected (+9 more)

### Community 129 - "CpuInterface"
Cohesion: 0.14
Nodes (3): CpuInterface, dispatch(), SysregCpuInterface

### Community 130 - "Error"
Cohesion: 0.12
Nodes (21): a_command_error_stops_the_driver(), cfgi_cd(), cfgi_ste(), Cmd, Context, detaching_cuts_the_stream_off(), Error, AlreadyMapped (+13 more)

### Community 131 - "mmio/src/mock.rs"
Cohesion: 0.13
Nodes (12): Access, Read16, Read32, Read64, Read8, Write16, Write32, Write64 (+4 more)

### Community 132 - "Readme: rusttoolchaintoml pinned"
Cohesion: 0.25
Nodes (8): Bootloader anti-rollback (May 2025), Android Verified Boot 2.0, avb_custom_key, Boot image header v4, Bootloader disables DECON hardware trigger, iOS vs Android security and power management, LK-based Pixel bootloader (ABL, slider-*), vendor_boot partition (DTB)

### Community 134 - "Phosh"
Cohesion: 0.33
Nodes (7): GNOME Calls, GTK3, phoc compositor, Phosh, Squeekboard (Rust OSK, unmaintained), Stevia OSK (phosh-osk-stevia), wlroots

### Community 135 - "Buffer"
Cohesion: 0.12
Nodes (6): Allocator, Direct, Mapped, Buffer, Direct, Mapped

### Community 138 - "Nura (formerly postmarketOS)"
Cohesion: 0.50
Nodes (4): Asahi Linux, Nura (formerly postmarketOS), Phosh / phoc, Squeekboard (Rust, unmaintained)

### Community 139 - "Plasma Mobile"
Cohesion: 0.33
Nodes (6): KWin, Maliit keyboard, ModemManager, plasma-dialer, Plasma Mobile, Spacebar (SMS)

### Community 140 - "test-qemu.sh"
Cohesion: 0.60
Nodes (5): check(), layout(), median(), session(), test-qemu.sh script

### Community 142 - "iOS-style GUI legal risk"
Cohesion: 0.40
Nodes (5): Apache-2.0 (AOSP userspace), Google v. Oracle (API fair use), iOS-style GUI legal risk, Samsung v. Apple (design patent D604,305), SF Pro font license

### Community 143 - "Sailfish OS"
Cohesion: 0.40
Nodes (5): Jolla, Jolla Phone 2025 (Sailfish OS 5), Jolla court-ordered restructuring (2023), MeeGo, Sailfish OS

### Community 145 - "virtio.rs"
Cohesion: 0.17
Nodes (10): Layout, Region, on_event(), bind(), Binding, Mmio, Pci, label() (+2 more)

### Community 147 - "tick.rs"
Cohesion: 0.20
Nodes (14): arm_first_tick(), frequency(), FREQUENCY, HZ, on_tick(), PERIOD, period(), probe() (+6 more)

### Community 149 - "Definition of 'primarily written in Rust'"
Cohesion: 0.50
Nodes (3): AginxOS (Linux + Rust userspace, Pixel 5), GitHub linguist language shares, Rust Binder (adjacent, Rust in Linux)

### Community 151 - "Lomiri (Ubuntu Touch shell)"
Cohesion: 0.50
Nodes (4): Lomiri (Ubuntu Touch shell), lomiri-ui-toolkit, Mir display server (Rust crates evdev-rs, wayland_rs), qtmir

### Community 152 - "Firefox OS (Mozilla)"
Cohesion: 0.50
Nodes (4): Boot to Gecko (B2G), Firefox OS (Mozilla), Firefox OS pivot to Connected Devices (Ari Jaaksi, 2015-12-09), Mozilla

### Community 153 - "console.rs"
Cohesion: 0.17
Nodes (9): Pl011, CONSOLE, EarlyConsole, Pl011, Samsung, install(), read_byte(), write_bytes() (+1 more)

### Community 155 - "ACPM firmware interface"
Cohesion: 0.67
Nodes (3): ACPM firmware interface, ACPM-TMU thermal driver, S2MPG10/S2MPG11 PMIC

### Community 156 - "2025 Maintainers Summit (LWN)"
Cohesion: 0.67
Nodes (3): Rust ashmem module (Android Common Kernel), 2025 Maintainers Summit (LWN), Minimum Rust toolchain (rustc 1.85.0, bindgen 0.71.1)

### Community 177 - "amba/src/lib.rs"
Cohesion: 0.27
Nodes (10): CELL_ID0, decodes_ids(), DESIGNER_ARM, expect(), fake_id(), id_word(), identify(), PERIPH_ID0 (+2 more)

### Community 178 - "enabled"
Cohesion: 0.25
Nodes (8): a_stream_reaches_only_what_its_context_maps(), dropping_the_driver_leaves_the_smmu_aborting(), enabled(), events_are_decoded_and_acknowledged(), reset_enables_with_every_stream_aborting(), streams_outside_the_table_and_stall_capable_smmus(), TestSmmu, unmapping_invalidates_cached_translations()

### Community 179 - "kernel/src/pci.rs"
Cohesion: 0.12
Nodes (9): HostBridge, Window, windows_hand_out_aligned_ranges(), claim_mmio(), bind_virtio(), probe(), Irq, Node (+1 more)

### Community 181 - "map_one"
Cohesion: 0.28
Nodes (9): decode_leaf(), entry_size(), FakeMemory, index(), is_leaf(), map(), map_one(), shift() (+1 more)

### Community 182 - "virtio/src/lib.rs"
Cohesion: 0.17
Nodes (10): ACKNOWLEDGE, CONFIG_RETRIES, DRIVER, DRIVER_OK, F_ACCESS_PLATFORM, FAILED, FEATURES_OK, INT_CONFIG (+2 more)

### Community 183 - "MmioRegion"
Cohesion: 0.20
Nodes (4): MmioRegion, MmioView, write16(), REGS

### Community 184 - "Address"
Cohesion: 0.43
Nodes (3): Address, addresses_follow_the_ecam_and_rid_layouts(), enumerate()

### Community 188 - "robustness.rs"
Cohesion: 0.43
Nodes (5): corrupted_inputs_do_not_panic(), exercise(), SEEDS, truncated_inputs_do_not_panic(), XorShift

### Community 189 - "Recommended learning resources"
Cohesion: 0.33
Nodes (6): Arm Architecture Reference Manual (DDI 0487), CS140e (Rust on AArch64 course), Recommended learning resources, MIT 6.1810 / xv6, Operating Systems: Three Easy Pieces, Writing an OS in Rust (phil-opp)

### Community 190 - "Edge"
Cohesion: 0.50
Nodes (4): Edge, Both, Falling, Rising

### Community 191 - "Bar"
Cohesion: 0.50
Nodes (4): BarKind, Io, Memory32, Memory64

### Community 197 - ".io"
Cohesion: 0.28
Nodes (6): distributor_init_sequence(), enable_sgi(), enable_virtual_timer_ppi(), find_redistributor(), redistributor_wakes_and_resets_ppis(), sleeping_redistributor()

### Community 201 - "new_root"
Cohesion: 0.43
Nodes (7): identity_map_uses_blocks_and_pages(), new_root(), one_gib_block_when_aligned(), remapping_identically_is_allowed_differently_is_a_conflict(), reports_table_exhaustion(), user_descriptor_encoding(), w_xor_x_and_device_rules()

### Community 206 - "plan_fixtures.rs"
Cohesion: 0.53
Nodes (4): Reservation, qemu_plan_excludes_kernel_and_dtb(), raven_no_map_regions_are_never_mapped(), reservations()

### Community 208 - "Trigger"
Cohesion: 0.40
Nodes (5): decode_specifier(), Trigger, Edge, Level, LOCAL

## Ambiguous Edges - Review These
- `Rust Android Binder` → `Pixel 6 Pro (raven)`  [AMBIGUOUS]
  docs/reports/Rust ОС для Pixel 6 Pro.md · relation: references
- `Maliit keyboard` → `Plasma Mobile`  [AMBIGUOUS]
  docs/research_notes/Rust ОС для Pixel 6 Pro/q12-14_architecture_platforms_ui.md · relation: conceptually_related_to
- `Apple v. Microsoft, 35 F.3d 1435 (9th Cir. 1994) - not opened` → `Google v. Oracle, No. 18-956 (SCOTUS, 2021-04-05)`  [AMBIGUOUS]
  docs/research_notes/Rust ОС для Pixel 6 Pro/q17-18_legal_licensing.md · relation: semantically_similar_to

## Knowledge Gaps
- **315 isolated node(s):** `Builder<N>`, `BadLayout`, `BadMagic`, `Truncated`, `BadRanges` (+310 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1240 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **67 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `scripts/test-qemu.sh (acceptance suite)` connect `K1: Exceptions, interrupt controller, timer` to `init/src/main.rs`, `K7: QEMU virtio devices (blk, gpu, input)`?**
  _High betweenness centrality (0.065) - this node is a cross-community bridge._
- **What connects `Builder<N>`, `BadLayout`, `BadMagic` to the rest of the system?**
  _315 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `GS101 Mainline Linux Support` be split into smaller, more focused modules?**
  _Cohesion score 0.05058717253839205 - nodes in this community are weakly interconnected._
- **Why does `IrqCell` connect `thread.rs` to `process.rs`, `GICv3 Driver Registers`, `Pixel Hardware And Camera Inventory`, `interrupts.rs`, `DT Node Navigation`, `sched.rs`, `tick.rs`, `iommu.rs`, `GIC CPU Interface Trait`, `rtc.rs`, `AddressSpace`, `wait.rs`, `input.rs`, `gpio.rs`, `Trigger`, `Cmdline: Cmdlinea`, `BootCell`, `Rust Os Projects: AginxOS Linux  Rust user`, `Qemu: qemush`?**
  _High betweenness centrality (0.058) - this node is a cross-community bridge._
- **Should `PhysRange` be split into smaller, more focused modules?**
  _Cohesion score 0.1064102564102564 - nodes in this community are weakly interconnected._

### Low-confidence Hints
_AMBIGUOUS edges — the extractor was unsure. Verify before acting on these._

- **What is the exact relationship between `Rust Android Binder` and `Pixel 6 Pro (raven)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **What is the exact relationship between `Maliit keyboard` and `Plasma Mobile`?**
  _Edge tagged AMBIGUOUS (relation: conceptually_related_to) - confidence is low._