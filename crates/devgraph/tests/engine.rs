use devgraph::{Graph, Outcome, ProbeError, RebindError, RemoveError};
use std::cell::Cell;

fn clock() -> impl Fn() -> u64 {
    let t = Cell::new(0);
    move || {
        t.set(t.get() + 10);
        t.get()
    }
}

#[test]
fn diamond_probes_in_dependency_order_with_waves() {
    // gic <- {timer, gpio} <- keys
    let mut g = Graph::new();
    let [keys, gpio, timer, gic] = ["keys", "gpio", "timer", "gic"].map(|n| g.add(n));
    g.depend(keys, gpio);
    g.depend(keys, timer);
    g.depend(gpio, gic);
    g.depend(timer, gic);
    let mut order = Vec::new();
    let s = g.run(1000, clock(), |_, name, _| {
        order.push(*name);
        Ok(())
    });
    assert_eq!(order, ["gic", "gpio", "timer", "keys"]);
    assert_eq!(s.waves, 3);
    assert_eq!(g.entries()[keys].wave, Some(2));
    assert!(s.healthy() && s.bound == 4);
}

#[test]
fn failure_skips_only_dependents() {
    let mut g = Graph::new();
    let gic = g.add("gic");
    let gpio = g.add("gpio");
    let keys = g.add("keys");
    let rtc = g.add("rtc");
    g.depend(gpio, gic);
    g.depend(keys, gpio);
    g.depend(rtc, gic);
    let s = g.run(1000, clock(), |_, name, _| {
        if *name == "gpio" {
            Err(ProbeError::TimedOut)
        } else {
            Ok(())
        }
    });
    assert_eq!(g.entries()[gpio].outcome, Outcome::TimedOut);
    assert_eq!(
        g.entries()[keys].outcome,
        Outcome::Skipped { blocked_by: gpio }
    );
    assert_eq!(
        g.entries()[rtc].outcome,
        Outcome::Bound,
        "independent branch unaffected"
    );
    assert_eq!((s.timed_out, s.skipped, s.bound), (1, 1, 2));
    assert!(!s.healthy());
}

#[test]
fn absent_devices_block_dependents_but_are_healthy() {
    let mut g = Graph::new();
    let slot = g.add("virtio");
    let user = g.add("user");
    g.depend(user, slot);
    let s = g.run(1000, clock(), |_, n, _| {
        if *n == "virtio" {
            Err(ProbeError::Absent)
        } else {
            Ok(())
        }
    });
    assert_eq!(
        g.entries()[user].outcome,
        Outcome::Skipped { blocked_by: slot }
    );
    assert_eq!(s.absent, 1);
}

#[test]
fn cycles_are_reported_not_probed() {
    let mut g = Graph::new();
    let a = g.add("a");
    let b = g.add("b");
    let c = g.add("c");
    let free = g.add("free");
    g.depend(a, b);
    g.depend(b, a);
    g.depend(c, a);
    let mut probed = Vec::new();
    let s = g.run(1000, clock(), |_, n, _| {
        probed.push(*n);
        Ok(())
    });
    assert_eq!(probed, ["free"]);
    assert_eq!(
        [a, b, c].map(|i| g.entries()[i].outcome),
        [Outcome::Cycle; 3]
    );
    assert_eq!(g.entries()[free].outcome, Outcome::Bound);
    assert_eq!(s.cycle, 3);
}

#[test]
fn early_nodes_satisfy_dependents_and_are_not_probed() {
    let mut g = Graph::new();
    let console = g.add("console");
    let user = g.add("user");
    g.depend(user, console);
    g.mark_early(console);
    let mut probed = Vec::new();
    g.run(1000, clock(), |_, n, _| {
        probed.push(*n);
        Ok(())
    });
    assert_eq!(probed, ["user"]);
}

#[test]
fn budget_overrun_is_recorded() {
    let mut g = Graph::new();
    let slow = g.add("slow");
    let t = Cell::new(0u64);
    let s = g.run(
        50,
        || t.get(),
        |_, _, deadline| {
            assert_eq!(deadline, 50);
            t.set(80); // the probe took 80 > 50 ticks
            Ok(())
        },
    );
    assert!(g.entries()[slow].over_budget);
    assert_eq!(s.over_budget, 1);
}

#[test]
fn self_and_duplicate_edges_are_ignored() {
    let mut g = Graph::new();
    let a = g.add(());
    let b = g.add(());
    g.depend(a, a);
    g.depend(a, b);
    g.depend(a, b);
    assert_eq!(g.entries()[a].deps, [b]);
}

