//! The events of a connection, taken off it all the time, whether somebody reads them or not.
//!
//! The connection waits for everybody who listens to it: once one queue is full, it reads nothing
//! more, not even the answer to a call. A client that calls something because of an event does not
//! read events meanwhile, so it would wait for itself. That is why a task empties the queue here.

use crate::listener::Listener;
use atspi_common::{events::Event, AtspiError};
use futures_lite::Stream;
use std::{
	collections::VecDeque,
	future::poll_fn,
	pin::Pin,
	sync::{Arc, Mutex, MutexGuard, PoisonError},
	task::{Context, Poll, Waker},
};
use zbus::{message::Type as MessageType, Connection, Message, MessageStream};

/// How much memory the events that wait may take. That is room for some 100 000 of them.
const MAX_BYTES: usize = 64 << 20;

/// What a message takes besides its own bytes, as measured with 400 000 of them.
const MESSAGE_OVERHEAD: usize = 576;

/// How many messages are taken off the connection before others get their turn.
const BATCH: usize = 64;

type Item = Result<Message, AtspiError>;

/// What waits to be read. If it gets too much, the oldest goes: what is true now matters more.
/// The stream does not give an error for that, because many clients stop reading at the first one.
struct Waiting {
	items: VecDeque<Item>,
	bytes: usize,
	max_bytes: usize,
	/// Whether events had to go since the last time that all were read.
	dropping: bool,
}

impl Waiting {
	fn new(max_bytes: usize) -> Self {
		Self { items: VecDeque::new(), bytes: 0, max_bytes, dropping: false }
	}

	fn size(item: &Item) -> usize {
		MESSAGE_OVERHEAD + item.as_ref().map_or(0, |message| message.data().len())
	}

	fn push(&mut self, item: Item) {
		self.bytes += Self::size(&item);
		self.items.push_back(item);
		while self.bytes > self.max_bytes && self.items.len() > 1 {
			self.take_first();
			if !self.dropping {
				self.dropping = true;
				#[cfg(feature = "tracing")]
				tracing::warn!("Too many events wait to be read, so the oldest are dropped");
			}
		}
	}

	fn take_first(&mut self) -> Option<Item> {
		let item = self.items.pop_front()?;
		self.bytes -= Self::size(&item);
		if self.items.is_empty() {
			// After a lot of events, the room they took is not needed any more.
			self.items.shrink_to(BATCH);
			self.dropping = false;
		}
		Some(item)
	}
}

struct State {
	/// `None` at the end of the connection, or if nobody wants the events any more.
	messages: Option<MessageStream>,
	waiting: Waiting,
	/// Of the task, while there is one.
	task: Option<Waker>,
	/// Of whoever waits for an event.
	reader: Option<Waker>,
}

impl State {
	/// Takes events off the connection. Returns whether there may be more right now; if not, the
	/// waker is told once there is.
	fn receive(&mut self, cx: &mut Context<'_>) -> bool {
		for _ in 0..BATCH {
			let Some(messages) = &mut self.messages else {
				return false;
			};
			match Pin::new(messages).poll_next(cx) {
				Poll::Ready(Some(Ok(message))) => {
					if let Some(item) = event_message(message) {
						self.waiting.push(item);
					}
				}
				Poll::Ready(Some(Err(error))) => self.waiting.push(Err(error.into())),
				Poll::Ready(None) => self.messages = None,
				Poll::Pending => return false,
			}
		}
		true
	}
}

/// The message, if it is an event or looks like a broken one.
fn event_message(message: Message) -> Option<Item> {
	// Only signals are required to include an interface header field, so for others it is not an
	// error to have none.
	if message.message_type() != MessageType::Signal {
		return None;
	}
	// Most events are sent on an "org.a11y.atspi.Event.*" interface, but there are exceptions like
	// "org.a11y.atspi.Cache" or "org.a11y.atspi.Registry".
	let header = message.header();
	let is_event = match header.interface() {
		// The applications of at-spi2-atk send it when they start. There is no `Event` for it, and
		// as an error it would end the loop of many clients.
		Some(interface) if interface == "org.a11y.atspi.Cache" => {
			header.member().is_none_or(|member| member != "Ready")
		}
		Some(interface) => interface.starts_with("org.a11y.atspi"),
		None => return Some(Err(AtspiError::MissingInterface)),
	};
	drop(header);
	is_event.then_some(Ok(message))
}

#[derive(Clone)]
struct Shared(Arc<Mutex<State>>);

