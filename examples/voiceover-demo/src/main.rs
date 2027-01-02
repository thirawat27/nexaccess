// Copyright 2026 The nexaccess-macos contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

//! A window with nothing drawn in it, whose AccessKit tree has the things nexaccess-macos adds:
//! headings, a landmark with a link, a table with a merged cell, an expandable button, a tree, custom actions and an
//! invalid text field labelled by another node. Run it with
//! `cargo run --manifest-path examples/voiceover-demo/Cargo.toml` and turn VoiceOver on
//! (Command-F5). What to listen for is in CONTRIBUTING.md, "Checking with VoiceOver".
//!
//! Every action the program receives is printed, and the last one is also in the tree, as the
//! "Last action" text at the bottom.

use accesskit::{
    Action, ActionData, ActionRequest, Affine, CustomAction, Invalid, Live, Node, NodeId, Rect,
    Role, TreeId, TreeInfo, TreeUpdate,
};
use accesskit_winit::{Adapter, Event as AccessKitEvent, WindowEvent as AccessKitWindowEvent};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    window::{Window, WindowId},
};

const WINDOW: NodeId = NodeId(0);
const TITLE: NodeId = NodeId(1);
const NAV: NodeId = NodeId(12);
const LINK: NodeId = NodeId(13);
const PEOPLE_HEADING: NodeId = NodeId(2);
const TABLE: NodeId = NodeId(3);
const HEADER_ROW: NodeId = NodeId(4);
const NAME_HEADER: NodeId = NodeId(5);
const AGE_HEADER: NodeId = NodeId(6);
const ANN_ROW: NodeId = NodeId(7);
const ANN_NAME: NodeId = NodeId(8);
const ANN_AGE: NodeId = NodeId(9);
const TOTAL_ROW: NodeId = NodeId(10);
const TOTAL: NodeId = NodeId(11);
const CONTROLS_HEADING: NodeId = NodeId(20);
const DETAILS: NodeId = NodeId(21);
const DETAILS_TEXT: NodeId = NodeId(22);
const FILES: NodeId = NodeId(30);
const SRC: NodeId = NodeId(31);
const MAIN_RS: NodeId = NodeId(32);
const LIB_RS: NodeId = NodeId(33);
const DOCS: NodeId = NodeId(34);
const GUIDE_MD: NodeId = NodeId(35);
const MESSAGE: NodeId = NodeId(40);
const EMAIL_LABEL: NodeId = NodeId(50);
const EMAIL: NodeId = NodeId(51);
const LAST_ACTION: NodeId = NodeId(60);

const CUSTOM_ACTIONS: [(i32, &str); 3] = [(1, "Reply"), (2, "Archive"), (3, "Delete")];

const WIDTH: f64 = 480.0;
const LINE: f64 = 32.0;

struct State {
    focus: NodeId,
    details_expanded: bool,
    src_expanded: bool,
    docs_expanded: bool,
    email: String,
    last_action: String,
}

impl State {
    fn new() -> Self {
        Self {
            focus: DETAILS,
            details_expanded: false,
            src_expanded: true,
            docs_expanded: false,
            email: "not-an-email".into(),
            last_action: "none".into(),
        }
    }

    fn email_is_valid(&self) -> bool {
        self.email
            .split_once('@')
            .is_some_and(|(user, domain)| !user.is_empty() && domain.contains('.'))
    }

    /// Applies an action; returns whether the tree changed.
    fn act(&mut self, request: &ActionRequest) -> bool {
        let target = request.target_node;
        let mut describe = format!("{:?} on node {}", request.action, target.0);
        match (request.action, &request.data) {
            (Action::Focus, _) => {
                // Not told in "Last action": VoiceOver moves the focus with its cursor, and the
                // live region would then speak over everything VoiceOver says.
                self.focus = target;
                return true;
            }
            (Action::Expand | Action::Collapse | Action::Click, _) => {
                let expand = match request.action {
                    Action::Expand => Some(true),
                    Action::Collapse => Some(false),
                    _ => None,
                };
                let flag = match target {
                    DETAILS => &mut self.details_expanded,
                    SRC => &mut self.src_expanded,
                    DOCS => &mut self.docs_expanded,
                    _ => {
                        self.last_action = describe;
                        return true;
                    }
                };
                *flag = expand.unwrap_or(!*flag);
                // The new state is what VoiceOver should say, not "Last action".
                return true;
            }
            (Action::CustomAction, Some(ActionData::CustomAction(id))) => {
                let name = CUSTOM_ACTIONS
                    .iter()
                    .find(|(action_id, _)| action_id == id)
                    .map_or("unknown", |(_, name)| name);
                describe = format!("custom action {name} ({id}) on node {}", target.0);
            }
            (Action::SetValue, Some(ActionData::Value(value))) if target == EMAIL => {
                self.email = value.to_string();
            }
            _ => {}
        }
        self.last_action = describe;
        true
    }

