//! Searching an application that can search for itself, one that says so but cannot, and one that
//! cannot, over a direct connection.

use nexaccess_atspi_proxies::{
	accessible::AccessibleProxy,
	common::{
		InterfaceSet, MatchType, ObjectMatchRule, ObjectRef, ObjectRefOwned, Role, RoleSet, State,
		StateSet,
	},
	search::Search,
	uncached, Interface,
};
use std::{
	collections::HashMap,
	net::{TcpListener, TcpStream},
	sync::{
		atomic::{AtomicUsize, Ordering},
		Arc, Mutex,
	},
};
use zbus::{connection::Builder, fdo, interface, names::UniqueName, Connection, Guid, ObjectPath};

const NAME: &str = ":1.7";

fn object(id: &str) -> ObjectRefOwned {
	ObjectRef::new_owned(
		UniqueName::try_from(NAME).unwrap(),
		ObjectPath::try_from(format!("/{id}")).unwrap(),
	)
}

/// Every node, as its id, parent and role. In reading order.
///
/// ```text
/// root ─┬─ a (heading) ── a1 (link)
///       ├─ b ─┬─ b1 (heading, busy)
///       │     └─ b2 ── b21 (link)
///       ├─ table (manages its descendants) ── cell (heading)
///       └─ c (heading)
/// ```
const NODES: &[(&str, &str, Role)] = &[
	("root", "", Role::Frame),
	("a", "root", Role::Heading),
	("a1", "a", Role::Link),
	("b", "root", Role::Panel),
	("b1", "b", Role::Heading),
	("b2", "b", Role::Panel),
	("b21", "b2", Role::Link),
	("table", "root", Role::Table),
	("cell", "table", Role::Heading),
	("c", "root", Role::Heading),
];

struct Node {
	id: &'static str,
	parent: &'static str,
	role: Role,
	interfaces: InterfaceSet,
	calls: Arc<AtomicUsize>,
}

#[interface(name = "org.a11y.atspi.Accessible")]
impl Node {
	fn get_application(&self) -> ObjectRefOwned {
		object("root")
	}
	fn get_children(&self) -> Vec<ObjectRefOwned> {
		self.calls.fetch_add(1, Ordering::Relaxed);
		let mut children: Vec<_> =
			NODES.iter().filter(|node| node.1 == self.id).map(|node| object(node.0)).collect();
		match self.id {
			// What real applications have in their lists too: nothing, an object that has gone,
			// one of another process, and one that is further up.
			"b" => {
				children.insert(1, ObjectRefOwned::default());
				children.insert(1, object("gone"));
				children.insert(1, ObjectRefOwned::from_static_str_unchecked("org.example.Web", "/b1"));
			}
			"b2" => children.push(object("b")),
			_ => {}
		}
		children
	}
	fn get_role(&self) -> Role {
		self.role
	}
	fn get_state(&self) -> StateSet {
		match self.id {
			"b1" => State::Busy.into(),
			"table" => State::ManagesDescendants.into(),
			_ => StateSet::empty(),
		}
	}
	fn get_interfaces(&self) -> InterfaceSet {
		self.interfaces
	}
	fn get_attributes(&self) -> HashMap<String, String> {
		match self.id {
			"a" => HashMap::from([("level".into(), "2".into())]),
			_ => HashMap::new(),
		}
	}
	#[zbus(property)]
	fn parent(&self) -> ObjectRefOwned {
		match self.parent {
			"" => ObjectRefOwned::default(),
			parent => object(parent),
		}
	}
}

/// Says that it found the root, which a search by hand never does, if the rule is one that every
/// application understands.
struct Collection {
	works: bool,
}

impl Collection {
	fn answer(&self, rule: &ObjectMatchRule, count: i32) -> fdo::Result<Vec<ObjectRefOwned>> {
		if !self.works {
			return Err(fdo::Error::NotSupported("not really".into()));
		}
		let understood = [rule.states_mt, rule.attr_mt, rule.ifaces_mt] == [MatchType::All; 3];
		assert!(understood, "`Invalid` should not be sent: {rule:?}");
		assert_eq!(count, 1);
		// One too many, and nothing at all.
		Ok(vec![ObjectRefOwned::default(), object("root"), object("a")])
	}
}