impl Shared {
	fn lock(&self) -> MutexGuard<'_, State> {
		self.0.lock().unwrap_or_else(PoisonError::into_inner)
	}

	/// Takes the events off the connection until it ends.
	async fn listen(self) {
		/// Without the task, whoever reads the events has to see to the connection.
		struct End(Shared);

		impl Drop for End {
			fn drop(&mut self) {
				let mut state = self.0.lock();
				let wakers = (state.task.take(), state.reader.take());
				drop(state);
				if let Some(reader) = wakers.1 {
					reader.wake();
				}
			}
		}

		let end = End(self);
		poll_fn(|cx| {
			let mut state = end.0.lock();
			state.task = Some(cx.waker().clone());
			let more = state.receive(cx);
			let ended = state.messages.is_none();
			let reader = if ended || !state.waiting.items.is_empty() {
				state.reader.take()
			} else {
				None
			};
			drop(state);
			if let Some(reader) = reader {
				reader.wake();
			}
			if ended {
				return Poll::Ready(());
			}
			if more {
				cx.waker().wake_by_ref();
			}
			Poll::Pending
		})
		.await;
	}
}

pub(crate) struct EventStream {
	shared: Shared,
	_listener: Listener,
}

impl EventStream {
	pub(crate) fn new(connection: &Connection) -> Self {
		let shared = Shared(Arc::new(Mutex::new(State {
			messages: Some(connection.into()),
			waiting: Waiting::new(MAX_BYTES),
			task: None,
			reader: None,
		})));
		Self { _listener: Listener::spawn(shared.clone().listen()), shared }
	}
}

impl Stream for EventStream {
	type Item = Result<Event, AtspiError>;

	fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
		let mut state = self.shared.lock();
		loop {
			if let Some(item) = state.waiting.take_first() {
				drop(state);
				return Poll::Ready(Some(item.and_then(|message| Event::try_from(&message))));
			}
			if state.messages.is_none() {
				return Poll::Ready(None);
			}
			// What came in before a call was answered can be read right after it, even if the task
			// had no turn yet. The task is still the one to be woken for what comes later.
			let task = state.task.clone();
			let more = state.receive(&mut Context::from_waker(task.as_ref().unwrap_or(cx.waker())));
			if !more && state.waiting.items.is_empty() && state.messages.is_some() {
				state.reader = Some(cx.waker().clone());
				return Poll::Pending;
			}
		}
	}
}

impl Drop for EventStream {
	fn drop(&mut self) {
		// Right now, and not only when the task gets its turn to end: until then the connection
		// would wait for it.
		let messages = self.shared.lock().messages.take();
		drop(messages);
	}
}

#[cfg(test)]
mod tests {
	use super::{event_message, EventStream, Waiting, MESSAGE_OVERHEAD};
	use zbus::Message;

	fn message(interface: &str, text: &str) -> Message {
		Message::signal("/", interface, "Changed").build(&text).unwrap()
	}

	fn text(waiting: &mut Waiting) -> Option<String> {
		waiting.take_first().map(|item| item.unwrap().body().deserialize().unwrap())
	}

	#[test]
	fn the_oldest_events_make_room() {
		let size = MESSAGE_OVERHEAD + message("org.example.A", "0").data().len();
		let mut waiting = Waiting::new(3 * size);
		for number in 0..5 {
			waiting.push(Ok(message("org.example.A", &number.to_string())));
			assert!(waiting.bytes <= 3 * size);
		}
		for number in 2..5 {
			assert_eq!(text(&mut waiting), Some(number.to_string()));
		}
		assert_eq!(text(&mut waiting), None);
		assert_eq!(waiting.bytes, 0);
	}

	#[test]
	fn one_event_is_kept_however_large_it_is() {
		let mut waiting = Waiting::new(1);
		waiting.push(Ok(message("org.example.A", "large")));
		assert_eq!(text(&mut waiting), Some("large".into()));
		assert_eq!(text(&mut waiting), None);
	}

	#[test]
	fn only_events_are_kept() {
		assert!(event_message(message("org.a11y.atspi.Event.Object", "")).is_some());
		assert!(event_message(message("org.a11y.atspi.Cache", "")).is_some());
		assert!(event_message(message("org.freedesktop.DBus", "")).is_none());
		let ready = Message::signal("/", "org.a11y.atspi.Cache", "Ready").build(&()).unwrap();
		assert!(event_message(ready).is_none());
		let call = Message::method_call("/", "GetItems").build(&()).unwrap();
		assert!(event_message(call).is_none());
	}

	#[test]
	fn the_stream_can_go_to_another_thread() {
		fn check<T: Send + Sync + Unpin + 'static>() {}
		check::<EventStream>();
	}
}