#[test]
fn optional_edge_on_a_cycle_is_relaxed() {
    // cmu -(optional)-> sysreg -> cmu, and usi -> {cmu, sysreg}
    let mut g = Graph::new();
    let cmu = g.add("cmu");
    let sysreg = g.add("sysreg");
    let usi = g.add("usi");
    g.depend_optional(cmu, sysreg);
    g.depend(sysreg, cmu);
    g.depend(usi, cmu);
    g.depend(usi, sysreg);
    let mut order = Vec::new();
    let s = g.run(1000, clock(), |_, n, _| {
        order.push(*n);
        Ok(())
    });
    assert_eq!(order, ["cmu", "sysreg", "usi"]);
    assert_eq!(g.entries()[cmu].relaxed, [sysreg]);
    assert_eq!((s.cycle, s.relaxed), (0, 1));
}

#[test]
fn optional_edges_order_but_never_block() {
    let mut g = Graph::new();
    let a = g.add("a");
    let b = g.add("b");
    g.depend_optional(b, a);
    let mut order = Vec::new();
    g.run(1000, clock(), |_, n, _| {
        order.push(*n);
        if *n == "a" {
            Err(ProbeError::Failed("x"))
        } else {
            Ok(())
        }
    });
    assert_eq!(order, ["a", "b"]);
    assert_eq!(g.entries()[b].outcome, Outcome::Bound);
}

#[test]
fn a_supplier_is_removed_after_and_rebound_before_its_consumer() {
    let mut g = Graph::new();
    let [gpio, keys] = ["gpio", "keys"].map(|n| g.add(n));
    g.depend(keys, gpio);
    g.run(1000, clock(), |_, _, _| Ok(()));

    assert_eq!(g.check_remove(gpio), Err(RemoveError::InUse { by: keys }));
    assert_eq!(g.check_remove(keys), Ok(()));
    g.mark_removed(keys);
    assert_eq!(g.check_remove(keys), Err(RemoveError::NotBound), "twice");
    assert_eq!(g.check_remove(gpio), Ok(()));
    g.mark_removed(gpio);
    let s = g.summary();
    assert_eq!((s.bound, s.removed), (0, 2));
    assert!(s.healthy(), "a requested removal is not a failure");

    let blocked = Err(RebindError::SupplierNotReady { supplier: gpio });
    assert_eq!(g.check_rebind(keys), blocked);
    assert_eq!(g.check_rebind(gpio), Ok(()));
    g.record(gpio, 0, 10, 1000, Err(ProbeError::TimedOut));
    assert_eq!(g.check_rebind(keys), blocked, "a failed probe is not ready");
    assert_eq!(
        g.check_rebind(gpio),
        Ok(()),
        "a failed probe may be retried"
    );
    g.record(gpio, 0, 10, 1000, Ok(()));
    assert_eq!(g.check_rebind(gpio), Err(RebindError::AlreadyBound));
    assert_eq!(g.check_rebind(keys), Ok(()));
}

#[test]
fn an_optional_supplier_in_use_is_not_removed() {
    let mut g = Graph::new();
    let [clock_ctl, uart] = ["clock", "uart"].map(|n| g.add(n));
    g.depend_optional(uart, clock_ctl);
    g.run(1000, clock(), |_, _, _| Ok(()));
    assert_eq!(
        g.check_remove(clock_ctl),
        Err(RemoveError::InUse { by: uart })
    );
    g.mark_removed(uart);
    g.mark_removed(clock_ctl);
    assert_eq!(g.check_rebind(uart), Ok(()), "never required");
}

#[test]
fn early_and_cyclic_devices_have_no_lifecycle() {
    let mut g = Graph::new();
    let [console, a, b] = ["console", "a", "b"].map(|n| g.add(n));
    g.depend(a, b);
    g.depend(b, a);
    g.mark_early(console);
    g.run(1000, clock(), |_, _, _| Ok(()));
    assert_eq!(g.check_remove(console), Err(RemoveError::NotBound));
    assert_eq!(g.check_rebind(console), Err(RebindError::AlreadyBound));
    assert_eq!(g.check_rebind(a), Err(RebindError::NotProbeable));
}