    fn tree(&self, scale_factor: f64) -> TreeUpdate {
        let mut nodes = Vec::new();
        let layout = Layout::default();
        let row = |height: f64| layout.row(height);
        let leaf =
            |nodes: &mut Vec<(NodeId, Node)>, id: NodeId, role: Role, label: &str, bounds: Rect| {
                let mut node = Node::new(role);
                // AccessKit keeps the text of a `Label` in its value (`label_comes_from_value`).
                if role == Role::Label {
                    node.set_value(label);
                } else {
                    node.set_label(label);
                }
                node.set_bounds(bounds);
                nodes.push((id, node));
            };

        let title_bounds = row(LINE);
        let mut title = Node::new(Role::Heading);
        title.set_label("nexaccess-macos demo");
        // Levels count from 0: this is a heading of level 1.
        title.set_level(0);
        title.set_bounds(title_bounds);

        // A navigation landmark with one link, for the links and landmarks rotors.
        let nav_bounds = row(LINE);
        let mut nav = Node::new(Role::Navigation);
        nav.set_label("Site");
        nav.set_children(vec![LINK]);
        nav.set_bounds(nav_bounds);
        let mut link = Node::new(Role::Link);
        link.set_label("Project page");
        link.add_action(Action::Focus);
        link.add_action(Action::Click);
        link.set_bounds(nav_bounds);

        let people_bounds = row(LINE);
        let mut people = Node::new(Role::Heading);
        people.set_label("People");
        people.set_level(1);
        people.set_bounds(people_bounds);

        //  | Name      | Age |
        //  | Ann       | 30  |
        //  | Total: 1 person | (two columns)
        let table_top = layout.top();
        let header_bounds = row(LINE);
        leaf(
            &mut nodes,
            NAME_HEADER,
            Role::ColumnHeader,
            "Name",
            left(header_bounds),
        );
        leaf(
            &mut nodes,
            AGE_HEADER,
            Role::ColumnHeader,
            "Age",
            right(header_bounds),
        );
        let ann_bounds = row(LINE);
        leaf(
            &mut nodes,
            ANN_NAME,
            Role::RowHeader,
            "Ann",
            left(ann_bounds),
        );
        leaf(&mut nodes, ANN_AGE, Role::Cell, "30", right(ann_bounds));
        let total_bounds = row(LINE);
        let mut total = Node::new(Role::Cell);
        total.set_label("Total: 1 person");
        total.set_column_span(2);
        total.set_bounds(total_bounds);
        let mut table = Node::new(Role::Table);
        table.set_label("People");
        table.set_children(vec![HEADER_ROW, ANN_ROW, TOTAL_ROW]);
        table.set_bounds(Rect::new(16.0, table_top, WIDTH - 16.0, layout.top()));
        let row_node = |children: Vec<NodeId>, bounds: Rect| {
            let mut node = Node::new(Role::Row);
            node.set_children(children);
            node.set_bounds(bounds);
            node
        };
        let header_row = row_node(vec![NAME_HEADER, AGE_HEADER], header_bounds);
        let ann_row = row_node(vec![ANN_NAME, ANN_AGE], ann_bounds);
        let total_row = row_node(vec![TOTAL], total_bounds);

        let controls_bounds = row(LINE);
        let mut controls = Node::new(Role::Heading);
        controls.set_label("Controls");
        controls.set_level(1);
        controls.set_bounds(controls_bounds);

        let details_bounds = row(LINE);
        let mut details = Node::new(Role::Button);
        details.set_label("Details");
        details.set_expanded(self.details_expanded);
        details.add_action(Action::Focus);
        details.add_action(Action::Click);
        details.add_action(if self.details_expanded {
            Action::Collapse
        } else {
            Action::Expand
        });
        details.set_bounds(details_bounds);
        let mut window_children =
            vec![TITLE, NAV, PEOPLE_HEADING, TABLE, CONTROLS_HEADING, DETAILS];
        if self.details_expanded {
            details.set_controls(vec![DETAILS_TEXT]);
            leaf(
                &mut nodes,
                DETAILS_TEXT,
                Role::Label,
                "These are the details.",
                row(LINE),
            );
            window_children.push(DETAILS_TEXT);
        }

        // A tree with two top-level items; "src" starts expanded.
        let files_top = layout.top();
        let tree_item = |label: &str, level: usize, expanded: Option<bool>| {
            let mut node = Node::new(Role::TreeItem);
            node.set_label(label);
            node.set_level(level);
            node.add_action(Action::Focus);
            if let Some(expanded) = expanded {
                node.set_expanded(expanded);
                node.add_action(Action::Click);
                node.add_action(if expanded {
                    Action::Collapse
                } else {
                    Action::Expand
                });
            }
            node.set_bounds(row(LINE));
            node
        };
        let mut src = tree_item("src", 0, Some(self.src_expanded));
        let mut tree_nodes = Vec::new();
        if self.src_expanded {
            tree_nodes.push((MAIN_RS, tree_item("main.rs", 1, None)));
            tree_nodes.push((LIB_RS, tree_item("lib.rs", 1, None)));
            src.set_children(vec![MAIN_RS, LIB_RS]);
        }
        let mut docs = tree_item("docs", 0, Some(self.docs_expanded));
        if self.docs_expanded {
            tree_nodes.push((GUIDE_MD, tree_item("guide.md", 1, None)));
            docs.set_children(vec![GUIDE_MD]);
        }
        let mut files = Node::new(Role::Tree);
        files.set_label("Files");
        files.set_children(vec![SRC, DOCS]);
        files.set_bounds(Rect::new(16.0, files_top, WIDTH - 16.0, layout.top()));

        let message_bounds = row(LINE);
        let mut message = Node::new(Role::Button);
        message.set_label("Message from Bob");
        message.add_action(Action::Focus);
        message.add_action(Action::Click);
        message.add_action(Action::CustomAction);
        message.set_custom_actions(
            CUSTOM_ACTIONS
                .iter()
                .map(|(id, name)| CustomAction {
                    id: *id,
                    description: (*name).into(),
                })
                .collect::<Vec<_>>(),
        );
        message.set_bounds(message_bounds);

        let email_label_bounds = row(LINE);
        leaf(
            &mut nodes,
            EMAIL_LABEL,
            Role::Label,
            "Email address",
            email_label_bounds,
        );
        let email_bounds = row(LINE);
        let mut email = Node::new(Role::TextInput);
        email.set_labelled_by(vec![EMAIL_LABEL]);
        email.set_value(self.email.as_str());
        if !self.email_is_valid() {
            email.set_invalid(Invalid::True);
        }
        email.add_action(Action::Focus);
        email.add_action(Action::SetValue);
        email.set_bounds(email_bounds);

        let last_bounds = row(LINE);
        let mut last = Node::new(Role::Label);
        last.set_value(format!("Last action: {}", self.last_action));
        last.set_live(Live::Polite);
        last.set_bounds(last_bounds);

        window_children.extend([FILES, MESSAGE, EMAIL_LABEL, EMAIL, LAST_ACTION]);
        let mut window = Node::new(Role::Window);
        window.set_label("nexaccess-macos demo");
        window.set_children(window_children);
        window.set_transform(Affine::scale(scale_factor));

        nodes.extend([
            (WINDOW, window),
            (TITLE, title),
            (NAV, nav),
            (LINK, link),
            (PEOPLE_HEADING, people),
            (TABLE, table),
            (HEADER_ROW, header_row),
            (ANN_ROW, ann_row),
            (TOTAL_ROW, total_row),
            (TOTAL, total),
            (CONTROLS_HEADING, controls),
            (DETAILS, details),
            (FILES, files),
            (SRC, src),
            (DOCS, docs),
            (MESSAGE, message),
            (EMAIL, email),
            (LAST_ACTION, last),
        ]);
        nodes.extend(tree_nodes);

        TreeUpdate {
            nodes,
            tree: Some(TreeInfo::new(WINDOW)),
            tree_id: TreeId::ROOT,
            focus: self.focus,
        }
    }
}

