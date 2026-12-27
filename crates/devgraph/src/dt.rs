//! Building the graph from a device tree.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use fdt::{Fdt, Node};

use crate::engine::{Graph, NodeId};

/// What the graph needs to know about a driver.
#[derive(Debug, Clone, Copy)]
pub struct DriverMatch<'s> {
    pub compatible: &'s [&'s str],
    /// Supplier properties the driver can probe without (ordering hints that may be relaxed
    /// to break a cycle). Everything else is required.
    pub optional: &'s [&'s str],
}

/// A DT node bound to a driver (an index into the caller's driver table).
#[derive(Debug, Clone, Copy)]
pub struct Binding<'a> {
    pub node: Node<'a>,
    pub driver: usize,
}

/// A dependency on a device no driver claims. The kernel leaves such suppliers as firmware
/// configured them (on GS101 today: clock controllers, pin controllers, regulators).
#[derive(Debug, Clone, Copy)]
pub struct Unmanaged<'a> {
    pub consumer: NodeId,
    pub supplier: Node<'a>,
    pub property: &'a str,
}

#[derive(Clone)]
pub struct DtGraph<'a> {
    pub graph: Graph<Binding<'a>>,
    pub unmanaged: Vec<Unmanaged<'a>>,
}

/// The device a supplier reference denotes: the node itself or its nearest ancestor with a
/// `compatible` (pinctrl references point at pin-state sub-nodes). The root is not a device.
fn device_of(node: Node<'_>) -> Option<Node<'_>> {
    let mut n = Some(node);
    while let Some(x) = n {
        if x.depth() == 0 {
            return None;
        }
        if x.property("compatible").is_some() {
            return Some(x);
        }
        n = x.parent();
    }
    None
}

fn is_within(node: Node<'_>, ancestor: Node<'_>) -> bool {
    let mut n = Some(node);
    while let Some(x) = n {
        if x.offset() == ancestor.offset() {
            return true;
        }
        if x.depth() <= ancestor.depth() {
            return false;
        }
        n = x.parent();
    }
    false
}

/// Binds every available node whose most specific matching `compatible` appears in
/// `drivers[i]` (first match wins, in the node's own compatible order), then adds an edge for
/// every supplier reference and for the nearest bound ancestor (the parent bus).
pub fn build<'a>(fdt: &Fdt<'a>, drivers: &[DriverMatch<'_>]) -> DtGraph<'a> {
    let mut phandles = BTreeMap::new();
    for n in fdt.nodes() {
        if let Some(p) = n
            .prop_u32("phandle")
            .or_else(|| n.prop_u32("linux,phandle"))
        {
            phandles.insert(p, n);
        }
    }
    let resolve = |p: u32| phandles.get(&p).copied();

    let mut graph = Graph::new();
    let mut by_offset = BTreeMap::new();
    for node in fdt.nodes().filter(|n| n.is_available()) {
        let driver = node
            .prop_strings("compatible")
            .find_map(|c| drivers.iter().position(|d| d.compatible.contains(&c)));
        if let Some(driver) = driver {
            by_offset.insert(node.offset(), graph.add(Binding { node, driver }));
        }
    }

    let mut edges = Vec::new(); // (consumer, supplier, optional)
    let mut unmanaged: Vec<Unmanaged<'a>> = Vec::new();
    for (id, entry) in graph.entries().iter().enumerate() {
        let node = entry.payload.node;
        let optional = drivers[entry.payload.driver].optional;
        let mut up = node.parent();
        while let Some(p) = up {
            if let Some(&s) = by_offset.get(&p.offset()) {
                edges.push((id, s, false));
                break;
            }
            up = p.parent();
        }
        node.for_each_supplier(&resolve, &mut |property, supplier| {
            let Some(dev) = device_of(supplier) else {
                return;
            };
            if is_within(dev, node) {
                return;
            }
            match by_offset.get(&dev.offset()) {
                Some(&s) => edges.push((id, s, optional.contains(&property))),
                None => {
                    let known = unmanaged
                        .iter()
                        .any(|u| u.consumer == id && u.supplier.offset() == dev.offset());
                    if !known {
                        unmanaged.push(Unmanaged {
                            consumer: id,
                            supplier: dev,
                            property,
                        });
                    }
                }
            }
        });
    }
    for &(consumer, supplier, optional) in &edges {
        if !optional {
            graph.depend(consumer, supplier);
        }
    }
    for (consumer, supplier, optional) in edges {
        if optional {
            graph.depend_optional(consumer, supplier);
        }
    }
    graph.compute_waves();
    DtGraph { graph, unmanaged }
}
