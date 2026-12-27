//! How a function's blocks nest, for writing them as WebAssembly's structured control flow
//! (Ramsey, "Beyond Relooper"): dominator tree, loop headers, merge blocks. A loop with several
//! ways in cannot be nested: a switch is put before them, so that it has one, and the rest of the
//! function stays as it is.

use cranelift_codegen::ir::{Block, Function, InstructionData};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Node {
    /// the function's start: goes to the entry block
    Start,
    Block(Block),
    /// goes one of its ways by a number set on the way to it
    Switch,
}

/// A way from one node to another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    pub to: usize,
    /// the switches passed, each with the number of the way to take there
    pub sets: Vec<(usize, u32)>,
}

pub struct Shape {
    pub nodes: Vec<Node>,
    /// each node's ways out, in the order its block's last instruction names them (a switch's:
    /// in the order of its numbers)
    pub edges: Vec<Vec<Edge>>,
    /// the nodes in reverse postorder (the start first)
    pub order: Vec<usize>,
    pub rpo: Vec<usize>,
    /// the dominator tree: each node's children
    pub children: Vec<Vec<usize>>,
    /// reached by two or more forward edges, or from a switch or a `br_table`
    pub merge: Vec<bool>,
    /// the target of a backward edge
    pub header: Vec<bool>,
}

/// Where the last instruction of `b` can go, once per edge.
pub fn successors(f: &Function, b: Block) -> Vec<Block> {
    let last = f.layout.last_inst(b).expect("an empty block");
    f.dfg.insts[last].branch_destination(&f.dfg.jump_tables, &f.dfg.exception_tables).iter().map(|c| c.block(&f.dfg.value_lists)).collect()
}

pub fn shape(f: &Function) -> Shape {
    let entry = f.layout.entry_block().expect("a function without blocks");
    // the blocks that can be reached, without recursion: they can follow each other by the thousand
    let mut nodes = vec![Node::Start, Node::Block(entry)];
    let mut id = HashMap::from([(entry, 1)]);
    let mut stack = vec![entry];
    while let Some(b) = stack.pop() {
        for s in successors(f, b) {
            id.entry(s).or_insert_with(|| {
                nodes.push(Node::Block(s));
                stack.push(s);
                nodes.len() - 1
            });
        }
    }
    let way = |to| Edge { to, sets: Vec::new() };
    let mut edges: Vec<Vec<Edge>> = nodes
        .iter()
        .map(|n| match *n {
            Node::Block(b) => successors(f, b).iter().map(|s| way(id[s])).collect(),
            _ => vec![way(1)],
        })
        .collect();
    single_entries(&mut nodes, &mut edges);

    // postorder, without recursion
    let n = nodes.len();
    let mut post = Vec::with_capacity(n);
    let mut seen = vec![false; n];
    seen[0] = true;
    let mut stack = vec![(0, 0)];
    while let Some(&(v, k)) = stack.last() {
        if let Some(e) = edges[v].get(k) {
            stack.last_mut().expect("the node").1 += 1;
            if !seen[e.to] {
                seen[e.to] = true;
                stack.push((e.to, 0));
            }
        } else {
            post.push(v);
            stack.pop();
        }
    }
    let order: Vec<usize> = post.into_iter().rev().collect();
    let mut rpo = vec![usize::MAX; n];
    for (i, &v) in order.iter().enumerate() {
        rpo[v] = i;
    }
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); order.len()];
    for (i, &v) in order.iter().enumerate() {
        for e in &edges[v] {
            preds[rpo[e.to]].push(i);
        }
    }
    // immediate dominators (Cooper, Harvey, Kennedy), by reverse postorder number
    let mut idom = vec![usize::MAX; order.len()];
    idom[0] = 0;
    let mut changed = true;
    while changed {
        changed = false;
        for i in 1..order.len() {
            let mut new = usize::MAX;
            for &p in preds[i].iter().filter(|&&p| idom[p] != usize::MAX) {
                if new == usize::MAX {
                    new = p;
                    continue;
                }
                let (mut a, mut b) = (p, new);
                while a != b {
                    while a > b {
                        a = idom[a];
                    }
                    while b > a {
                        b = idom[b];
                    }
                }
                new = a;
            }
            if idom[i] != new {
                idom[i] = new;
                changed = true;
            }
        }
    }
    let dominates = |a: usize, mut b: usize| {
        while b > a {
            b = idom[b];
        }
        a == b
    };
    let mut children = vec![Vec::new(); n];
    for i in 1..order.len() {
        children[order[idom[i]]].push(order[i]);
    }
    let (mut merge, mut header) = (vec![false; n], vec![false; n]);
    for i in 0..order.len() {
        let mut forward = 0;
        for &p in &preds[i] {
            if p >= i {
                header[order[i]] = true;
                assert!(dominates(i, p), "a loop with several ways in is left");
            } else {
                forward += 1;
            }
        }
        if forward > 1 {
            merge[order[i]] = true;
        }
    }
    for &v in &order {
        let many = match nodes[v] {
            Node::Switch => true,
            Node::Block(b) => matches!(f.dfg.insts[f.layout.last_inst(b).expect("an empty block")], InstructionData::BranchTable { .. }),
            Node::Start => false,
        };
        if many {
            for e in &edges[v] {
                merge[e.to] = true;
            }
        }
    }
    Shape { nodes, edges, order, rpo, children, merge, header }
}