#[test]
fn shutdown_stops_consumers_before_their_suppliers() {
    // gic <- {timer, gpio} <- keys, as in the diamond; probe order is gic, gpio, timer, keys.
    let mut g = Graph::new();
    let [keys, gpio, timer, gic] = ["keys", "gpio", "timer", "gic"].map(|n| g.add(n));
    g.depend(keys, gpio);
    g.depend(keys, timer);
    g.depend(gpio, gic);
    g.depend(timer, gic);
    g.run(1000, clock(), |_, _, _| Ok(()));
    let order = g.shutdown_order();
    assert_eq!(order, [keys, timer, gpio, gic]);
    let at = |n| order.iter().position(|&x| x == n).unwrap();
    for (consumer, supplier) in [(keys, gpio), (keys, timer), (gpio, gic), (timer, gic)] {
        assert!(at(consumer) < at(supplier));
    }
}

#[test]
fn shutdown_leaves_out_removed_failed_and_early_nodes() {
    let mut g = Graph::new();
    let console = g.add("console");
    let gic = g.add("gic");
    let rtc = g.add("rtc");
    let gpio = g.add("gpio");
    let bad = g.add("bad");
    let blocked = g.add("blocked");
    g.depend(rtc, gic);
    g.depend(gpio, gic);
    g.depend(blocked, bad);
    g.mark_early(console);
    g.run(1000, clock(), |_, name, _| {
        if *name == "bad" {
            Err(ProbeError::Failed("no"))
        } else {
            Ok(())
        }
    });
    g.mark_removed(rtc);
    let order = g.shutdown_order();
    assert_eq!(order, [gpio, gic]);
    assert!(Graph::<&str>::new().shutdown_order().is_empty());
}

#[test]
fn a_second_run_probes_only_added_nodes() {
    // A cycle and a relaxed optional edge, which the second run must leave as they were.
    let mut g = Graph::new();
    let [bus, a, b, cmu, sysreg] = ["bus", "a", "b", "cmu", "sysreg"].map(|n| g.add(n));
    g.depend(a, b);
    g.depend(b, a);
    g.depend_optional(cmu, sysreg);
    g.depend(sysreg, cmu);
    g.run(1000, clock(), |_, _, _| Ok(()));
    let before = g.entries().to_vec();

    let child = g.add("child");
    g.depend(child, bus);
    let stuck = g.add("stuck");
    g.depend(stuck, a);
    let mut probed = Vec::new();
    let s = g.run(1000, clock(), |_, n, _| {
        probed.push(*n);
        Ok(())
    });
    assert_eq!(probed, ["child"]);
    for (old, new) in before.iter().zip(g.entries()) {
        assert_eq!(
            (old.outcome, old.start, old.end, old.wave, &old.relaxed),
            (new.outcome, new.start, new.end, new.wave, &new.relaxed)
        );
    }
    assert_eq!(g.entries()[child].wave, Some(1));
    assert_eq!(g.entries()[stuck].outcome, Outcome::Cycle);
    assert_eq!((s.nodes, s.bound, s.cycle, s.relaxed), (7, 4, 3, 1));
}

#[test]
fn a_node_added_under_a_failed_supplier_is_skipped() {
    let mut g = Graph::new();
    let bus = g.add("bus");
    g.run(1000, clock(), |_, _, _| Err(ProbeError::TimedOut));
    let child = g.add("child");
    g.depend(child, bus);
    let s = g.run(1000, clock(), |_, _, _| panic!("nothing to probe"));
    assert_eq!(
        g.entries()[child].outcome,
        Outcome::Skipped { blocked_by: bus }
    );
    assert_eq!((s.timed_out, s.skipped, s.waves), (1, 1, 2));
}

#[test]
fn map_keeps_edges_and_outcomes() {
    let mut g = Graph::new();
    let [gic, gpio, keys] = [1, 2, 3].map(|n| g.add(n));
    g.depend(gpio, gic);
    g.depend_optional(keys, gpio);
    g.run(1000, clock(), |_, n, _| {
        if *n == 2 {
            Err(ProbeError::Failed("x"))
        } else {
            Ok(())
        }
    });
    let summary = g.summary();
    let before = g.entries().to_vec();
    let mapped = g.map(|n| format!("node {n}"));
    assert_eq!(mapped.summary(), summary);
    for (old, new) in before.iter().zip(mapped.entries()) {
        assert_eq!(new.payload, format!("node {}", old.payload));
        assert_eq!(
            (&old.deps, &old.optional, old.outcome, old.wave, old.start),
            (&new.deps, &new.optional, new.outcome, new.wave, new.start)
        );
    }
    assert_eq!(mapped.entries()[gpio].deps, [gic]);
    assert_eq!(mapped.entries()[keys].optional, [gpio]);
}