/// Lays rows out from the top of the window down.
#[derive(Default)]
struct Layout(std::cell::Cell<f64>);

impl Layout {
    fn top(&self) -> f64 {
        self.0.get()
    }

    fn row(&self, height: f64) -> Rect {
        let y = self.0.get();
        self.0.set(y + height);
        Rect::new(16.0, y + 4.0, WIDTH - 16.0, y + height - 4.0)
    }
}

fn left(bounds: Rect) -> Rect {
    Rect {
        x1: (bounds.x0 + bounds.x1) / 2.0,
        ..bounds
    }
}

fn right(bounds: Rect) -> Rect {
    Rect {
        x0: (bounds.x0 + bounds.x1) / 2.0,
        ..bounds
    }
}

struct WindowState {
    window: Window,
    adapter: Adapter,
}

struct App {
    proxy: EventLoopProxy<AccessKitEvent>,
    state: State,
    window: Option<WindowState>,
}

impl App {
    fn update(&mut self) {
        if let Some(window) = &mut self.window {
            let scale = window.window.scale_factor();
            let state = &self.state;
            window.adapter.update_if_active(|| state.tree(scale));
        }
    }
}

impl ApplicationHandler<AccessKitEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("nexaccess-macos demo")
            .with_inner_size(winit::dpi::LogicalSize::new(WIDTH, 17.0 * LINE))
            .with_visible(false);
        let window = event_loop.create_window(attributes).expect("create window");
        let adapter = Adapter::with_event_loop_proxy(event_loop, &window, self.proxy.clone());
        window.set_visible(true);
        self.window = Some(WindowState { window, adapter });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(window) = &mut self.window else {
            return;
        };
        window.adapter.process_event(&window.window, &event);
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Resized(_) => self.update(),
            _ => {}
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: AccessKitEvent) {
        match event.window_event {
            AccessKitWindowEvent::InitialTreeRequested => self.update(),
            AccessKitWindowEvent::ActionRequested(request) => {
                println!("action: {request:?}");
                if self.state.act(&request) {
                    self.update();
                }
            }
            AccessKitWindowEvent::AccessibilityDeactivated => {}
        }
    }
}

fn main() {
    let event_loop = EventLoop::with_user_event().build().expect("event loop");
    let mut app = App {
        proxy: event_loop.create_proxy(),
        state: State::new(),
        window: None,
    };
    event_loop.run_app(&mut app).expect("run");
}
