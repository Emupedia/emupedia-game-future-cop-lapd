//! How a function's blocks nest, for writing them as WebAssembly's structured control flow
//! (Ramsey, "Beyond Relooper"): dominator tree, loop headers, merge blocks, and whether the
//! graph can be nested at all.

use cranelift_codegen::ir::{Block, Function, InstructionData};
use std::collections::{HashMap, HashSet};

pub struct Shape {
    /// the blocks that can be reached, in reverse postorder (the entry first)
    pub order: Vec<Block>,
    pub rpo: HashMap<Block, usize>,
    /// the dominator tree: each block's children
    pub children: HashMap<Block, Vec<Block>>,
    /// reached by two or more forward edges, or by a `br_table`
    pub merge: HashSet<Block>,
    /// the target of a backward edge
    pub header: HashSet<Block>,
    /// every backward edge's target dominates its source: the blocks can be nested
    pub reducible: bool,
}

/// Where the last instruction of `b` can go, once per edge.
pub fn successors(f: &Function, b: Block) -> Vec<Block> {
    let last = f.layout.last_inst(b).expect("an empty block");
    f.dfg.insts[last].branch_destination(&f.dfg.jump_tables, &f.dfg.exception_tables).iter().map(|c| c.block(&f.dfg.value_lists)).collect()
}

pub fn shape(f: &Function) -> Shape {
    let entry = f.layout.entry_block().expect("a function without blocks");
    // postorder, without recursion: a function's blocks can follow each other by the thousand
    let mut post = Vec::new();
    let mut seen = HashSet::from([entry]);
    let mut stack = vec![(entry, successors(f, entry), 0)];
    while let Some((b, next, k)) = stack.last_mut() {
        if let Some(&s) = next.get(*k) {
            *k += 1;
            if seen.insert(s) {
                stack.push((s, successors(f, s), 0));
            }
        } else {
            post.push(*b);
            stack.pop();
        }
    }
    let order: Vec<Block> = post.into_iter().rev().collect();
    let rpo: HashMap<Block, usize> = order.iter().enumerate().map(|(i, &b)| (b, i)).collect();
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); order.len()];
    for (i, &b) in order.iter().enumerate() {
        for s in successors(f, b) {
            preds[rpo[&s]].push(i);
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
    let mut children: HashMap<Block, Vec<Block>> = HashMap::new();
    for i in 1..order.len() {
        children.entry(order[idom[i]]).or_default().push(order[i]);
    }
    let (mut merge, mut header) = (HashSet::new(), HashSet::new());
    let mut reducible = true;
    for i in 0..order.len() {
        let mut forward = 0;
        for &p in &preds[i] {
            if p >= i {
                header.insert(order[i]);
                reducible &= dominates(i, p);
            } else {
                forward += 1;
            }
        }
        if forward > 1 {
            merge.insert(order[i]);
        }
    }
    for &b in &order {
        let last = f.layout.last_inst(b).expect("an empty block");
        if matches!(f.dfg.insts[last], InstructionData::BranchTable { .. }) {
            merge.extend(successors(f, b));
        }
    }
    Shape { order, rpo, children, merge, header, reducible }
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

    #[test]
    fn a_diamond_has_one_merge() {
        let s = shape(&graph(&[&[1, 2], &[3], &[3], &[]]));
        assert_eq!((s.merge.len(), s.header.len(), s.reducible), (1, 0, true));
        assert_eq!(s.order.len(), 4);
    }

    #[test]
    fn a_loop_has_one_header() {
        let s = shape(&graph(&[&[1], &[1, 2], &[]]));
        assert_eq!((s.header.len(), s.merge.len(), s.reducible), (1, 0, true));
    }

    #[test]
    fn a_loop_with_two_entries_cannot_nest() {
        assert!(!shape(&graph(&[&[1, 2], &[2], &[1, 3], &[]])).reducible);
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
        assert!(s.merge.contains(&one) && s.merge.contains(&other));
    }
}
