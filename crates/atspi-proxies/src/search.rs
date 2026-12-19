// New in nexaccess (2026).

//! Finding objects, whether or not the application can search for them itself.
//!
//! With the `Collection` interface an application answers "the next heading" in one call, but
//! many do not have it. [`Search`] uses it where it is there and works, and otherwise goes
//! through the objects one by one, with the same result.
//!
//! ```rust,no_run
//! use nexaccess_atspi_proxies::{
//!     accessible::AccessibleProxy,
//!     common::{MatchType, ObjectMatchRule, ObjectRefOwned, Role},
//!     search::Search,
//! };
//!
//! # async fn example(document: &AccessibleProxy<'_>, current: &ObjectRefOwned) -> Result<(), Box<dyn std::error::Error>> {
//! let headings = ObjectMatchRule::builder().roles(&[Role::Heading], MatchType::Any).build();
//! let next = Search::new(headings).limit(1).after(document, current).await?;
//! println!("{:?}", next.first());
//! # Ok(())
//! # }
//! ```

use atspi_common::{
	object_ref::{ObjectRef, ObjectRefOwned},
	AtspiError, Interface, InterfaceSet, MatchType, ObjectMatchRule, Result, RoleSet, SortOrder,
	State, StateSet, TreeTraversalType,
};
use std::collections::{HashMap, HashSet};
use zbus::{
	fdo::DBusProxy,
	names::{BusName, OwnedUniqueName},
	Connection,
};

use crate::{accessible::AccessibleProxy, collection::CollectionProxy, concurrent, uncached};

/// What to look for, and how much of it.
///
/// The methods that search take the object to search below, such as a window or a document. It is
/// not itself among the results.
///
/// Going through the objects takes a few calls for each, many of them at the same time, so give a
/// [`limit`] where one result will do. It leaves out objects that go away meanwhile, and what is
/// below an object that has the state [`State::ManagesDescendants`], such as a spreadsheet, which
/// may have millions of cells; search below that object to have them.
///
/// An application that answers for itself does not know what other processes show inside its
/// windows. [`without_collection`] finds that too, if the connection is one to the bus.
///
/// [`limit`]: Self::limit
/// [`without_collection`]: Self::without_collection
#[derive(Clone, Debug)]
pub struct Search {
	rule: ObjectMatchRule,
	limit: usize,
	collection: bool,
}

impl Search {
	/// Looks for everything that matches `rule`.
	///
	/// A part of the rule whose [`MatchType`] is `Invalid`, as of those that are not given to the
	/// builder, is ignored.
	#[must_use]
	pub fn new(rule: ObjectMatchRule) -> Self {
		Self { rule, limit: 0, collection: true }
	}

	/// Stop after this many results. 0, the default, means no limit.
	#[must_use]
	pub fn limit(mut self, limit: usize) -> Self {
		self.limit = limit;
		self
	}

	/// Always go through the objects one by one, also if the application can search.
	#[must_use]
	pub fn without_collection(mut self) -> Self {
		self.collection = false;
		self
	}

	/// The matches below `root`, in reading order.
	///
	/// # Errors
	/// If `root` cannot be read or the connection is lost.
	pub async fn all(&self, root: &AccessibleProxy<'_>) -> Result<Vec<ObjectRefOwned>> {
		if let Some(collection) = self.collection_of(root).await? {
			let answer = collection
				.get_matches(self.wire_rule(), SortOrder::Canonical, self.wire_limit(), true)
				.await;
			if let Some(found) = self.accept(answer)? {
				return Ok(found);
			}
		}
		let mut walk = Walk::new(self, root).await?;
		let children = walk.children_of(&walk.root.clone()).await?;
		walk.forward(children).await?;
		Ok(walk.found)
	}

