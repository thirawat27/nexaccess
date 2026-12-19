// Modified for nexaccess in 2026 (rewritten on zbus 6; forked from atspi-connection 0.14.0). See NOTICE.md.

//! Extends the [`AccessibilityConnection`] with direct connections to applications.
//!
//! An application that supports it has a socket of its own. Talking to it there saves the way
//! through the bus, for both sides.
//!
//! [`AccessibilityConnection`]: crate::AccessibilityConnection

use atspi_common::{object_ref::ObjectRefOwned, AtspiError};
use atspi_proxies::{
	accessible::AccessibleProxy,
	application::ApplicationProxy,
	proxy_ext::{Proxies, ProxyExt},
	registry::RegistryProxy,
};
use futures_lite::{Stream, StreamExt};
use std::{
	collections::HashMap,
	future::Future,
	pin::Pin,
	sync::{Arc, Mutex, MutexGuard, PoisonError},
	task::Poll,
	time::Duration,
};
use zbus::{
	conn::Builder,
	fdo::{DBusProxy, NameOwnerChanged, NameOwnerChangedStream},
	names::{BusName, OwnedUniqueName, OwnedWellKnownName, UniqueName, WellKnownName},
	proxy::{CacheProperties, Defaults},
	Address, ObjectPath,
};

use crate::{listener::Listener, AtspiResult};

/// How long an application may take to say where its socket is, and then to answer there. Without
/// a limit, one that hangs would keep everybody else waiting too.
const PROBE_TIMEOUT: Duration = Duration::from_secs(1);

/// Represents a peer with the name, path and connection for the P2P peer.
#[derive(Clone, Debug)]
pub struct Peer {
	unique_name: OwnedUniqueName,
	well_known_name: Option<OwnedWellKnownName>,
	socket_address: Address,
	p2p_connection: zbus::Connection,
}

impl Peer {
	async fn connect(
		unique_name: OwnedUniqueName,
		well_known_name: Option<OwnedWellKnownName>,
		conn: &zbus::Connection,
	) -> AtspiResult<Self> {
		let application = ApplicationProxy::builder(conn)
			.destination(unique_name.clone())
			.cache_properties(CacheProperties::No)
			.build()
			.await?;
		let address = application.get_application_bus_address().await?;
		let socket_address = Address::try_from(address.as_str())
			.map_err(|_| AtspiError::ParseError("Invalid address string"))?;
		let connection = Builder::address(socket_address.clone()).p2p().build();
		let p2p_connection = in_time(Box::pin(connection)).await?;
		Ok(Self { unique_name, well_known_name, socket_address, p2p_connection })
	}

	/// Returns the bus name of the peer.
	#[must_use]
	pub fn unique_name(&self) -> &OwnedUniqueName {
		&self.unique_name
	}

	/// Returns the well-known bus name of the peer, if it has one.
	#[must_use]
	pub fn well_known_name(&self) -> Option<&OwnedWellKnownName> {
		self.well_known_name.as_ref()
	}

	/// Returns the socket [`Address`] of the peer.
	#[must_use]
	pub fn socket_address(&self) -> &Address {
		&self.socket_address
	}

	/// Returns the p2p [`Connection`][zbus::Connection] of the peer.
	#[must_use]
	pub fn connection(&self) -> &zbus::Connection {
		&self.p2p_connection
	}

	/// Try to create a new `Peer` from a bus name.
	///
	/// # Errors
	/// Returns an error if nobody has the name, or if its owner does not support
	/// `get_application_bus_address`.
	pub async fn try_from_bus_name(
		bus_name: BusName<'_>,
		conn: &zbus::Connection,
	) -> AtspiResult<Self> {
		let dbus = DBusProxy::new(conn).await?;
		let (unique_name, well_known_name) = match bus_name {
			BusName::Unique(name) => {
				let name = OwnedUniqueName::from(name);
				let alias = well_known_names(&dbus).await?.remove(&name);
				(name, alias)
			}
			BusName::WellKnown(name) => {
				let owner = dbus.get_name_owner(BusName::from(name.clone())).await?;
				(owner, Some(name.into()))
			}
		};
		Self::connect(unique_name, well_known_name, conn).await
	}

