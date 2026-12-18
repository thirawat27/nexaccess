//! How long a screen reader takes to go through a long list one child at a time, asking for
//! each child, for its place in the list and whether it is selected. Run with:
//!
//! ```sh
//! cargo run --release -p nexaccess-atspi-adapter --example bench_queries
//! ```

use accesskit::{ActionHandler, ActionRequest, Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
use nexaccess_atspi_adapter::{
    Adapter, AdapterCallback, AppContext, Event, FullNodeId, InterfaceSet, WindowBounds,
};
use std::time::Instant;

struct Ignore;

impl AdapterCallback for Ignore {
    fn register_interfaces(&self, _: &Adapter, _: FullNodeId, _: InterfaceSet) {}
    fn unregister_interfaces(&self, _: &Adapter, _: FullNodeId, _: InterfaceSet) {}
    fn emit_event(&self, _: &Adapter, _: Event) {}
}

impl ActionHandler for Ignore {
    fn do_action(&mut self, _: ActionRequest) {}
}

fn main() {
    println!(
        "{:>8} {:>18} {:>18} {:>18}",
        "items", "child_at_index", "index_in_parent", "is_child_selected"
    );
    for items in [100, 1_000, 5_000, 20_000] {
        let mut list = Node::new(Role::ListBox);
        list.set_children((1..=items).map(NodeId).collect::<Vec<_>>());
        let mut nodes = vec![(NodeId(0), list)];
        nodes.extend((1..=items).map(|id| {
            let mut item = Node::new(Role::ListBoxOption);
            item.set_label(format!("Item {id}"));
            item.set_selected(id == items);
            (NodeId(id), item)
        }));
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
        let list = adapter.platform_node(adapter.root_id());

        let start = Instant::now();
        let children: Vec<FullNodeId> = (0..items as usize)
            .map(|index| list.child_at_index(index).unwrap().unwrap())
            .collect();
        let at_index = start.elapsed();

        let start = Instant::now();
        for child in &children {
            adapter.platform_node(*child).index_in_parent().unwrap();
        }
        let in_parent = start.elapsed();

        let start = Instant::now();
        let selected = (0..items as usize)
            .filter(|index| list.is_child_selected(*index).unwrap())
            .count();
        assert_eq!(selected, 1);
        let is_selected = start.elapsed();

        println!(
            "{items:>8} {:>15.3} ms {:>15.3} ms {:>15.3} ms",
            at_index.as_secs_f64() * 1e3,
            in_parent.as_secs_f64() * 1e3,
            is_selected.as_secs_f64() * 1e3
        );
    }
}