	/// The matches below `root` that come after `current` in reading order, nearest first.
	/// Those inside `current` are the first of them.
	///
	/// # Errors
	/// If `root`, `current` or an object around it cannot be read, or the connection is lost.
	pub async fn after(
		&self,
		root: &AccessibleProxy<'_>,
		current: &ObjectRefOwned,
	) -> Result<Vec<ObjectRefOwned>> {
		let mut walk = Walk::new(self, root).await?;
		if walk.same_application(current).await? {
			if let Some(collection) = self.collection_of(root).await? {
				let answer = collection
					.get_matches_from(
						current.path(),
						self.wire_rule(),
						SortOrder::Canonical,
						TreeTraversalType::Inorder,
						self.wire_limit(),
						true,
					)
					.await;
				if let Some(found) = self.accept(answer)? {
					return Ok(found);
				}
			}
		}

		let Some(path) = walk.path_to(current).await? else {
			return Ok(Vec::new());
		};
		let children = walk.children_on_the_way(current).await?;
		walk.forward(children).await?;
		for Step { mut siblings, index } in path {
			if walk.is_done() {
				break;
			}
			walk.forward(siblings.split_off(index + 1)).await?;
		}
		Ok(walk.found)
	}

	/// The matches below `root` that come before `current` in reading order, nearest first.
	/// Those `current` is inside of are among them.
	///
	/// # Errors
	/// If `root`, `current` or an object around it cannot be read, or the connection is lost.
	pub async fn before(
		&self,
		root: &AccessibleProxy<'_>,
		current: &ObjectRefOwned,
	) -> Result<Vec<ObjectRefOwned>> {
		let mut walk = Walk::new(self, root).await?;
		if walk.same_application(current).await? {
			if let Some(collection) = self.collection_of(root).await? {
				let answer = collection
					.get_matches_to(
						current.path(),
						self.wire_rule(),
						SortOrder::ReverseCanonical,
						TreeTraversalType::Inorder,
						false,
						self.wire_limit(),
						true,
					)
					.await;
				if let Some(found) = self.accept(answer)? {
					return Ok(found);
				}
			}
		}

		let Some(path) = walk.path_to(current).await? else {
			return Ok(Vec::new());
		};
		let mut path = path.into_iter().peekable();
		while let Some(Step { mut siblings, index }) = path.next() {
			siblings.truncate(index);
			walk.backward(siblings).await?;
			// Then what they are all in, unless that is the root.
			if let Some(Step { siblings, index }) = path.peek() {
				walk.visit(&siblings[*index], None).await?;
			}
			if walk.is_done() {
				break;
			}
		}
		Ok(walk.found)
	}

	async fn collection_of<'a>(
		&self,
		root: &AccessibleProxy<'a>,
	) -> Result<Option<CollectionProxy<'a>>> {
		if !self.collection {
			return Ok(None);
		}
		let interfaces = match root.get_interfaces().await {
			Ok(interfaces) => interfaces,
			Err(error) if is_fatal(&error) => return Err(error.into()),
			Err(_) => return Ok(None),
		};
		if !interfaces.contains(Interface::Collection) {
			return Ok(None);
		}
		let root = root.inner();
		let collection = uncached::builder::<CollectionProxy>(root.connection())
			.destination(root.destination().to_owned())
			.path(root.path().to_owned())
			.build()
			.await?;
		Ok(Some(collection))
	}

	/// The results of an application, or `None` if it cannot search after all.
	fn accept(
		&self,
		answer: zbus::Result<Vec<ObjectRefOwned>>,
	) -> Result<Option<Vec<ObjectRefOwned>>> {
		match answer {
			Ok(mut found) => {
				found.retain(|object| !object.is_null());
				if self.limit != 0 {
					found.truncate(self.limit);
				}
				Ok(Some(found))
			}
			Err(error) if is_fatal(&error) => Err(error.into()),
			// Some say they have the interface, and then that they do not support the call.
			Err(_) => Ok(None),
		}
	}

	fn wire_limit(&self) -> i32 {
		i32::try_from(self.limit).unwrap_or(i32::MAX)
	}

	/// To some applications `Invalid` means that nothing matches. All of nothing is what every
	/// object has.
	fn wire_rule(&self) -> ObjectMatchRule {
		let mut rule = self.rule.clone();
		if rule.states_mt == MatchType::Invalid {
			(rule.states, rule.states_mt) = (StateSet::empty(), MatchType::All);
		}
		if rule.attr_mt == MatchType::Invalid {
			(rule.attr, rule.attr_mt) = (HashMap::new(), MatchType::All);
		}
		if rule.roles_mt == MatchType::Invalid {
			(rule.roles, rule.roles_mt) = (Vec::new(), MatchType::All);
		}
		if rule.ifaces_mt == MatchType::Invalid {
			(rule.ifaces, rule.ifaces_mt) = (InterfaceSet::empty(), MatchType::All);
		}
		rule
	}
}

