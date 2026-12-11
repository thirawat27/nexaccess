//! Publishes a small document with a table, without a window, so that it can be looked at with
//! Accerciser or Orca. Accessibility has to be on.
//!
//! ```sh
//! cargo run -p nexaccess-unix --example demo
//! ```

#[cfg(all(unix, not(any(target_vendor = "apple", target_os = "android"))))]
fn main() {
    demo::run()
}

#[cfg(not(all(unix, not(any(target_vendor = "apple", target_os = "android")))))]
fn main() {
    eprintln!("There is no AT-SPI on this system.");
}

#[cfg(all(unix, not(any(target_vendor = "apple", target_os = "android"))))]
mod demo {
    use accesskit::{
        Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId,
        Role, TreeId, TreeInfo, TreeUpdate,
    };
    use nexaccess_unix::Adapter;

    struct Handler;

    impl ActivationHandler for Handler {
        fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
            Some(tree())
        }
    }

    impl ActionHandler for Handler {
        fn do_action(&mut self, request: ActionRequest) {
            println!("{request:?}");
        }
    }

    impl DeactivationHandler for Handler {
        fn deactivate_accessibility(&mut self) {}
    }

    fn node(role: Role, label: &str, children: &[u64]) -> Node {
        let mut node = Node::new(role);
        if !label.is_empty() {
            node.set_label(label);
        }
        node.set_children(children.iter().copied().map(NodeId).collect::<Vec<_>>());
        node
    }

    fn tree() -> TreeUpdate {
        let mut title = node(Role::Heading, "Prices", &[]);
        title.set_level(0);
        let mut contact = node(Role::Heading, "Contact", &[]);
        contact.set_level(1);
        let mut label = Node::new(Role::Label);
        label.set_value("Name");
        let mut name = node(Role::TextInput, "", &[]);
        name.set_labelled_by(vec![NodeId(5)]);
        let mut more = node(Role::Button, "More", &[]);
        more.add_action(Action::Click);
        more.add_action(Action::Expand);
        more.add_action(Action::Collapse);
        more.set_expanded(false);
        let mut total = node(Role::Cell, "Total 30", &[]);
        total.set_column_span(2);
        let nodes = [
            (0, node(Role::Window, "nexaccess demo", &[1, 2, 3, 4])),
            (1, title),
            (2, node(Role::Table, "", &[10, 11, 12])),
            (3, contact),
            (4, node(Role::Form, "Contact form", &[5, 6, 7])),
            (5, label),
            (6, name),
            (7, more),
            (10, node(Role::Row, "", &[20, 21])),
            (11, node(Role::Row, "", &[22, 23])),
            (12, node(Role::Row, "", &[24])),
            (20, node(Role::ColumnHeader, "Item", &[])),
            (21, node(Role::ColumnHeader, "Price", &[])),
            (22, node(Role::RowHeader, "Tea", &[])),
            (23, node(Role::Cell, "30", &[])),
            (24, total),
        ];
        TreeUpdate {
            nodes: nodes.map(|(id, node)| (NodeId(id), node)).into(),
            tree: Some(TreeInfo::new(NodeId(0))),
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        }
    }

    pub fn run() {
        let _adapter = Adapter::new(Handler, Handler, Handler);
        loop {
            std::thread::park();
        }
    }
}
