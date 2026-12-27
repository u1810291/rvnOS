# RESEARCH TRACK 2: Faster Boot System and Independently Engineered Device Drivers

This track extends `track-1-platform-survey-prompt.md`. Sections 2–6 and 9–10 of the master prompt (no invention, source tiers, citation protocol, methodology, evidence classes A–H, output quality, research-only execution) apply here unchanged. The final report is written in Russian; working notes may be in English, as in track 1.

Track 1 results that this track builds on and must not re-derive: `docs/research/reports/track-1-platform-survey.md`, especially §3.1 (mainline support), §3.3–3.4 (GPU, modem), §3.5–3.6 (UART, boot chain), §5.1 (kernel architectures), §7 (roadmap).

## Scope corrections agreed before execution (2026-12-20)

1. **Replaceable boot stages.** Boot ROM and the signed bootloader chain are controlled by Google. Unless evidence shows otherwise, the replaceable path starts at the kernel payload loaded by ABL (`boot.img` / `vendor_boot.img`). Boot-time targets apply to kernel entry → interactive UI; earlier stages are measured as a fixed baseline, not as optimization targets.
2. **Camera readiness** is kept as a stock-Android baseline metric only. It is not a target for the custom OS until a camera path is established.
3. **Physical device.** The researcher owns a Pixel 6 Pro. This phase is still research-only (master §10): no changes to the device. On-device baselines and experiments are written as procedures for the owner to run, with exact commands and expected outputs.
4. **Like-for-like comparisons.** Any comparison with Google's stack must state the functional scope of both sides (e.g. "time to first frame on panel" vs. "time to Android lock screen with all services"). A minimal OS reaching a framebuffer earlier than full Android is not evidence of superior engineering.
5. **No measured numbers are invented.** Where no published measurement exists for Pixel 6 Pro, the report states this and specifies the measurement procedure instead.

---

## Original brief (verbatim)

### 1. Design an optimized boot system

Research the complete boot process of the Google Pixel 6 Pro, powered by Google's Tensor GS101 platform, including the relevant boot ROM, bootloader stages, verified boot, kernel loading, device-tree handling, hardware initialization, and userspace startup.

Verify which stages are documented publicly and which require authorized hardware or software analysis. Do not invent undocumented implementation details.

Investigate whether we can build an independent boot architecture that:

- Minimizes unnecessary initialization and repeated work.
- Initializes independent hardware components in parallel when dependencies and hardware safety permit.
- Defers nonessential devices and services until they are needed.
- Reduces kernel and userspace startup overhead.
- Uses efficient memory management, caching, asynchronous initialization, and dependency-aware scheduling where appropriate.
- Preserves secure boot principles, integrity verification, recovery capability, and protection against unauthorized firmware.
- Supports reliable boot failure detection, diagnostics, and recovery rather than sacrificing stability for startup speed.

Compare our design with the existing boot process using measurable milestones: time to kernel entry, time to userspace, time to interactive UI, time to camera readiness, memory consumption, energy use, and reliability across repeated cold and warm boots.

Distinguish between the boot stages we can independently implement and those that remain controlled by the device's existing boot chain or hardware security mechanisms. Do not assume that replacing Android automatically means we can replace the bootloader.

### 2. Build independently engineered drivers for each supported device

Research the hardware components of the Pixel 6 Pro individually and determine how an independently implemented operating system could communicate with each one.

Create a hardware inventory covering, at minimum:

- CPU cores, interrupt controller, timers, and power management.
- RAM, memory controller, and memory-mapped I/O.
- Storage and storage controllers.
- Display controller, panel, and graphics acceleration.
- Touchscreen and input devices.
- Cameras, image signal processor (ISP), sensors, and autofocus systems.
- Wi-Fi, Bluetooth, cellular modem, and GNSS.
- Audio codec, microphones, speakers, and audio routing.
- USB, charging, battery monitoring, and thermal management.
- Security hardware, cryptographic accelerators, and device-specific peripherals.

For every component, identify the exact hardware block or chip where possible, its bus or interconnect, register documentation, initialization requirements, interrupt behavior, DMA requirements, firmware dependencies, and available open-source driver implementations. Cite primary sources or verifiable technical documentation for each conclusion.

**Investigate the real camera communication architecture rather than assuming it uses PCIe.** Determine whether each relevant component communicates through MIPI CSI-2, MIPI D-PHY/C-PHY, I²C, SPI, PCIe, USB, a proprietary interconnect, or another interface. Explain the separate roles of the camera sensor, sensor-control bus, CSI receiver, ISP, DMA, memory buffers, and camera userspace interface where applicable. Verify which interfaces are actually present on the Pixel 6 Pro.