/// Whether there is no point in going on, as opposed to one object that cannot be read.
fn is_fatal(error: &zbus::Error) -> bool {
	matches!(error, zbus::Error::InputOutput(_))
}

/// `value`, or `None` for an object that cannot be read.
fn readable<T>(value: zbus::Result<T>) -> Result<Option<T>> {
	match value {
		Ok(value) => Ok(Some(value)),
		Err(error) if is_fatal(&error) => Err(error.into()),
		Err(_) => Ok(None),
	}
}

/// `has_none` is whether the object has nothing of the kind in question.
fn criterion_matches<T>(
	wanted: impl IntoIterator<Item = T>,
	how: MatchType,
	has: impl Fn(T) -> bool,
	has_none: bool,
) -> bool {
	let mut wanted = wanted.into_iter().peekable();
	let is_empty = wanted.peek().is_none();
	match how {
		MatchType::Invalid => true,
		MatchType::Any => is_empty || wanted.any(has),
		MatchType::NA => !wanted.any(has),
		MatchType::Empty if is_empty => has_none,
		MatchType::All | MatchType::Empty => wanted.all(has),
	}
}

/// One object on the way up from the current one to the root: its parent's children, and which of
/// them it is.
struct Step {
	siblings: Vec<ObjectRefOwned>,
	index: usize,
}

/// An object that is yet to be gone through, with what has been read of it already.
struct Ahead {
	object: ObjectRefOwned,
	matches: Option<Result<bool>>,
	children: Option<Result<Vec<ObjectRefOwned>>>,
	/// On the way back, whether what is below it has been added.
	opened: bool,
}

impl From<ObjectRefOwned> for Ahead {
	fn from(object: ObjectRefOwned) -> Self {
		Self { object, matches: None, children: None, opened: false }
	}
}

/// Goes through the objects and collects what matches.
struct Walk<'s> {
	conn: Connection,
	root: ObjectRefOwned,
	rule: &'s ObjectMatchRule,
	limit: usize,
	/// How many objects to read at the same time. A search with a limit starts with one and
	/// doubles that, so that it does not ask for much more than it needs.
	at_once: usize,
	found: Vec<ObjectRefOwned>,
	/// An application can, by mistake, have an object below itself.
	seen: HashSet<ObjectRefOwned>,
	/// Who has a well-known name, if that has been looked up.
	owners: HashMap<BusName<'static>, Option<OwnedUniqueName>>,
}

impl<'s> Walk<'s> {
	async fn new(search: &'s Search, root: &AccessibleProxy<'_>) -> Result<Self> {
		let conn = root.inner().connection().clone();
		// A direct connection has no names, but the application knows its own.
		let name = if conn.is_bus() {
			root.inner().destination().to_owned()
		} else {
			let application = root.get_application().await?;
			application.name().ok_or(AtspiError::MissingName)?.to_owned()
		};
		let root = ObjectRef::new_owned(name, root.inner().path().to_owned());
		Ok(Self {
			conn,
			rule: &search.rule,
			limit: search.limit,
			at_once: if search.limit == 0 { concurrent::MOST } else { 1 },
			found: Vec::new(),
			seen: HashSet::from([root.clone()]),
			root,
			owners: HashMap::new(),
		})
	}

	fn is_done(&self) -> bool {
		self.limit != 0 && self.found.len() >= self.limit
	}