	/// Returns a [`Proxies`] object for the given object path.\
	/// A `Proxies` object is used to obtain any of the proxies the object supports.
	///
	/// # Errors
	/// On invalid object path.
	pub async fn proxies(&'_ self, path: &ObjectPath<'_>) -> AtspiResult<Proxies<'_>> {
		self.accessible(Some(path.to_owned())).await?.proxies().await
	}

	/// Returns an `AccessibleProxy` for the root accessible object of the peer.
	///
	/// # Errors
	/// In case of an invalid connection.
	pub async fn as_root_accessible_proxy(&self) -> AtspiResult<AccessibleProxy<'_>> {
		self.accessible(None).await
	}

	/// Returns an [`AccessibleProxy`] for the accessible object of the peer.
	///
	/// # Errors
	/// In case of an invalid connection or object path.
	pub async fn as_accessible_proxy(
		&self,
		obj: &ObjectRefOwned,
	) -> AtspiResult<AccessibleProxy<'_>> {
		self.accessible(Some(obj.path().to_owned())).await
	}

	async fn accessible<'a>(
		&self,
		path: Option<ObjectPath<'a>>,
	) -> AtspiResult<AccessibleProxy<'a>> {
		accessible(&self.p2p_connection, None, path).await
	}
}

/// The outcome of `connection`, or an error if it takes longer than [`PROBE_TIMEOUT`].
async fn in_time(
	connection: impl Future<Output = zbus::Result<zbus::Connection>>,
) -> AtspiResult<zbus::Connection> {
	// Needs no Tokio timer, which the caller's runtime may not have.
	let runtime = zruntime::SharedRuntime::current()?;
	let timeout = async {
		runtime.sleep(PROBE_TIMEOUT).await;
		Err(AtspiError::Owned("the application does not answer on its socket".into()))
	};
	futures_lite::future::or(async { Ok(connection.await?) }, timeout).await
}

/// The proxy of an object, by default the root, at `destination` unless `conn` leads nowhere else.
async fn accessible<'a>(
	conn: &zbus::Connection,
	destination: Option<BusName<'a>>,
	path: Option<ObjectPath<'a>>,
) -> AtspiResult<AccessibleProxy<'a>> {
	let mut builder = AccessibleProxy::builder(conn).cache_properties(CacheProperties::No);
	if let Some(destination) = destination {
		builder = builder.destination(destination);
	}
	if let Some(path) = path {
		builder = builder.path(path);
	}
	Ok(builder.build().await?)
}

/// D-Bus only tells the owner of a name, not the names of an owner, so ask about all of them.
async fn well_known_names(
	dbus: &DBusProxy<'_>,
) -> AtspiResult<HashMap<OwnedUniqueName, OwnedWellKnownName>> {
	let names: Vec<WellKnownName<'static>> = dbus
		.list_names()
		.await?
		.into_iter()
		.filter_map(|name| match name.into_inner() {
			BusName::WellKnown(name) => Some(name),
			BusName::Unique(_) => None,
		})
		.collect();
	// All at once: one after another took a trip to the bus for each name.
	let owners = Mutex::new(vec![None; names.len()]);
	let asks = names.iter().enumerate().map(|(index, name)| {
		let owners = &owners;
		async move {
			// It may be gone by now.
			if let Ok(owner) = dbus.get_name_owner(BusName::from(name.clone())).await {
				owners.lock().unwrap_or_else(PoisonError::into_inner)[index] = Some(owner);
			}
		}
	});
	all(asks.collect()).await;
	// In the order of the list, as before, for an owner of more than one name.
	let mut found = HashMap::new();
	let owners = owners.into_inner().unwrap_or_else(PoisonError::into_inner);
	for (name, owner) in names.into_iter().zip(owners) {
		if let Some(owner) = owner {
			found.insert(owner, name.into());
		}
	}
	Ok(found)
}

type PeerList = Arc<Mutex<Vec<Peer>>>;

