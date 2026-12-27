# Kernel stack guard pages (F3)

Roadmap item F3 (`../plans/reliability-and-energy-roadmap.md`, risk R3). A kernel thread that runs off the bottom of its
stack now takes a translation fault in an unmapped guard and ends in a classified report. Before, it
wrote over whatever lay below.

## Design

- **Why a separate range.** The kernel's linear map is built from 2 MiB and 1 GiB blocks, and
  `mm::paging` could only map. Removing one page of a block means splitting it. The roadmap's
  alternative was taken: stacks live in their own range of TTBR1, level-0 slot 256
  (`0xffff_8000_0000_0000`), away from the linear map at slot 0.
- **Slots.** Each stack has a 64 KiB slot aligned to 64 KiB. The 32 KiB stack (8 pages, as before) is
  mapped in the upper half; the lower half is unmapped. 4,096 slots at most. The frames are the
  allocator's own; only a second mapping is added and removed (`crates/kcore/src/mm/kstack.rs`).
- **Unmap.** `mm::paging::unmap_page` clears one page entry and refuses to touch a block. After
  it, a broadcast `tlbi vaae1is` runs and the slot is freed only then. The slot's page tables are
  kept (they are reused).
- **Serialisation.** Picking a slot and writing the tables happen under one lock; two CPUs that
  each found an empty table entry would otherwise each build a table and lose a mapping.
- **Reporting an overflow.** A fault in the guard happens with the stack pointer in the guard, and
  the exception handler's own first push would fault again, forever. The EL1 vector entries
  (`vectors.s`, kinds 4 to 7) therefore test the stack pointer first, without a scratch register:
  bit 47 set (stack region) and bit 15 clear (guard half of a slot) means overflow. That path
  switches to a per-CPU 32 KiB overflow stack (8 CPUs, 256 KiB of `.bss`) and reports. Entries from
  EL0 start on an empty stack and are not checked, so system calls pay nothing.
- **Rollback.** Boot argument `kstack=linear` puts stacks back in the linear map, contiguous and
  unguarded.

Report format (a real run, `stackcrash` boot argument, a kernel thread recursing without bound):

```
KERNEL STACK OVERFLOW on cpu 0: sp 0xffff800000017e20 is 480 bytes below the stack of slot 1 (stack 0xffff800000018000..0xffff800000020000, guard below it)
  data abort (EC 0x25, ISS 0x47)  ELR 0xffff000040259ff8  FAR 0xffff800000017e20  SPSR 0x80400345
  x29 0xffff800000018020  x30 0xffff0000402168e0  (x0 and x1 are not preserved)
```

ISS 0x47 is a level-3 translation fault on a write. The vector overwrites x0 and x1 to find the
overflow stack, so they are lost; the frame holds the overflowed stack pointer.

## Before and after (R3)

| | Result |
|---|---|
| `kstack=linear` (before), `stackcrash` | no report, no fault: the machine hangs and is killed by the 40 s timeout (exit 142) |
| guard pages (after), `stackcrash` | the report above, then power off (exit 0) |

## Verification

- `cargo test`: 190 passed (188 before, plus 2 for `unmap_page`).
- Full `scripts/test-qemu.sh`: exit 0, 27 PASS, 0 FAIL (25 before, plus the overflow row and the
  `kstack=linear` row). Selftest 44/44 in both modes. New selftest rows:
  - `kstack-guard`: the stack is mapped, the 8 pages below it are not, and a read there takes a
    translation fault.
  - `kstack-unmap`: after a thread exits, a read of its old stack faults on this CPU and on the CPU
    that ran it.
  - `kstack-churn`: 1,000 threads created and exited in batches of 50; free frames 31204 to 31204,
    live stacks 1 to 1, region page tables 4 to 4.
- Planted-bug controls (reverted; none is in the tree), 4 of 4 caught:
  - a guard page mapped by mistake: `kstack-guard` fails;
  - no TLB invalidation on unmap: `kstack-unmap` fails, 3 of 3 runs;
  - a slot never freed: `kstack-churn` fails (free frames 31204 to 31172, page tables 4 to 36);
  - the vector check skipped: no "KERNEL STACK OVERFLOW" report. The stack pointer slides down
    through the guard one nested exception frame at a time (288 bytes each, so about 110 frames
    for a 32 KiB guard), and a plain "unhandled exception" report appears. That the frames reached
    and overwrote the neighbouring stack is inferred from that arithmetic; I did not inspect the
    neighbour's memory. This is the corruption F3 prevents.
- Two mistakes of mine in that testing, found and fixed: the first TLB control probed a stack page
  the thread never touched, so no CPU had cached it; and `kstack-unmap` raced with the scheduler,
  which forgets a thread before the CPU that ran it releases the stack. The full suite caught that
  race once in five boots; the row now waits for the unmap to finish. After the fix the good code
  passed 6 of 6 runs and the no-flush plant failed 3 of 3.

## Cost (QEMU TCG, 4 CPUs, 5 interleaved pairs, medians; the phone is not measured)

| | guarded | `kstack=linear` |
|---|---|---|
| context switch (`sched-switch`) | 1174 ns | 1245 ns |
| create, run and reap a thread | 70 us | 33 us |

The switch difference is inside the run-to-run spread (1173 to 1703 ns guarded, 1172 to 1668 ns
linear). Creating a thread costs about 37 us more: it maps 8 pages and, on exit, unmaps them with a
broadcast TLB invalidation. Memory: 4 page-table frames (16 KiB) for the region once it is in use,
growing by about one table per 32 live stacks (observed: 36 tables for about 1,050 leaked slots).

## Limits

- Stacks are only guarded for threads made by `thread::create` (every scheduler thread, including
  those of user processes). The boot stacks of each CPU and the adopted boot contexts are still
  plain linear-map memory.
- A single frame larger than the 32 KiB guard could jump over it. Nothing allocates that on the
  stack today; it is not checked.
- The check runs at EL1 exception entry. An overflow ends in the report only when it takes an
  exception while the stack pointer is inside the guard, which is how a push into it behaves.
- The report loses x0 and x1, and a second overflow on the same CPU while reporting would reuse
  its overflow stack.
- Not tested on the phone: the effect of 8 separate 4 KiB TLB entries per stack instead of one
  2 MiB block, and the real cores' behaviour for the broadcast invalidation. QEMU's TLB model is
  not the hardware's.
