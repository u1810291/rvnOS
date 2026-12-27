//! Device dependency graph.
//!
//! Replaces "probe in a fixed order and retry on failure" (Linux's deferred probe, which on
//! GS101 needs `deferred_probe_timeout=60` to avoid losing the console, Track 1 Q6-19) with an
//! explicit graph:
//! * [`dt::build`] derives devices and edges from the device tree: interrupt parents,
//!   clocks, resets, power domains, IOMMUs, GPIOs, supplies, pinctrl states, vendor phandles
//!   and the parent bus;
//! * [`Graph::run`] probes each device once, after all its suppliers, timing every probe
//!   against a budget; a failed supplier marks its dependents skipped instead of retrying;
//! * waves group devices with no path between them; they may probe in parallel once there
//!   is more than one CPU (K4). Track 2 §4.3 warns that parallel probe is not free, so the
//!   decision belongs to the measured per-node times this graph records.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod dt;
mod engine;

pub use engine::{Entry, Graph, NodeId, Outcome, ProbeError, RebindError, RemoveError, Summary};
