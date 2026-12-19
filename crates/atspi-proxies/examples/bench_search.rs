//! How long it takes to search an application that cannot search for itself, over a direct
//! connection to one in the same process. Run with:
//!
//! ```sh
//! cargo run --release -p nexaccess-atspi-proxies --example bench_search
//! ```

use nexaccess_atspi_proxies::{
	accessible::AccessibleProxy,
	common::{MatchType, ObjectMatchRule, ObjectRef, ObjectRefOwned, Role, StateSet},
	search::Search,
	uncached,
};
use std::{
	net::{TcpListener, TcpStream},
	time::Instant,
};
use zbus::{connection::Builder, interface, names::UniqueName, Guid, ObjectPath};

const ITEMS: usize = 50;
const ROUNDS: usize = 15;

fn object(path: &str) -> ObjectRefOwned {
	ObjectRef::new_owned(
		UniqueName::try_from(":1.7").unwrap(),
		ObjectPath::try_from(path.to_owned()).unwrap(),
	)
}

struct Node {
	parent: String,
	role: Role,
	children: Vec<ObjectRefOwned>,
}

#[interface(name = "org.a11y.atspi.Accessible")]
impl Node {
	fn get_application(&self) -> ObjectRefOwned {
		object("/root")
	}
	fn get_children(&self) -> Vec<ObjectRefOwned> {
		self.children.clone()
	}
	fn get_role(&self) -> Role {
		self.role
	}
	fn get_state(&self) -> StateSet {
		StateSet::empty()
	}
	#[zbus(property)]
	fn child_count(&self) -> i32 {
		self.children.len().try_into().unwrap()
	}
	#[zbus(property)]
	fn parent(&self) -> ObjectRefOwned {
		object(&self.parent)
	}
}

fn main() {
	zbus::block_on(async {
		println!("{:>8} {:>15} {:>15} {:>15}", "objects", "all headings", "next", "previous");
		for sections in [4, 40, 200] {
			bench(sections).await;
		}
	});
}

/// Sections of which the first item is a heading.
async fn bench(sections: usize) {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
	let (server, _) = listener.accept().unwrap();
	// As with the Unix sockets of a real bus, nothing waits for more to send.
	client.set_nodelay(true).unwrap();
	server.set_nodelay(true).unwrap();
	let mut builder = Builder::tcp_stream(server).server(Guid::generate()).p2p();
	let children = (0..sections).map(|section| object(&format!("/s{section}"))).collect();
	let root = Node { parent: "/root".into(), role: Role::Frame, children };
	builder = builder.serve_at("/root", root);
	for section in 0..sections {
		let parent = format!("/s{section}");
		let mut children = Vec::new();
		for item in 0..ITEMS {
			let path = format!("{parent}_{item}");
			children.push(object(&path));
			let role = if item == 0 { Role::Heading } else { Role::Label };
			let node = Node { parent: parent.clone(), role, children: Vec::new() };
			builder = builder.serve_at(path, node);
		}
		let node = Node { parent: "/root".into(), role: Role::Panel, children };
		builder = builder.serve_at(parent, node);
	}
	let client = Builder::tcp_stream(client).p2p().build();
	let (_server, client) = futures_lite::future::try_zip(builder.build(), client).await.unwrap();

	let root: AccessibleProxy = uncached::object(&client, &object("/root")).await.unwrap();
	let rule = ObjectMatchRule::builder().roles(&[Role::Heading], MatchType::Any).build();
	let all = Search::new(rule);
	let one = all.clone().limit(1);
	let current = object(&format!("/s{}_0", sections / 2));
	let mut times = [const { Vec::new() }; 3];
	for _ in 0..ROUNDS {
		let start = Instant::now();
		assert_eq!(all.all(&root).await.unwrap().len(), sections);
		times[0].push(start.elapsed());
		let start = Instant::now();
		assert_eq!(one.after(&root, &current).await.unwrap().len(), 1);
		times[1].push(start.elapsed());
		let start = Instant::now();
		assert_eq!(one.before(&root, &current).await.unwrap().len(), 1);
		times[2].push(start.elapsed());
	}
	print!("{:>8}", 1 + sections * (ITEMS + 1));
	for mut times in times {
		times.sort();
		print!(" {:>12.3} ms", times[ROUNDS / 2].as_secs_f64() * 1e3);
	}
	println!();
}