	async fn proxy(&self, object: &ObjectRefOwned) -> Result<AccessibleProxy<'static>> {
		uncached::object(&self.conn, object).await
	}

	/// Who has the name of `object`.
	async fn owner(&mut self, object: &ObjectRefOwned) -> Result<Option<OwnedUniqueName>> {
		let Some(name) = object.name() else {
			return Ok(None);
		};
		if let BusName::Unique(name) = name {
			return Ok(Some(name.to_owned().into()));
		}
		if let Some(owner) = self.owners.get(name) {
			return Ok(owner.clone());
		}
		let owner = if self.conn.is_bus() {
			let dbus = DBusProxy::new(&self.conn).await?;
			dbus.get_name_owner(name.to_owned()).await.ok()
		} else {
			None
		};
		self.owners.insert(name.to_owned(), owner.clone());
		Ok(owner)
	}

	async fn same_application(&mut self, object: &ObjectRefOwned) -> Result<bool> {
		if self.root.name() == object.name() {
			return Ok(true);
		}
		let root = self.root.clone();
		let owner = self.owner(object).await?;
		Ok(owner.is_some() && owner == self.owner(&root).await?)
	}

	/// Whether both are the same object, which may go by a unique and by a well-known name.
	async fn same(&mut self, one: &ObjectRefOwned, other: &ObjectRefOwned) -> Result<bool> {
		if one == other {
			return Ok(true);
		}
		if one.is_null() || other.is_null() || one.path() != other.path() {
			return Ok(false);
		}
		let owner = self.owner(one).await?;
		Ok(owner.is_some() && owner == self.owner(other).await?)
	}

	/// The children of an object that this connection can reach.
	async fn children_of(&self, object: &ObjectRefOwned) -> Result<Vec<ObjectRefOwned>> {
		let mut children = self.proxy(object).await?.get_children().await?;
		// The application at the other end of a direct connection only has its own objects.
		let anyone = self.conn.is_bus();
		children.retain(|child| !child.is_null() && (anyone || child.name() == self.root.name()));
		Ok(children)
	}

	/// As `children_of`, for an object on the way, of which there need not be any.
	async fn children_on_the_way(&self, object: &ObjectRefOwned) -> Result<Vec<ObjectRefOwned>> {
		let proxy = self.proxy(object).await?;
		// Most have none, and then there is nothing else to ask.
		if readable(proxy.child_count().await)? == Some(0) {
			return Ok(Vec::new());
		}
		let Some(states) = readable(proxy.get_state().await)? else {
			return Ok(Vec::new());
		};
		if states.contains(State::ManagesDescendants) {
			return Ok(Vec::new());
		}
		match self.children_of(object).await {
			Err(AtspiError::Zvariant(error)) => Ok(readable(Err(error))?.unwrap_or_default()),
			children => children,
		}
	}

	/// The way from `current` up to the root, or `None` if it is not below the root.
	async fn path_to(&mut self, current: &ObjectRefOwned) -> Result<Option<Vec<Step>>> {
		let root = self.root.clone();
		let mut path = Vec::new();
		let mut object = current.clone();
		let mut passed = HashSet::new();
		while !self.same(&object, &root).await? {
			if object.is_null() || !passed.insert(object.clone()) {
				return Ok(None);
			}
			let proxy = self.proxy(&object).await?;
			let parent = proxy.parent().await?;
			if parent.is_null() || (!self.conn.is_bus() && parent.name() != root.name()) {
				return Ok(None);
			}
			let siblings = self.children_of(&parent).await?;
			let mut index = None;
			for (number, sibling) in siblings.iter().enumerate() {
				if self.same(sibling, &object).await? {
					index = Some(number);
					break;
				}
			}
			// Its parent does not know it, so there is no telling what is before or after it.
			let Some(index) = index else {
				return Err(AtspiError::Owned(format!(
					"{} is not among the children of its parent",
					object.path_as_str()
				)));
			};
			path.push(Step { siblings, index });
			object = parent;
		}
		// They are not below the current object, nor below one beside it.
		self.seen.extend(passed);
		Ok(Some(path))
	}

	/// `objects` and what is below them, in reading order.
	async fn forward(&mut self, objects: Vec<ObjectRefOwned>) -> Result<()> {
		let mut ahead: Vec<Ahead> = objects.into_iter().rev().map(Ahead::from).collect();
		while !self.is_done() {
			self.read_ahead(&mut ahead).await;
			let Some(Ahead { object, matches, children, .. }) = ahead.pop() else {
				break;
			};
			if !self.seen.insert(object.clone()) {
				continue;
			}
			self.visit(&object, matches).await?;
			if !self.is_done() {
				let children = match children {
					Some(children) => children?,
					None => self.children_on_the_way(&object).await?,
				};
				ahead.extend(children.into_iter().rev().map(Ahead::from));
			}
		}
		Ok(())
	}

	/// `objects` and what is below them, last one first.
	async fn backward(&mut self, objects: Vec<ObjectRefOwned>) -> Result<()> {
		let mut ahead: Vec<Ahead> = objects.into_iter().map(Ahead::from).collect();
		while !self.is_done() {
			self.read_ahead(&mut ahead).await;
			let Some(Ahead { object, matches, children, opened }) = ahead.pop() else {
				break;
			};
			if opened {
				self.visit(&object, matches).await?;
			} else if self.seen.insert(object.clone()) {
				let children = match children {
					Some(children) => children?,
					None => self.children_on_the_way(&object).await?,
				};
				ahead.push(Ahead { object, matches, children: None, opened: true });
				ahead.extend(children.into_iter().map(Ahead::from));
			}
		}
		Ok(())
	}

	/// Reads the next objects at the same time, if the next one, the last of `ahead`, has not
	/// been read. What goes wrong with one of them only counts when its turn comes.
	async fn read_ahead(&mut self, ahead: &mut [Ahead]) {
		let is_new = |next: &Ahead| {
			!next.opened && next.children.is_none() && !self.seen.contains(&next.object)
		};
		if !ahead.last().is_some_and(is_new) {
			return;
		}
		if self.at_once > 1 {
			let mut next: Vec<_> =
				ahead.iter_mut().rev().filter(|next| is_new(next)).take(self.at_once).collect();
			let objects: Vec<_> = next.iter().map(|next| next.object.clone()).collect();
			let read = concurrent::for_each(&objects, |object| async {
				(self.matches(object).await, self.children_on_the_way(object).await)
			});
			for (next, (matches, children)) in next.iter_mut().zip(read.await) {
				next.matches = Some(matches);
				next.children = Some(children);
			}
		}
		self.at_once = (self.at_once * 2).min(concurrent::MOST);
	}

	/// Keeps `object` if it matches, which may have been `read`, and there is room.
	async fn visit(&mut self, object: &ObjectRefOwned, read: Option<Result<bool>>) -> Result<()> {
		if self.is_done() {
			return Ok(());
		}
		let matches = match read {
			Some(matches) => matches?,
			None => self.matches(object).await?,
		};
		if matches {
			self.found.push(object.clone());
		}
		Ok(())
	}

	async fn matches(&self, object: &ObjectRefOwned) -> Result<bool> {
		let proxy = self.proxy(object).await?;
		let wanted = self.rule;
		// What cannot be read makes the object neither a match nor, inverted, a non-match.
		let matches = 'matches: {
			if wanted.roles_mt != MatchType::Invalid {
				let Some(role) = readable(proxy.get_role().await)? else {
					return Ok(false);
				};
				let roles = wanted.roles.iter().copied().collect::<RoleSet>();
				if !criterion_matches(roles, wanted.roles_mt, |wanted| wanted == role, false) {
					break 'matches false;
				}
			}
			if wanted.ifaces_mt != MatchType::Invalid {
				let Some(interfaces) = readable(proxy.get_interfaces().await)? else {
					return Ok(false);
				};
				let has = |interface: Interface| interfaces.contains(interface);
				if !criterion_matches(wanted.ifaces, wanted.ifaces_mt, has, interfaces.bits() == 0) {
					break 'matches false;
				}
			}
			if wanted.states_mt != MatchType::Invalid {
				let Some(states) = readable(proxy.get_state().await)? else {
					return Ok(false);
				};
				let has = |state: State| states.contains(state);
				if !criterion_matches(wanted.states, wanted.states_mt, has, states.is_empty()) {
					break 'matches false;
				}
			}
			if wanted.attr_mt != MatchType::Invalid {
				let Some(attributes) = readable(proxy.get_attributes().await)? else {
					return Ok(false);
				};
				let has =
					|(name, value): (&String, &String)| attributes.get(name) == Some(value);
				if !criterion_matches(&wanted.attr, wanted.attr_mt, has, attributes.is_empty()) {
					break 'matches false;
				}
			}
			true
		};
		Ok(matches != wanted.invert)
	}
}