/// A panic elsewhere cannot leave the list half changed, so a poisoned lock is fine.
fn lock(peers: &PeerList) -> MutexGuard<'_, Vec<Peer>> {
	peers.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The peers, kept up to date for as long as a clone of this exists.
#[derive(Clone, Debug)]
pub(crate) struct Peers {
	peers: PeerList,
	_listener: Arc<Listener>,
}

impl Peers {
	/// Connects to the applications that are there, and from then on to those that appear.
	///
	/// # Errors
	/// If the bus or the registry cannot be asked. An application that cannot be reached
	/// directly is left out, which is not an error.
	pub(crate) async fn discover(conn: &zbus::Connection, address: Address) -> AtspiResult<Self> {
		// A connection of its own, as the time limit must not apply to the user's calls.
		let probe =
			Box::pin(Builder::address(address).method_timeout(PROBE_TIMEOUT).build()).await?;

		let dbus = DBusProxy::new(conn).await?;
		// Before looking who is there, so that nobody is missed in between.
		let mut changes = dbus.receive_name_owner_changed().await?;
		let mut missed = Vec::new();
		let peers = PeerList::default();
		collecting(&mut changes, &mut missed, Self::look_around(conn, &dbus, &peers, &probe))
			.await?;

		let changes = futures_lite::stream::iter(missed).chain(changes);
		let listener = Listener::spawn(listen(changes, peers.clone(), probe));
		Ok(Self { peers, _listener: Arc::new(listener) })
	}

	/// Connects to the applications that are there.
	async fn look_around(
		conn: &zbus::Connection,
		dbus: &DBusProxy<'_>,
		peers: &PeerList,
		probe: &zbus::Connection,
	) -> AtspiResult<()> {
		let registry = accessible(conn, RegistryProxy::DESTINATION.clone(), None).await?;
		let mut names = well_known_names(dbus).await?;
		let mut applications: Vec<OwnedUniqueName> = Vec::new();
		for application in registry.get_children().await? {
			let name = match application.name() {
				Some(BusName::Unique(name)) => OwnedUniqueName::from(name.to_owned()),
				Some(BusName::WellKnown(name)) => {
					// It may be gone by now.
					let Ok(owner) = dbus.get_name_owner(BusName::from(name)).await else {
						continue;
					};
					owner
				}
				None => continue,
			};
			if !applications.contains(&name) {
				applications.push(name);
			}
		}
		// All at once: one that does not answer then costs the others nothing.
		let probes = applications.into_iter().map(|name| {
			let well_known_name = names.remove(&name);
			add(peers, name, well_known_name, probe)
		});
		all(probes.collect()).await;
		Ok(())
	}

	fn get(&self, bus_name: &BusName<'_>) -> Option<Peer> {
		lock(&self.peers)
			.iter()
			.find(|peer| match bus_name {
				BusName::Unique(name) => peer.unique_name == *name,
				BusName::WellKnown(name) => {
					peer.well_known_name.as_ref().is_some_and(|own| own == name)
				}
			})
			.cloned()
	}
}

/// Connects to an application, if that is possible and has not happened yet.
async fn add(
	peers: &PeerList,
	name: OwnedUniqueName,
	well_known_name: Option<OwnedWellKnownName>,
	probe: &zbus::Connection,
) {
	if lock(peers).iter().any(|peer| peer.unique_name == name) {
		return;
	}
	#[cfg(feature = "tracing")]
	let bus_name = name.clone();
	match Peer::connect(name, well_known_name, probe).await {
		Ok(peer) => {
			#[cfg(feature = "tracing")]
			tracing::info!("{bus_name} is now a peer");
			lock(peers).push(peer);
		}
		// Most names on the bus are not of applications with a socket.
		#[cfg(feature = "tracing")]
		Err(error) => tracing::debug!("{bus_name} cannot be a peer: {error}"),
		#[cfg(not(feature = "tracing"))]
		Err(_) => {}
	}
}

