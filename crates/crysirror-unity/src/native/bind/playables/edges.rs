// SPDX-License-Identifier: MPL-2.0
use super::*;
use std::collections::HashSet;

// Bound guest-controlled port allocations, including sparse connections.
const MAX_PORTS: i32 = 65536;

impl Tables {
    fn drop_node(&mut self, id: isize) {
        if let Some(node) = self.playables.remove(&id) {
            for index in 0..node.inputs.len() {
                self.ports.remove(&(id, index));
            }
            if node.kind == Some(super::super::animation::ACP) {
                super::super::animation::release_controller_node(id);
            }
        }
    }

    pub(super) fn drop_graph(&mut self, graph: isize) {
        if let Some(g) = self.graphs.remove(&graph) {
            for (o, _) in g.outputs {
                self.outputs.remove(&o);
            }
            for node in g.playables {
                self.drop_node(node);
            }
            self.owned.retain(|_, v| *v != graph);
        }
    }

    pub(super) fn connect(
        &mut self,
        graph: isize,
        src: isize,
        port: i32,
        dst: isize,
        input: i32,
    ) -> bool {
        if src == dst || !(0..MAX_PORTS).contains(&port) || !(0..MAX_PORTS).contains(&input) {
            return false;
        }
        let (port, input) = (port as usize, input as usize);
        let (Some(s), Some(d)) = (self.playables.get(&src), self.playables.get(&dst)) else {
            return false;
        };
        if s.graph != graph
            || d.graph != graph
            || s.outputs.get(port).is_some_and(|&x| x != 0)
            || d.inputs.get(input).is_some_and(|x| x.0 != 0)
        {
            return false;
        }
        let s = self.playables.get_mut(&src).unwrap();
        if s.outputs.len() <= port {
            s.outputs.resize(port + 1, 0)
        }
        s.outputs[port] = dst;
        let d = self.playables.get_mut(&dst).unwrap();
        if d.inputs.len() <= input {
            d.inputs.resize(input + 1, (0, 0.))
        }
        d.inputs[input].0 = src;
        self.ports.insert((dst, input), port);
        true
    }

    pub(super) fn disconnect(&mut self, dst: isize, index: usize) {
        let Some(port) = self.ports.remove(&(dst, index)) else {
            return;
        };
        let Some(input) = self
            .playables
            .get_mut(&dst)
            .and_then(|p| p.inputs.get_mut(index))
        else {
            return;
        };
        let src = std::mem::take(&mut input.0);
        if let Some(out) = self
            .playables
            .get_mut(&src)
            .and_then(|p| p.outputs.get_mut(port))
        {
            *out = 0
        }
    }

    pub(super) fn resize_ports(&mut self, id: isize, n: i32, inputs: bool) -> R<()> {
        if !(0..=MAX_PORTS).contains(&n) {
            return Err(host("playable port count outside supported range"));
        }
        let n = n as usize;
        let p = self.playables.get(&id).ok_or_else(|| kinds::invalid(id))?;
        if inputs {
            for i in n..p.inputs.len() {
                self.disconnect(id, i)
            }
            self.playables
                .get_mut(&id)
                .unwrap()
                .inputs
                .resize(n, (0, 0.));
        } else {
            if n < p.outputs.len() {
                let removed: Vec<_> = self
                    .ports
                    .iter()
                    .filter_map(|(&(d, i), &port)| {
                        (port >= n && self.playables[&d].inputs[i].0 == id).then_some((d, i))
                    })
                    .collect();
                for (d, i) in removed {
                    self.disconnect(d, i)
                }
            }
            self.playables.get_mut(&id).unwrap().outputs.resize(n, 0);
        }
        Ok(())
    }

    pub(super) fn remove_nodes(&mut self, g: isize, root: isize, recursive: bool) -> R<()> {
        let mut removed = HashSet::new();
        let mut todo = vec![root];
        while let Some(h) = todo.pop() {
            if !removed.insert(h) {
                continue;
            }
            let p = self
                .playables
                .get(&h)
                .filter(|p| p.graph == g)
                .ok_or_else(|| host("invalid playable or graph mismatch"))?;
            if recursive {
                todo.extend(p.inputs.iter().map(|x| x.0).filter(|&id| id != 0))
            }
        }
        let graph = self
            .graphs
            .get_mut(&g)
            .ok_or_else(|| host("invalid PlayableGraph"))?;
        graph.playables.retain(|id| !removed.contains(id));
        for (o, _) in &graph.outputs {
            if let Some(out) = self.outputs.get_mut(o)
                && removed.contains(&out.source)
            {
                out.source = 0
            }
        }
        let edges: Vec<_> = self
            .ports
            .keys()
            .copied()
            .filter(|&(d, i)| {
                removed.contains(&d) || removed.contains(&self.playables[&d].inputs[i].0)
            })
            .collect();
        for (d, i) in edges {
            self.disconnect(d, i)
        }
        for id in removed {
            self.drop_node(id);
        }
        Ok(())
    }
}

#[test]
fn parallel_ports_and_graph_lifetimes() {
    let mut t = Tables::default();
    t.graphs.insert(11, Graph::default());
    t.graphs.insert(12, Graph::default());
    let src = add_node(&mut t, 11).unwrap();
    let dst = add_node(&mut t, 11).unwrap();
    let foreign = add_node(&mut t, 12).unwrap();
    assert!(!t.connect(11, src, 0, foreign, 0));
    assert!(!t.connect(11, src, MAX_PORTS, dst, 0));
    assert!(t.resize_ports(src, -1, false).is_err());
    assert!(t.playables[&src].outputs.is_empty());
    assert!(t.connect(11, src, 0, dst, 1));
    assert!(t.connect(11, src, 1, dst, 0));
    t.resize_ports(src, 1, false).unwrap();
    assert_eq!(t.playables[&dst].inputs[0].0, 0);
    assert_eq!(t.playables[&dst].inputs[1].0, src);
    assert!(!t.connect(11, src, 0, dst, 0));
    assert!(t.remove_nodes(12, dst, true).is_err());
    t.remove_nodes(11, dst, true).unwrap();
    assert!(t.ports.is_empty());
    assert!(t.graphs[&11].playables.is_empty());
    assert!(t.playables.contains_key(&foreign));
    t.drop_graph(12);
    assert!(t.playables.is_empty());
}
