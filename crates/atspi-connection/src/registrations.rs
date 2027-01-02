//! Which events the registry was asked for, to ask the next one for them too.
//!
//! Applications send only the events that somebody has registered for. The registry keeps that in
//! memory, so after it has ended and started again it knows of nobody, and a screen reader would
//! hear nothing more. libatspi registers again then, and so does this.

use crate::{listener::Listener, AtspiResult};
use atspi_proxies::registry::RegistryProxy;
use futures_lite::StreamExt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use zbus::{fdo::DBusProxy, proxy::Defaults};

type Events = Arc<Mutex<Vec<&'static str>>>;

fn lock(events: &Events) -> MutexGuard<'_, Vec<&'static str>> {
	events.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The events, and the task that follows the registry for as long as a clone of this exists.
#[derive(Clone, Debug)]
pub(crate) struct Registrations {
	events: Events,
	_listener: Arc<Listener>,
}

impl Registrations {
	pub(crate) async fn new(
		registry: &RegistryProxy<'static>,
		dbus: &DBusProxy<'_>,
	) -> AtspiResult<Self> {
		let name = RegistryProxy::DESTINATION.as_ref().map_or("", |name| name.as_str());
		let mut owners = dbus.receive_name_owner_changed_with_args(&[(0, name)]).await?;
		let events = Events::default();
		let (registry, wanted) = (registry.clone(), events.clone());
		let listener = Listener::spawn(async move {
			// The first registry may start because of the first registration, and has it then.
			let mut lost = false;
			while let Some(change) = owners.next().await {
				let Ok(args) = change.args() else {
					continue;
				};
				if args.new_owner.is_none() {
					lost = true;
				} else if lost || args.old_owner.is_some() {
					lost = false;
					register_again(&registry, &wanted).await;
				}
			}
		});
		Ok(Self { events, _listener: Arc::new(listener) })
	}

	pub(crate) fn add(&self, event: &'static str) {
		let mut events = lock(&self.events);
		if !events.contains(&event) {
			events.push(event);
		}
	}

	/// The registry forgets all registrations of an event at once, however many there were.
	pub(crate) fn remove(&self, event: &str) {
		lock(&self.events).retain(|other| *other != event);
	}
}

async fn register_again(registry: &RegistryProxy<'_>, wanted: &Events) {
	let events = lock(wanted).clone();
	for event in events {
		let result = registry.register_event(event).await;
		// It may have been deregistered while the registry was asked.
		if result.is_ok() && !lock(wanted).contains(&event) {
			let _ = registry.deregister_event(event).await;
		}
		#[cfg(feature = "tracing")]
		if let Err(error) = result {
			tracing::warn!("The new registry was not told of {event}: {error}");
		}
	}
}