/// Puts a switch before the ways into every loop that has several, the loops inside loops too,
/// so that each loop is entered at one node.
fn single_entries(nodes: &mut Vec<Node>, edges: &mut Vec<Vec<Edge>>) {
    // the regions still to look at: their nodes, and the node their loop is entered at (the edges
    // back to it are that loop's)
    let mut regions = vec![((0..nodes.len()).collect::<Vec<_>>(), None)];
    while let Some((members, header)) = regions.pop() {
        for mut cycle in cycles(edges, &members, header) {
            let mut inside = vec![false; nodes.len()];
            for &v in &cycle {
                inside[v] = true;
            }
            let mut entered = vec![false; nodes.len()];
            for (_, out) in edges.iter().enumerate().filter(|&(u, _)| !inside[u]) {
                for e in out.iter().filter(|e| inside[e.to]) {
                    entered[e.to] = true;
                }
            }
            let entries: Vec<usize> = cycle.iter().copied().filter(|&v| entered[v]).collect();
            let head = if let [only] = entries[..] {
                only
            } else {
                let switch = nodes.len();
                nodes.push(Node::Switch);
                for e in edges.iter_mut().flatten() {
                    if let Ok(number) = entries.binary_search(&e.to) {
                        e.sets.push((switch, number as u32));
                        e.to = switch;
                    }
                }
                edges.push(entries.iter().map(|&to| Edge { to, sets: Vec::new() }).collect());
                cycle.push(switch);
                switch
            };
            regions.push((cycle, Some(head)));
        }
    }
}