#[interface(name = "org.a11y.atspi.Collection")]
impl Collection {
	#[expect(clippy::needless_pass_by_value, reason = "the interface macro reads it by value")]
	fn get_matches(
		&self,
		rule: ObjectMatchRule,
		sort: u32,
		count: i32,
		_traverse: bool,
	) -> fdo::Result<Vec<ObjectRefOwned>> {
		assert_eq!(sort, 1);
		self.answer(&rule, count)
	}
	#[expect(clippy::needless_pass_by_value, reason = "the interface macro reads it by value")]
	fn get_matches_from(
		&self,
		current: ObjectPath<'_>,
		rule: ObjectMatchRule,
		sort: u32,
		tree: u32,
		count: i32,
		_traverse: bool,
	) -> fdo::Result<Vec<ObjectRefOwned>> {
		assert_eq!((current.as_str(), sort, tree), ("/b1", 1, 2));
		self.answer(&rule, count)
	}
	#[expect(clippy::needless_pass_by_value, reason = "the interface macro reads it by value")]
	#[expect(clippy::too_many_arguments, reason = "as AT-SPI has it")]
	fn get_matches_to(
		&self,
		current: ObjectPath<'_>,
		rule: ObjectMatchRule,
		_sort: u32,
		tree: u32,
		limit_scope: bool,
		count: i32,
		_traverse: bool,
	) -> fdo::Result<Vec<ObjectRefOwned>> {
		assert_eq!((current.as_str(), tree, limit_scope), ("/b1", 2, false));
		self.answer(&rule, count)
	}
}

struct Application {
	_server: Connection,
	client: Connection,
	/// How many objects were asked for their children.
	calls: Arc<AtomicUsize>,
}

impl Application {
	async fn new(collection: Option<Collection>) -> Self {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
		let (server, _) = listener.accept().unwrap();
		// As with the Unix sockets of a real bus, nothing waits for more to send.
		client.set_nodelay(true).unwrap();
		server.set_nodelay(true).unwrap();
		let calls = Arc::new(AtomicUsize::new(0));
		let mut builder = Builder::tcp_stream(server).server(Guid::generate()).p2p();
		for &(id, parent, role) in NODES {
			let mut interfaces = InterfaceSet::from(Interface::Accessible);
			if collection.is_some() {
				interfaces.insert(Interface::Collection);
			}
			let node = Node { id, parent, role, interfaces, calls: calls.clone() };
			builder = builder.serve_at(format!("/{id}"), node);
		}
		if let Some(collection) = collection {
			builder = builder.serve_at("/root", collection);
		}
		let client = Builder::tcp_stream(client).p2p().build();
		let (server, client) = futures_lite::future::try_zip(builder.build(), client).await.unwrap();
		Self { _server: server, client, calls }
	}

	async fn proxy(&self, id: &str) -> AccessibleProxy<'static> {
		uncached::object(&self.client, &object(id)).await.unwrap()
	}
}

fn ids(found: &[ObjectRefOwned]) -> Vec<&str> {
	found.iter().map(|object| &object.path_as_str()[1..]).collect()
}

fn anything() -> ObjectMatchRule {
	ObjectMatchRule::builder().build()
}

fn headings() -> ObjectMatchRule {
	ObjectMatchRule::builder()
		.role_set(RoleSet::new([Role::Heading]), MatchType::Any)
		.build()
}

#[tokio::test]
async fn all_goes_in_reading_order() {
	let application = Application::new(None).await;
	let root = application.proxy("root").await;
	let found = Search::new(anything()).all(&root).await.unwrap();
	assert_eq!(ids(&found), ["a", "a1", "b", "b1", "gone", "b2", "b21", "table", "c"]);
	let found = Search::new(headings()).all(&root).await.unwrap();
	assert_eq!(ids(&found), ["a", "b1", "c"]);
	// Asked for by name, a table does show what is in it.
	let found = Search::new(headings()).all(&application.proxy("table").await).await.unwrap();
	assert_eq!(ids(&found), ["cell"]);
}

#[tokio::test]
async fn after_and_before_start_with_the_nearest() {
	let application = Application::new(None).await;
	let root = application.proxy("root").await;
	let search = Search::new(anything());
	for (current, after, before) in [
		("a", &["a1", "b", "b1", "gone", "b2", "b21", "table", "c"][..], &[][..]),
		("b1", &["gone", "b2", "b21", "table", "c"], &["b", "a1", "a"]),
		("b21", &["table", "c"], &["b2", "gone", "b1", "b", "a1", "a"]),
		("c", &[], &["table", "b21", "b2", "gone", "b1", "b", "a1", "a"]),
		("root", &["a", "a1", "b", "b1", "gone", "b2", "b21", "table", "c"], &[]),
	] {
		let current = object(current);
		assert_eq!(ids(&search.after(&root, &current).await.unwrap()), after, "after {current:?}");
		assert_eq!(ids(&search.before(&root, &current).await.unwrap()), before, "before {current:?}");
	}
}

