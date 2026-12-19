//! Prints what gets the focus, until it is stopped.
//!
//! ```sh
//! cargo run -p nexaccess-atspi --example focus
//! ```

use futures_lite::{pin, StreamExt};
use nexaccess_atspi::{
	connection::set_session_accessibility,
	events::{object::StateChangedEvent, Event},
	AccessibilityConnection, ObjectEvents, State,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
	zbus::block_on(async {
		set_session_accessibility(true).await?;
		let a11y = AccessibilityConnection::new().await?;
		a11y.register_event::<StateChangedEvent>().await?;

		let events = a11y.event_stream();
		pin!(events);
		while let Some(event) = events.next().await {
			match event {
				Ok(Event::Object(ObjectEvents::StateChanged(change)))
					if change.state == State::Focused && change.enabled =>
				{
					println!("{:?} {}", change.item.name_as_str(), change.item.path_as_str());
				}
				Ok(_) => {}
				// One event that cannot be read is no reason to stop.
				Err(error) => eprintln!("{error}"),
			}
		}
		Ok(())
	})
}