/// The cycles of `members` (strongly connected parts, each sorted), not following edges into
/// `header`: Tarjan's, without recursion.
fn cycles(edges: &[Vec<Edge>], members: &[usize], header: Option<usize>) -> Vec<Vec<usize>> {
    let n = edges.len();
    let mut member = vec![false; n];
    for &v in members {
        member[v] = true;
    }
    let within = |v: usize| member[v] && Some(v) != header;
    let (mut index, mut low, mut on) = (vec![usize::MAX; n], vec![0; n], vec![false; n]);
    let (mut held, mut next, mut found) = (Vec::new(), 0, Vec::new());
    for &root in members {
        if index[root] != usize::MAX {
            continue;
        }
        let mut work = vec![(root, 0)];
        while let Some(&(v, k)) = work.last() {
            if index[v] == usize::MAX {
                (index[v], low[v], on[v]) = (next, next, true);
                next += 1;
                held.push(v);
            }
            if let Some(e) = edges[v].get(k) {
                work.last_mut().expect("the node").1 += 1;
                let w = e.to;
                if !within(w) {
                    continue;
                }
                if index[w] == usize::MAX {
                    work.push((w, 0));
                } else if on[w] {
                    low[v] = low[v].min(index[w]);
                }
                continue;
            }
            work.pop();
            if let Some(&(p, _)) = work.last() {
                low[p] = low[p].min(low[v]);
            }
            if low[v] == index[v] {
                let mut part = Vec::new();
                while let Some(w) = held.pop() {
                    on[w] = false;
                    part.push(w);
                    if w == v {
                        break;
                    }
                }
                if part.len() > 1 || within(v) && edges[v].iter().any(|e| e.to == v) {
                    part.sort_unstable();
                    found.push(part);
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use cranelift_codegen::ir::{BlockCall, Function, InstBuilder, JumpTableData, types::I32};
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};

    /// A function with these successors per block: none returns, one jumps, two branch.
    fn graph(successors: &[&[usize]]) -> Function {
        let mut f = Function::new();
        let mut ctx = FunctionBuilderContext::new();
        let mut b = FunctionBuilder::new(&mut f, &mut ctx);
        let blocks: Vec<_> = successors.iter().map(|_| b.create_block()).collect();
        for (k, next) in successors.iter().enumerate() {
            b.switch_to_block(blocks[k]);
            match **next {
                [] => {
                    b.ins().return_(&[]);
                }
                [t] => {
                    b.ins().jump(blocks[t], &[]);
                }
                [t, e] => {
                    let c = b.ins().iconst(I32, 0);
                    b.ins().brif(c, blocks[t], &[], blocks[e], &[]);
                }
                _ => panic!("at most two"),
            }
        }
        b.seal_all_blocks();
        b.finalize(crate::translate::target().frontend_config());
        f
    }

    /// The numbers of ways of the switches put in, and how many nodes are merges and headers.
    fn counts(s: &Shape) -> (Vec<usize>, usize, usize) {
        let switches = (0..s.nodes.len()).filter(|&v| s.nodes[v] == Node::Switch).map(|v| s.edges[v].len()).collect();
        let many = |v: &[bool]| v.iter().filter(|&&b| b).count();
        (switches, many(&s.merge), many(&s.header))
    }

    #[test]
    fn a_diamond_has_one_merge() {
        let s = shape(&graph(&[&[1, 2], &[3], &[3], &[]]));
        assert_eq!(counts(&s), (vec![], 1, 0));
        assert_eq!(s.order.len(), 5);
    }

    #[test]
    fn a_loop_has_one_header() {
        assert_eq!(counts(&shape(&graph(&[&[1], &[1, 2], &[]]))), (vec![], 0, 1));
    }

    #[test]
    fn a_loop_with_two_entries_gets_a_switch() {
        // (`shape` checks that no loop with several ways in is left)
        let s = shape(&graph(&[&[1, 2], &[2], &[1, 3], &[]]));
        assert_eq!(counts(&s).0, [2]);
    }

    #[test]
    fn loops_inside_loops_get_their_own() {
        // 1..5 is a loop from 1; inside it 2 and 3 lead to each other, both entered from 1
        let s = shape(&graph(&[&[1], &[2, 3], &[3, 4], &[2, 4], &[1, 5], &[]]));
        assert_eq!(counts(&s).0, [2]);
        // and a loop through the entry block around one with two ways in: the entry is the outer
        // one's only way in
        let s = shape(&graph(&[&[1, 2], &[2, 0], &[1, 3], &[]]));
        assert_eq!((counts(&s).0, counts(&s).2), (vec![2], 2));
    }

    #[test]
    fn a_switch_target_is_a_merge_block() {
        let mut f = Function::new();
        let mut ctx = FunctionBuilderContext::new();
        let mut b = FunctionBuilder::new(&mut f, &mut ctx);
        let [entry, one, other] = [b.create_block(), b.create_block(), b.create_block()];
        b.switch_to_block(entry);
        let index = b.ins().iconst(I32, 0);
        let calls: Vec<BlockCall> = [other, one].iter().map(|&t| b.func.dfg.block_call(t, &[])).collect();
        let table = b.create_jump_table(JumpTableData::new(calls[0], &calls[1..]));
        b.ins().br_table(index, table);
        for blk in [one, other] {
            b.switch_to_block(blk);
            b.ins().return_(&[]);
        }
        b.seal_all_blocks();
        b.finalize(crate::translate::target().frontend_config());
        let s = shape(&f);
        let merged: Vec<_> = (0..s.nodes.len()).filter(|&v| s.merge[v]).map(|v| s.nodes[v]).collect();
        assert!(merged.contains(&Node::Block(one)) && merged.contains(&Node::Block(other)));
    }
}