#[tokio::test]
async fn what_is_outside_the_root_is_not_found() {
	let application = Application::new(None).await;
	let search = Search::new(anything());
	let part = application.proxy("b").await;
	assert_eq!(ids(&search.after(&part, &object("b1")).await.unwrap()), ["gone", "b2", "b21"]);
	assert!(search.before(&part, &object("b1")).await.unwrap().is_empty());
	assert!(search.after(&part, &object("a")).await.unwrap().is_empty());
	assert!(search.before(&part, &object("a")).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_limit_stops_the_search() {
	let application = Application::new(None).await;
	let root = application.proxy("root").await;
	let found = Search::new(headings()).limit(1).all(&root).await.unwrap();
	assert_eq!(ids(&found), ["a"]);
	assert_eq!(application.calls.load(Ordering::Relaxed), 1, "only the root's children are needed");
	let found = Search::new(headings()).limit(2).before(&root, &object("c")).await.unwrap();
	assert_eq!(ids(&found), ["b1", "a"]);
}

#[tokio::test]
async fn every_part_of_a_rule_counts() {
	let application = Application::new(None).await;
	let root = application.proxy("root").await;
	let rule = ObjectMatchRule::builder;
	let level = HashMap::from([("level".to_owned(), "2".to_owned())]);
	for (rule, expected) in [
		(rule().states([State::Busy], MatchType::All).build(), &["b1"][..]),
		(rule().attributes(level, MatchType::All).build(), &["a"]),
		(rule().interfaces([Interface::Text], MatchType::Any).build(), &[]),
		(rule().roles(&[Role::Link, Role::Table], MatchType::Any).build(), &["a1", "b21", "table"]),
		(rule().roles(&[Role::Link, Role::Table], MatchType::All).build(), &[]),
		// Nobody can say what the object that has gone is, so it is not in here either.
		(
			rule().roles(&[Role::Heading, Role::Link], MatchType::NA).build(),
			&["b", "b2", "table"],
		),
		(
			rule().roles(&[Role::Heading, Role::Link], MatchType::Any).invert(true).build(),
			&["b", "b2", "table"],
		),
	] {
		let found = Search::new(rule.clone()).all(&root).await.unwrap();
		assert_eq!(ids(&found), expected, "{rule:?}");
	}
}

#[tokio::test]
async fn an_application_that_can_search_does() {
	let application = Application::new(Some(Collection { works: true })).await;
	let root = application.proxy("root").await;
	let search = Search::new(headings()).limit(1);
	let current = object("b1");
	assert_eq!(ids(&search.all(&root).await.unwrap()), ["root"]);
	assert_eq!(ids(&search.after(&root, &current).await.unwrap()), ["root"]);
	assert_eq!(ids(&search.before(&root, &current).await.unwrap()), ["root"]);
	assert_eq!(application.calls.load(Ordering::Relaxed), 0);
	let found = search.without_collection().after(&root, &current).await.unwrap();
	assert_eq!(ids(&found), ["c"]);
}

#[tokio::test]
async fn one_that_only_says_so_is_searched() {
	let application = Application::new(Some(Collection { works: false })).await;
	let root = application.proxy("root").await;
	let search = Search::new(headings()).limit(1);
	assert_eq!(ids(&search.all(&root).await.unwrap()), ["a"]);
	assert_eq!(ids(&search.after(&root, &object("b1")).await.unwrap()), ["c"]);
	assert_eq!(ids(&search.before(&root, &object("b1")).await.unwrap()), ["a"]);
}

#[tokio::test]
async fn a_root_that_cannot_be_read_is_an_error() {
	let application = Application::new(None).await;
	assert!(Search::new(anything()).all(&application.proxy("gone").await).await.is_err());
	let null = ObjectRefOwned::default();
	assert!(uncached::object::<AccessibleProxy>(&application.client, &null).await.is_err());
}

/// The number of children that each section of [`Numbered`] has.
const ITEMS: usize = 30;
const SECTIONS: usize = 10;

/// An object of a tree that is larger than what is read at the same time: section `n` has the
/// path `/n`, and its items `/n_1` and so on. The first item of each is a heading, and section 3
/// manages its descendants.
struct Numbered {
	path: String,
	children: Vec<ObjectRefOwned>,
	role: Role,
	/// The paths that were asked for their state or children.
	asked: Arc<Mutex<Vec<String>>>,
}

#[interface(name = "org.a11y.atspi.Accessible")]
impl Numbered {
	fn get_application(&self) -> ObjectRefOwned {
		object("root")
	}
	fn get_children(&self) -> Vec<ObjectRefOwned> {
		self.asked.lock().unwrap().push(format!("children {}", self.path));
		self.children.clone()
	}
	fn get_role(&self) -> Role {
		self.role
	}
	fn get_state(&self) -> StateSet {
		self.asked.lock().unwrap().push(format!("state {}", self.path));
		if self.path == "3" {
			State::ManagesDescendants.into()
		} else {
			StateSet::empty()
		}
	}
	#[zbus(property)]
	fn child_count(&self) -> i32 {
		self.children.len().try_into().unwrap()
	}
	#[zbus(property)]
	fn parent(&self) -> ObjectRefOwned {
		object(self.path.split_once('_').map_or("root", |(section, _)| section))
	}
}

#[tokio::test]
async fn what_is_read_at_the_same_time_stays_in_order() {
	let asked = Arc::new(Mutex::new(Vec::new()));
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
	let (server, _) = listener.accept().unwrap();
	// As with the Unix sockets of a real bus, nothing waits for more to send.
	client.set_nodelay(true).unwrap();
	server.set_nodelay(true).unwrap();
	let mut builder = Builder::tcp_stream(server).server(Guid::generate()).p2p();
	let node = |path: &str, role, children: Vec<String>| {
		let children = children.iter().map(|child| object(child)).collect();
		let node = Numbered { path: path.to_owned(), children, role, asked: asked.clone() };
		(format!("/{path}"), node)
	};
	let mut nodes =
		vec![node("root", Role::Frame, (0..SECTIONS).map(|section| section.to_string()).collect())];
	// Everything that can be found, in reading order.
	let mut order = Vec::new();
	for section in 0..SECTIONS {
		let items: Vec<_> = (0..ITEMS).map(|item| format!("{section}_{item}")).collect();
		order.push(section.to_string());
		if section != 3 {
			order.extend(items.iter().cloned());
		}
		for item in &items {
			let role = if item.ends_with("_0") { Role::Heading } else { Role::Label };
			nodes.push(node(item, role, Vec::new()));
		}
		nodes.push(node(&section.to_string(), Role::Panel, items));
	}
	for (path, node) in nodes {
		builder = builder.serve_at(path, node);
	}
	let client = Builder::tcp_stream(client).p2p().build();
	let (_server, client) = futures_lite::future::try_zip(builder.build(), client).await.unwrap();
	let root: AccessibleProxy = uncached::object(&client, &object("root")).await.unwrap();

	let roles = |role| ObjectMatchRule::builder().roles(&[role], MatchType::Any).build();
	for (rule, role) in [(anything(), None), (roles(Role::Heading), Some("_0"))] {
		let wanted = |path: &&String| role.is_none_or(|end| path.ends_with(end));
		let current = order.iter().position(|path| path == "5_7").unwrap();
		let all: Vec<_> = order.iter().filter(wanted).collect();
		let after: Vec<_> = order[current + 1..].iter().filter(wanted).collect();
		let before: Vec<_> = order[..current].iter().rev().filter(wanted).collect();
		for limit in [0, 1, 2, 5, 100] {
			let search = Search::new(rule.clone()).limit(limit);
			let current = object("5_7");
			for (found, expected) in [
				(search.all(&root).await.unwrap(), &all),
				(search.after(&root, &current).await.unwrap(), &after),
				(search.before(&root, &current).await.unwrap(), &before),
			] {
				let most = if limit == 0 { expected.len() } else { limit.min(expected.len()) };
				assert_eq!(ids(&found), expected[..most], "limit {limit}");
			}
		}
	}
	let asked = asked.lock().unwrap();
	assert!(asked.contains(&"state 3".to_owned()));
	assert!(!asked.contains(&"children 3".to_owned()), "a table can have millions of cells");
	let leaf = |asked: &&String| asked.contains('_');
	assert_eq!(asked.iter().find(leaf), None, "what has no children need not say anything else");
}