/// Runs all of `futures` at the same time, until each has finished.
async fn all<F: Future<Output = ()>>(futures: Vec<F>) {
	let mut futures: Vec<_> = futures.into_iter().map(|future| Some(Box::pin(future))).collect();
	futures_lite::future::poll_fn(|cx| {
		let mut pending = false;
		for slot in &mut futures {
			if let Some(future) = slot {
				if future.as_mut().poll(cx).is_ready() {
					*slot = None;
				} else {
					pending = true;
				}
			}
		}
		if pending {
			Poll::Pending
		} else {
			Poll::Ready(())
		}
	})
	.await;
}

/// Runs `future`, and keeps the changes that come in meanwhile. Left where they are, more than 64
/// of them would hold up the whole connection, with the answers that `future` waits for.
async fn collecting<T>(
	changes: &mut NameOwnerChangedStream,
	missed: &mut Vec<NameOwnerChanged>,
	future: impl Future<Output = T>,
) -> T {
	let mut future = std::pin::pin!(future);
	futures_lite::future::poll_fn(|cx| {
		while let Poll::Ready(Some(change)) = Pin::new(&mut *changes).poll_next(cx) {
			missed.push(change);
		}
		future.as_mut().poll(cx)
	})
	.await
}

/// An application being reached, by [`add`].
type Adding<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

