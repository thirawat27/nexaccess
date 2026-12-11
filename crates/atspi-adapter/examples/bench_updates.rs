//! How long an adapter takes to work out what changed in a long list. Run with:
//!
//! ```sh
//! cargo run --release -p nexaccess-atspi-adapter --example bench_updates
//! ```

use accesskit::{ActionHandler, ActionRequest, Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
use nexaccess_atspi_adapter::{
    Adapter, AdapterCallback, AppContext, Event, FullNodeId, InterfaceSet, WindowBounds,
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

const LIST: NodeId = NodeId(0);

fn list(items: u64) -> Node {
    let mut node = Node::new(Role::List);
    node.set_children((1..=items).map(NodeId).collect::<Vec<_>>());
    node
}

fn item(id: u64) -> (NodeId, Node) {
    let mut node = Node::new(Role::ListItem);
    node.set_label(format!("Item {id}"));
    (NodeId(id), node)
}

fn update(nodes: Vec<(NodeId, Node)>, tree: Option<TreeInfo>) -> TreeUpdate {
    TreeUpdate {
        nodes,
        tree,
        tree_id: TreeId::ROOT,
        focus: LIST,
    }
}

fn main() {
    const ROUNDS: u64 = 10;
    println!("{:>8} {:>16}", "items", "append one item");
    for items in [100, 1_000, 5_000, 20_000] {
        let mut nodes = vec![(LIST, list(items))];
        nodes.extend((1..=items).map(item));
        let mut adapter = Adapter::new(
            &AppContext::new(None),
            Ignore,
            update(nodes, Some(TreeInfo::new(LIST))),
            true,
            WindowBounds::default(),
            Ignore,
        );
        let mut total = Duration::ZERO;
        for id in items + 1..=items + ROUNDS {
            let change = update(vec![(LIST, list(id)), item(id)], None);
            let start = Instant::now();
            adapter.update(change);
            total += start.elapsed();
        }
        println!(
            "{items:>8} {:>13.3} ms",
            total.as_secs_f64() * 1e3 / ROUNDS as f64
        );
    }
}
