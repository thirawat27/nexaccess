//! How long a screen reader waits while it reads a long text, and while somebody types at the end
//! of it. Run with:
//!
//! ```sh
//! cargo run --release -p nexaccess-atspi-adapter --example bench_text
//! ```

use accesskit::{
    ActionHandler, ActionRequest, Node, NodeId, Role, TextPosition, TextSelection, TreeId,
    TreeInfo, TreeUpdate,
};
use atspi_common::Granularity;
use nexaccess_atspi_adapter::{
    Adapter, AdapterCallback, AppContext, Event, FullNodeId, InterfaceSet, WindowBounds,
};
use std::{hint::black_box, time::Instant};

struct Ignore;

impl AdapterCallback for Ignore {
    fn register_interfaces(&self, _: &Adapter, _: FullNodeId, _: InterfaceSet) {}
    fn unregister_interfaces(&self, _: &Adapter, _: FullNodeId, _: InterfaceSet) {}
    fn emit_event(&self, _: &Adapter, event: Event) {
        black_box(event);
    }
}

impl ActionHandler for Ignore {
    fn do_action(&mut self, _: ActionRequest) {}
}

const INPUT: NodeId = NodeId(0);
const ROUNDS: u32 = 20;

fn line(text: &str) -> Node {
    let mut run = Node::new(Role::TextRun);
    run.set_value(text);
    run.set_character_lengths(text.chars().map(|c| c.len_utf8() as u8).collect::<Vec<_>>());
    let mut starts = vec![0];
    starts.extend(text.char_indices().filter(|(_, c)| *c == ' ').map(|(i, _)| i as u8 + 1));
    run.set_word_starts(starts);
    run
}

fn input(lines: u64, caret: usize) -> Node {
    let mut node = Node::new(Role::MultilineTextInput);
    node.set_children((1..=lines).map(NodeId).collect::<Vec<_>>());
    let caret = TextPosition { node: NodeId(lines), character_index: caret };
    node.set_text_selection(TextSelection { anchor: caret, focus: caret });
    node
}

fn update(nodes: Vec<(NodeId, Node)>, tree: Option<TreeInfo>) -> TreeUpdate {
    TreeUpdate { nodes, tree, tree_id: TreeId::ROOT, focus: INPUT }
}

fn time(mut f: impl FnMut()) -> f64 {
    let mut times: Vec<_> = (0..ROUNDS)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

fn main() {
    println!(
        "{:>7} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10}",
        "lines", "first", "character", "word", "line", "paragraph", "sentence", "caret", "typing"
    );
    for lines in [100, 1_000, 10_000] {
        let text = "The quick brown fox jumps over the lazy dog. And again.\n";
        let mut nodes = vec![(INPUT, input(lines, 0))];
        nodes.extend((1..=lines).map(|id| (NodeId(id), line(text))));
        let mut adapter = Adapter::new(
            &AppContext::new(None),
            Ignore,
            update(nodes, Some(TreeInfo::new(INPUT))),
            true,
            WindowBounds::default(),
            Ignore,
        );
        let node = adapter.platform_node(adapter.root_id());
        // Near the end, which is the worst case.
        let offset = node.character_count().unwrap() - 20;
        print!("{lines:>7}");
        let start = Instant::now();
        black_box(node.string_at_offset(offset, Granularity::Paragraph).unwrap());
        let first = start.elapsed().as_secs_f64() * 1e3;
        print!(" {first:>7.3} ms");
        for granularity in [
            Granularity::Char,
            Granularity::Word,
            Granularity::Line,
            Granularity::Paragraph,
            Granularity::Sentence,
        ] {
            let took = time(|| {
                black_box(node.string_at_offset(offset, granularity).unwrap());
            });
            print!(" {took:>7.3} ms");
        }
        let caret = time(|| {
            black_box(node.caret_offset().unwrap());
        });
        print!(" {caret:>7.3} ms");
        let mut typed = String::from(text.trim_end());
        let typing = time(|| {
            typed.push('x');
            let nodes = vec![(INPUT, input(lines, typed.len())), (NodeId(lines), line(&typed))];
            adapter.update(update(nodes, None));
        });
        println!(" {typing:>7.3} ms");
    }
}
