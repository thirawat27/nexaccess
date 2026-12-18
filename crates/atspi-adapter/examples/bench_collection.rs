//! How long an adapter takes to put a deep document on the bus, and a screen reader waits for
//! the Collection interface to find headings in it: all of them, the next one and the previous
//! one. Run with:
//!
//! ```sh
//! cargo run --release -p nexaccess-atspi-adapter --example bench_collection
//! ```

use accesskit::{ActionHandler, ActionRequest, Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
use atspi_common::{MatchType, Role as AtspiRole, TreeTraversalType};
use nexaccess_atspi_adapter::{
    Adapter, AdapterCallback, AppContext, Event, FullNodeId, InterfaceSet, MatchRule,
    WindowBounds,
};
use std::time::{Duration, Instant};

struct Ignore;

impl AdapterCallback for Ignore {
    fn register_interfaces(&self, _: &Adapter, _: FullNodeId, _: InterfaceSet) {}
    fn unregister_interfaces(&self, _: &Adapter, _: FullNodeId, _: InterfaceSet) {}
    fn emit_event(&self, _: &Adapter, _: Event) {}
}

impl ActionHandler for Ignore {
    fn do_action(&mut self, _: ActionRequest) {}
}

/// Plain containers around each section, as web pages and immediate-mode toolkits have them.
const WRAPPERS: u64 = 10;
const PARAGRAPHS: u64 = 20;

/// A document of `sections`, each a heading and paragraphs with a link, several containers deep.
/// Returns the nodes and the id of a paragraph in the middle.
fn document(sections: u64) -> (Vec<(NodeId, Node)>, u64) {
    let mut next = 1;
    let mut id = || {
        next += 1;
        next - 1
    };
    let mut nodes = Vec::new();
    let mut tops = Vec::new();
    let mut middle = 0;
    for section in 0..sections {
        let top = id();
        tops.push(NodeId(top));
        let mut parent = top;
        for _ in 0..WRAPPERS {
            let wrapper = id();
            nodes.push((NodeId(parent), container(Role::GenericContainer, &[wrapper])));
            parent = wrapper;
        }
        let heading = id();
        let mut heading_node = Node::new(Role::Heading);
        heading_node.set_label(format!("Section {section}"));
        nodes.push((NodeId(heading), heading_node));
        let mut children = vec![NodeId(heading)];
        for _ in 0..PARAGRAPHS {
            let (paragraph, link) = (id(), id());
            let mut link_node = Node::new(Role::Link);
            link_node.set_label("more");
            nodes.push((NodeId(link), link_node));
            nodes.push((NodeId(paragraph), container(Role::Paragraph, &[link])));
            children.push(NodeId(paragraph));
            if section == sections / 2 {
                middle = paragraph;
            }
        }
        let mut section_node = Node::new(Role::Section);
        section_node.set_children(children);
        nodes.push((NodeId(parent), section_node));
    }
    let mut root = Node::new(Role::Document);
    root.set_children(tops);
    nodes.push((NodeId(0), root));
    (nodes, middle)
}

fn container(role: Role, children: &[u64]) -> Node {
    let mut node = Node::new(role);
    node.set_children(children.iter().copied().map(NodeId).collect::<Vec<_>>());
    node
}

fn time(f: impl Fn() -> usize) -> (Duration, usize) {
    const ROUNDS: u32 = 5;
    let start = Instant::now();
    let mut found = 0;
    for _ in 0..ROUNDS {
        found = f();
    }
    (start.elapsed() / ROUNDS, found)
}

fn main() {
    let headings = MatchRule {
        roles: vec![Some(AtspiRole::Heading)],
        roles_match: MatchType::Any,
        ..MatchRule::default()
    };
    println!(
        "{:>8} {:>8} {:>13} {:>16} {:>16} {:>16}",
        "sections", "nodes", "create", "all headings", "next heading", "previous heading"
    );
    for sections in [50, 200, 500] {
        let (nodes, middle) = document(sections);
        let count = nodes.len();
        let start = Instant::now();
        let adapter = Adapter::new(
            &AppContext::new(None),
            Ignore,
            TreeUpdate {
                nodes,
                tree: Some(TreeInfo::new(NodeId(0))),
                tree_id: TreeId::ROOT,
                focus: NodeId(0),
            },
            true,
            WindowBounds::default(),
            Ignore,
        );
        let create = start.elapsed();
        let root = adapter.platform_node(adapter.root_id());
        let current = u128::from(middle) << 64;
        let (all, found) = time(|| root.matches(&headings, false, 0).unwrap().len());
        assert_eq!(found as u64, sections);
        let (next, found) = time(|| {
            root.matches_from(current, &headings, false, TreeTraversalType::Inorder, 1)
                .unwrap()
                .len()
        });
        assert_eq!(found, 1);
        let (previous, found) = time(|| {
            root.matches_to(current, &headings, true, TreeTraversalType::Inorder, false, 1)
                .unwrap()
                .len()
        });
        assert_eq!(found, 1);
        let ms = |d: Duration| d.as_secs_f64() * 1e3;
        println!(
            "{sections:>8} {count:>8} {:>10.3} ms {:>13.3} ms {:>13.3} ms {:>13.3} ms",
            ms(create),
            ms(all),
            ms(next),
            ms(previous)
        );
    }
}
