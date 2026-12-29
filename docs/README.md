# Documentation

One folder per kind of document. If two folders seem to fit, use the question in the second column.

| Folder | Question it answers |
|---|---|
| [`design/`](design/) | How does the kernel work, and why? |
| [`plans/`](plans/) | What will be done, in what order, and what is done already? |
| [`guides/`](guides/) | How do I do a task, step by step? |
| [`testing/`](testing/) | What is tested or measured, and what were the results? |
| [`research/`](research/) | What was studied before deciding? Records of their date, not updated. |

## design

- [`kernel-architecture.md`](design/kernel-architecture.md): the whole kernel. Start here.
- [`virtio-driver-rebind.md`](design/virtio-driver-rebind.md): removing and rebinding virtio drivers (step D2.7)
- [`fatal-faults.md`](design/fatal-faults.md): fatal-fault policy, report and event ring (F1)
- [`tickless-idle.md`](design/tickless-idle.md): no scheduling tick on an idle CPU (F2)
- [`kernel-stack-guards.md`](design/kernel-stack-guards.md): guard pages under kernel stacks (F3)
- [`soft-watchdog.md`](design/soft-watchdog.md): detecting hangs and deadlocks (F4)
- [`overflow-and-allocation-failure.md`](design/overflow-and-allocation-failure.md): integer overflow and out-of-memory policy (F5)
- [`typed-errors.md`](design/typed-errors.md): error enums and errno mapping (F6, F7)
- [`filesystem.md`](design/filesystem.md): reading files from an ext2 disk (P1)
- [`processes-from-disk.md`](design/processes-from-disk.md): programs from disk, `wait`, `exec`, `fork` (P2)
- [`threads-pipes-signals.md`](design/threads-pipes-signals.md): threads, futexes, pipes, signals (P3)
- [`users-and-permissions.md`](design/users-and-permissions.md): users, file permissions, limits per user (P4)

## plans

- [`progress.md`](plans/progress.md): what is done, what is left, how to continue. **Start here to pick up the work.**
- [`kernel-and-pixel-roadmap.md`](plans/kernel-and-pixel-roadmap.md): kernel milestones and the Pixel 6 Pro track
- [`driver-and-linux-parity-plan.md`](plans/driver-and-linux-parity-plan.md): driver framework, files, processes, networking
- [`reliability-and-energy-roadmap.md`](plans/reliability-and-energy-roadmap.md): reliability and energy proposals, including tasks F1 to F5

## guides

- [`writing-a-driver.md`](guides/writing-a-driver.md): rules, recipe and checklist for a driver
- [`pixel-first-boot.md`](guides/pixel-first-boot.md): first boot on the phone, in full
- [`pixel-install-and-rollback.md`](guides/pixel-install-and-rollback.md): the short version, with rollback

## testing

- [`test-plan.md`](testing/test-plan.md): test scenarios and their IDs
- [`verification-record.md`](testing/verification-record.md): results of the first scenarios from that plan
- [`benchmarks.md`](testing/benchmarks.md): comparison with Linux, and how to run it

## research

- [`driver-framework-gap-analysis.md`](research/driver-framework-gap-analysis.md): our driver model against Linux's
- [`reliability-and-energy-analysis.md`](research/reliability-and-energy-analysis.md): risks R1 to R15 and techniques compared
- [`algorithm-and-performance-audit.md`](research/algorithm-and-performance-audit.md): complexity and performance of the
  whole kernel at `81dfdac`, ranked findings and a proposed order of work
- `prompts/`, `notes/`, `reports/`: the brief, working notes and final report (in Russian) of
  track 1 (platform survey) and track 2 (boot chain and drivers)

## Step and task IDs

| ID | Meaning | Defined in |
|---|---|---|
| K0, K1, … | Kernel milestones | `plans/kernel-and-pixel-roadmap.md` |
| V*n*, E*n* | Milestones and experiments on the phone | `plans/kernel-and-pixel-roadmap.md` |
| F1 to F7 | Reliability tasks, all finished | `plans/reliability-and-energy-roadmap.md`, `design/typed-errors.md` |
| D1 to D3 | Driver framework steps | `plans/driver-and-linux-parity-plan.md` |
| P1 to P6 | Linux-parity steps (files, processes, threads, users, network, Pixel drivers) | `plans/driver-and-linux-parity-plan.md` |
| R1 to R15 | Risks | `research/reliability-and-energy-analysis.md` |

The research documents also use some of these letters for their own findings and sources; there the
meaning is local to the document.

## Adding a document

Use a lowercase, hyphenated name that says what the document is about without its folder. Add it to
this list.