/// Follows who is on the bus, until the connection ends.
async fn listen(
	mut changes: impl Stream<Item = NameOwnerChanged> + Unpin,
	peers: PeerList,
	probe: zbus::Connection,
) {
	// Applications that are being reached, each on its own: one that does not answer must not
	// hold up those that come after it.
	let mut reaching: Vec<(OwnedUniqueName, Adding<'_>)> = Vec::new();
	// The well-known names that they took meanwhile. They get them once they are peers.
	let mut taken: Vec<(OwnedWellKnownName, OwnedUniqueName)> = Vec::new();
	loop {
		let change = futures_lite::future::poll_fn(|cx| {
			reaching.retain_mut(|(reached, adding)| {
				if adding.as_mut().poll(cx).is_pending() {
					return true;
				}
				taken.retain(|(name, owner)| {
					if owner == reached {
						rename(&peers, name, Some(owner));
					}
					owner != reached
				});
				false
			});
			Pin::new(&mut changes).poll_next(cx)
		})
		.await;
		let Some(change) = change else {
			break;
		};
		let Ok(args) = change.args() else {
			continue;
		};
		let new_owner = (*args.new_owner).clone();
		match &args.name {
			BusName::Unique(name) => {
				if new_owner.is_some() {
					let name = OwnedUniqueName::from(name.to_owned());
					if !reaching.iter().any(|(reached, _)| *reached == name) {
						let adding = Box::pin(add(&peers, name.clone(), None, &probe));
						reaching.push((name, adding));
					}
				} else {
					// One that leaves before it is reached is not reached at all, so it cannot
					// become a peer after it has gone.
					reaching.retain(|(reached, _)| *reached != *name);
					taken.retain(|(_, owner)| *owner != *name);
					lock(&peers).retain(|peer| peer.unique_name != *name);
				}
			}
			BusName::WellKnown(name) => {
				rename(&peers, name, new_owner.as_ref());
				taken.retain(|(other, _)| *other != *name);
				if let Some(owner) = new_owner {
					if reaching.iter().any(|(reached, _)| *reached == owner) {
						taken.push((name.to_owned().into(), owner.to_owned().into()));
					}
				}
			}
		}
	}
	lock(&peers).clear();
}

/// Takes a well-known name from the peer that has it, and gives it to its new owner. Both remain
/// peers: they can still be reached under their unique names.
fn rename(peers: &PeerList, name: &WellKnownName<'_>, new_owner: Option<&UniqueName<'_>>) {
	for peer in lock(peers).iter_mut() {
		if new_owner.is_some_and(|owner| peer.unique_name == *owner) {
			peer.well_known_name = Some(name.to_owned().into());
		} else if peer.well_known_name.as_ref().is_some_and(|own| own == name) {
			peer.well_known_name = None;
		}
	}
}

/// Trait for P2P connection handling.
pub trait P2P {
	/// Returns a P2P connected `AccessibleProxy`for object, _if available_.\
	/// If the application does not support P2P, this returns an `AccessibleProxy` for the object with a bus connection.
	fn object_as_accessible(
		&'_ self,
		obj: &ObjectRefOwned,
	) -> impl Future<Output = AtspiResult<AccessibleProxy<'_>>>;

	/// Returns a P2P connected `AccessibleProxy` to the root  accessible object for the given bus name, _if available_.\
	/// If the P2P connection is not available, it returns an `AccessibleProxy` with a bus connection.
	fn bus_name_as_root_accessible(
		&'_ self,
		name: &BusName,
	) -> impl Future<Output = AtspiResult<AccessibleProxy<'_>>>;

	/// Return a list of peers that are currently connected.
	fn peers(&self) -> Arc<Mutex<Vec<Peer>>>;

	/// Returns a [`Peer`] by its bus name.
	fn get_peer(&self, bus_name: &BusName<'_>) -> Option<Peer>;
}

impl P2P for crate::AccessibilityConnection {
	/// Returns a P2P connected `AccessibleProxy` for the object, _if available_.\
	/// If the application does not support P2P, an `AccessibleProxy` with a bus connection is returned.
	///
	/// # Examples
	/// ```no_run
	/// use nexaccess_atspi_connection::{common::ObjectRef, AccessibilityConnection, P2P};
	/// use zbus::{names::UniqueName, ObjectPath};
	///
	/// # futures_lite::future::block_on(async {
	/// let conn = AccessibilityConnection::new().await.unwrap();
	///
	/// let name = UniqueName::from_static_str_unchecked(":1.1");
	/// let path = ObjectPath::from_static_str_unchecked("/org/a11y/atspi/accessible/root");
	/// let object = ObjectRef::new_owned(name, path);
	/// println!("{:?}", conn.object_as_accessible(&object).await.unwrap().name().await);
	/// # });
	/// ```
	///
	/// # Errors
	/// `AtspiError::NullRef` for a null-reference, for example the parent of a root, and others
	/// if the proxy cannot be created.
	async fn object_as_accessible(&self, obj: &ObjectRefOwned) -> AtspiResult<AccessibleProxy<'_>> {
		if obj.is_null() {
			return Err(AtspiError::NullRef(
				"`p2p::object_as_accessible` called with null-reference ObjectRef",
			));
		}
		let name = obj.name().ok_or(AtspiError::MissingName)?.to_owned();
		let path = Some(obj.path().to_owned());
		match self.peers.get(&name) {
			Some(peer) => peer.accessible(path).await,
			None => accessible(self.connection(), Some(name), path).await,
		}
	}

	/// Returns a P2P connected [`AccessibleProxy`] to the root accessible object for the given bus name _if available_.\
	/// If the P2P connection is not available, it returns an `AccessibleProxy` with a bus connection.
	///
	/// # Errors
	/// In case of an invalid connection or object path.
	async fn bus_name_as_root_accessible(
		&'_ self,
		name: &BusName<'_>,
	) -> AtspiResult<AccessibleProxy<'_>> {
		match self.peers.get(name) {
			Some(peer) => peer.accessible(None).await,
			None => accessible(self.connection(), Some(name.to_owned()), None).await,
		}
	}

	/// Get the currently connected P2P capable peers.
	///
	/// # Examples
	/// ```no_run
	/// use nexaccess_atspi_connection::{AccessibilityConnection, P2P};
	///
	/// # futures_lite::future::block_on(async {
	/// let conn = AccessibilityConnection::new().await.unwrap();
	/// for peer in conn.peers().lock().unwrap().iter() {
	///     println!("{} at {}", peer.unique_name(), peer.socket_address());
	/// }
	/// # });
	/// ```
	fn peers(&self) -> Arc<Mutex<Vec<Peer>>> {
		Arc::clone(&self.peers.peers)
	}

	/// Returns a [`Peer`] by its bus name.
	fn get_peer(&self, bus_name: &BusName<'_>) -> Option<Peer> {
		self.peers.get(bus_name)
	}
}