For every device, classify the implementation options:

1. A driver that can be written from public specifications.
2. A driver that can be adapted from compatible open-source code under its license.
3. A driver that requires further authorized hardware investigation.
4. A component that depends on proprietary firmware or undocumented interfaces.
5. A component that cannot currently be supported with the available evidence.

Do not claim that a driver can be implemented independently until the required interface, documentation, and initialization sequence have been established.

### 3. Determine where we can outperform Google's implementation

For each subsystem, investigate whether a custom implementation can realistically improve upon Google's existing implementation.

Examine potential improvements in:

- Startup and initialization latency.
- Interrupt handling and scheduling overhead.
- Memory copies, buffer management, and DMA efficiency.
- Camera capture latency and frame-processing overhead.
- Display responsiveness and frame timing.
- Power consumption and thermal behavior.
- Memory footprint and background-service overhead.
- Fault isolation, driver safety, and recovery behavior.

Separate improvements attributable to our kernel architecture from those limited by hardware capabilities, proprietary firmware, vendor interfaces, or the quality of the available documentation.

Do not equate fewer lines of code, a smaller kernel, or a successful boot with superior performance. Define benchmarks before implementing optimizations, compare against a documented baseline, and report regressions as well as improvements.

### 4. Research a modern Rust driver architecture

Evaluate a modular Rust-based design with clear boundaries between the kernel, hardware abstraction layer, device drivers, firmware interfaces, and userspace services.

Investigate:

- Memory-safe driver interfaces and ownership of DMA buffers.
- Safe handling of MMIO registers, interrupts, and concurrent device access.
- Driver isolation and recovery from failures.
- Asynchronous initialization and explicit dependency graphs.
- Power-management coordination and runtime device suspension.
- Stable internal interfaces that allow drivers to be tested independently.
- Unit tests, hardware emulation, integration tests, and physical-device validation.

Compare monolithic-kernel, microkernel, and hybrid approaches using documented trade-offs. Recommend an architecture based on our actual hardware-access constraints, performance goals, implementation effort, and safety requirements, rather than choosing one based on ideology.

### 5. Use REA for evidence-driven hardware and software investigation

Use https://github.com/morluto/rea as a potential investigation tool after reviewing its current documentation, license, capabilities, limitations, and responsible-use requirements.

Determine which specific questions REA can answer about software behavior, binaries, firmware, or runtime interactions, and which require different tools, public documentation, schematics, kernel sources, hardware debugging, or direct measurements.

Use only software and devices we own or are authorized to examine. Treat REA output as evidence to interpret, not as proof that an undocumented interface is fully understood. Record the provenance of observations and distinguish measured facts from hypotheses.

Do not copy proprietary implementation code, firmware, keys, certificates, branding, or protected assets into our independent implementation. Check applicable licenses before adapting open-source drivers. Flag specific legal uncertainties for review without treating every form of reverse engineering as automatically prohibited.

### 6. Produce an actionable engineering plan

Deliver the following:

1. A sourced explanation of the Pixel 6 Pro boot architecture and the parts we can realistically replace.
2. A proposed boot architecture with a diagram, dependency graph, and staged initialization plan.
3. A hardware and driver compatibility matrix for every subsystem listed above.
4. A comparison of available open-source drivers, their licenses, maturity, and hardware compatibility.
5. A performance benchmark plan with baseline measurements, target metrics, test conditions, and acceptance criteria.
6. A risk register covering undocumented hardware, firmware dependencies, boot failure, data loss, security, and legal or licensing questions.
7. A staged implementation roadmap, starting with an emulated Rust kernel and progressing toward physical hardware only when the prerequisites are established.
8. A list of experiments that can validate or falsify our main assumptions quickly.

Start with a working prototype in QEMU where possible. Then investigate the minimum hardware support needed to boot on the target device. Do not begin by attempting to replace every driver simultaneously.

For each milestone, state the required evidence, expected output, success criteria, and fallback plan. Cite sources for factual claims, mark unknowns explicitly, and never fabricate benchmarks, hardware interfaces, or compatibility results.

**Final objective:** develop an independently engineered mobile operating system with a fast, secure boot path and a maintainable set of device drivers. Pursue performance beyond Google's implementation where measurements support it, while being honest about hardware limitations and dependencies that we cannot yet replace.
