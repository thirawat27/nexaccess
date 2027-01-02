// Copyright 2023 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.
//
// Modified for nexaccess in 2026 (port to zbus 6, a bus or registry that goes and comes back; forked from accesskit_unix 0.24.2). See NOTICE.md.

use accesskit::{ActivationHandler, DeactivationHandler};
use accesskit_atspi_common::{Adapter as AdapterImpl, AppContext, Event};
#[cfg(not(feature = "tokio"))]
use async_channel::{Receiver, Sender};
use atspi::proxy::bus::StatusProxy;
#[cfg(not(feature = "tokio"))]
use futures_util::{FutureExt, StreamExt, pin_mut as pin, select};
use std::{
    future::pending,
    sync::{Arc, Mutex, OnceLock, RwLock},
    thread,
    time::Duration,
};
#[cfg(feature = "tokio")]
use tokio::{
    pin, select,
    sync::mpsc::{UnboundedReceiver as Receiver, UnboundedSender as Sender},
};
#[cfg(feature = "tokio")]
use tokio_stream::{StreamExt, wrappers::UnboundedReceiverStream};
use zbus::{
    Connection,
    connection::Builder,
    proxy::{CacheProperties, PropertyChanged},
};

use crate::{
    adapter::{AdapterState, Callback, Message},
    atspi::{Bus, BusChange, map_or_ignoring_recoverable_error, zbus_error_is_unrecoverable},
    util::block_on,
};

static APP_CONTEXT: OnceLock<Arc<RwLock<AppContext>>> = OnceLock::new();
static MESSAGES: OnceLock<Sender<Message>> = OnceLock::new();

fn app_name() -> Option<String> {
    std::env::current_exe().ok().and_then(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_string())
    })
}

pub(crate) fn get_or_init_app_context<'a>() -> &'a Arc<RwLock<AppContext>> {
    APP_CONTEXT.get_or_init(|| AppContext::new(app_name()))
}

pub(crate) fn get_or_init_messages() -> Sender<Message> {
    MESSAGES
        .get_or_init(|| {
            #[cfg(not(feature = "tokio"))]
            let (tx, rx) = async_channel::unbounded();
            #[cfg(feature = "tokio")]
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();

            thread::spawn(|| {
                block_on(async {
                    // zbus 6 reports builder errors from build() and has no internal executor
                    // to turn off: the connection runs on this thread's runtime, which
                    // `block_on` drives.
                    if let Ok(session_bus) = Builder::session().build().await
                        && let Err(error) = run_event_loop(session_bus, rx).await
                            && zbus_error_is_unrecoverable(&error) {
                                panic!("Accessibility event loop failed: {error}");
                            }
                })
            });

            tx
        })
        .clone()
}

struct AdapterEntry {
    id: usize,
    activation_handler: Box<dyn ActivationHandler>,
    deactivation_handler: Box<dyn DeactivationHandler>,
    state: Arc<Mutex<AdapterState>>,
}

fn activate_adapter(entry: &mut AdapterEntry) {
    let mut state = entry.state.lock().unwrap();
    if let AdapterState::Inactive {
        is_window_focused,
        root_window_bounds,
        action_handler,
    } = &*state
    {
        *state = match entry.activation_handler.request_initial_tree() {
            Some(initial_state) => {
                let r#impl = AdapterImpl::with_wrapped_action_handler(
                    entry.id,
                    get_or_init_app_context(),
                    Callback::new(),
                    initial_state,
                    *is_window_focused,
                    *root_window_bounds,
                    Arc::clone(action_handler),
                );
                AdapterState::Active(r#impl)
            }
            None => AdapterState::Pending {
                is_window_focused: *is_window_focused,
                root_window_bounds: *root_window_bounds,
                action_handler: Arc::clone(action_handler),
            },
        };
    }
}

fn deactivate_adapter(entry: &mut AdapterEntry) {
    let mut state = entry.state.lock().unwrap();
    match &*state {
        AdapterState::Inactive { .. } => (),
        AdapterState::Pending {
            is_window_focused,
            root_window_bounds,
            action_handler,
        } => {
            *state = AdapterState::Inactive {
                is_window_focused: *is_window_focused,
                root_window_bounds: *root_window_bounds,
                action_handler: Arc::clone(action_handler),
            };
            drop(state);
            entry.deactivation_handler.deactivate_accessibility();
        }
        AdapterState::Active(r#impl) => {
            *state = AdapterState::Inactive {
                is_window_focused: r#impl.is_window_focused(),
                root_window_bounds: r#impl.root_window_bounds(),
                action_handler: r#impl.wrapped_action_handler(),
            };
            drop(state);
            entry.deactivation_handler.deactivate_accessibility();
        }
    }
}

fn sync_adapters(adapters: &mut [AdapterEntry], atspi_bus: &Option<Bus>) {
    let active = atspi_bus.is_some();
    for entry in adapters {
        if active {
            activate_adapter(entry);
        } else {
            deactivate_adapter(entry);
        }
    }
}

/// How long to wait before looking for the accessibility bus again. Doubles each time.
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(60);

/// The connection to the accessibility bus, which is there while accessibility is enabled. The
/// bus can be there later than that, and can go away and come back.
struct BusState {
    session_bus: Connection,
    enabled: bool,
    bus: Option<Bus>,
    retry_delay: Duration,
    /// Whether a [`Message::RetryBus`] is on its way.
    is_retry_pending: bool,
}

impl BusState {
    /// Connects or disconnects, if that is what has to be done.
    async fn sync(&mut self, adapters: &mut [AdapterEntry]) -> zbus::Result<()> {
        if !self.enabled {
            self.bus = None;
            self.retry_delay = FIRST_RETRY;
        } else if self.bus.is_none() {
            self.bus =
                map_or_ignoring_recoverable_error(Bus::new(&self.session_bus).await, None, Some)?;
            if self.bus.is_some() {
                self.retry_delay = FIRST_RETRY;
            } else {
                self.retry_later();
            }
        }
        sync_adapters(adapters, &self.bus);
        Ok(())
    }

    fn retry_later(&mut self) {
        // Without the session nobody can say where the bus is.
        if self.is_retry_pending || self.session_bus.is_closed() {
            return;
        }
        self.is_retry_pending = true;
        let delay = self.retry_delay;
        self.retry_delay = (delay * 2).min(LAST_RETRY);
        // zbus has no timer, and this is rare.
        thread::spawn(move || {
            thread::sleep(delay);
            let messages = get_or_init_messages();
            #[cfg(not(feature = "tokio"))]
            let _ = messages.try_send(Message::RetryBus);
            #[cfg(feature = "tokio")]
            let _ = messages.send(Message::RetryBus);
        });
    }

    async fn bus_changed(
        &mut self,
        change: BusChange,
        adapters: &mut [AdapterEntry],
    ) -> zbus::Result<()> {
        match (change, &self.bus) {
            (BusChange::NewRegistry, Some(bus)) => {
                map_or_ignoring_recoverable_error(bus.embed().await, (), |_| ())
            }
            (BusChange::NewRegistry, None) => Ok(()),
            (BusChange::Closed, _) => {
                self.bus = None;
                sync_adapters(adapters, &self.bus);
                // Where there is another bus, whether accessibility is enabled is said anew.
                self.enabled = is_enabled(&self.session_bus).await.unwrap_or(self.enabled);
                self.sync(adapters).await
            }
        }
    }
}

/// Asks whether accessibility is enabled, also if the answer was known before.
async fn is_enabled(session_bus: &Connection) -> zbus::Result<bool> {
    let status = StatusProxy::builder(session_bus)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    status.is_enabled().await
}

async fn bus_change(bus: &mut Option<Bus>) -> BusChange {
    match bus {
        Some(bus) => bus.changed().await,
        None => pending().await,
    }
}

/// What the event loop waits for.
enum Wake<'a> {
    Status(Option<PropertyChanged<'a, bool>>),
    Message(Option<Message>),
    Bus(BusChange),
}

async fn run_event_loop(
    session_bus: Connection,
    rx: Receiver<Message>,
) -> zbus::Result<()> {
    // zbus 6 drives the connection on the runtime itself, so there is no executor to tick here.
    let status = StatusProxy::new(&session_bus).await?;
    let changes = status.receive_is_enabled_changed().await.fuse();
    pin!(changes);

    #[cfg(not(feature = "tokio"))]
    let messages = rx.fuse();
    #[cfg(feature = "tokio")]
    let messages = UnboundedReceiverStream::new(rx).fuse();
    pin!(messages);

    let mut state = BusState {
        session_bus: session_bus.clone(),
        enabled: false,
        bus: None,
        retry_delay: FIRST_RETRY,
        is_retry_pending: false,
    };
    let mut adapters: Vec<AdapterEntry> = Vec::new();

    loop {
        let wake = {
            let bus_change = bus_change(&mut state.bus);
            #[cfg(not(feature = "tokio"))]
            let bus_change = bus_change.fuse();
            pin!(bus_change);
            select! {
                change = changes.next() => Wake::Status(change),
                message = messages.next() => Wake::Message(message),
                change = bus_change => Wake::Bus(change),
            }
        };
        match wake {
            Wake::Status(Some(change)) => {
                // If it can't be read, it is as before until the next change.
                state.enabled = change.get().await.unwrap_or(state.enabled);
                state.sync(&mut adapters).await?;
            }
            // The session is over.
            Wake::Status(None) => {
                sync_adapters(&mut adapters, &None);
                return Ok(());
            }
            Wake::Message(Some(Message::RetryBus)) => {
                state.is_retry_pending = false;
                state.sync(&mut adapters).await?;
            }
            Wake::Message(Some(message)) => {
                process_adapter_message(&state.bus, &mut adapters, message).await?;
            }
            Wake::Message(None) => return Ok(()),
            Wake::Bus(change) => state.bus_changed(change, &mut adapters).await?,
        }
    }
}

async fn process_adapter_message(
    atspi_bus: &Option<Bus>,
    adapters: &mut Vec<AdapterEntry>,
    message: Message,
) -> zbus::Result<()> {
    match message {
        Message::AddAdapter {
            id,
            activation_handler,
            deactivation_handler,
            state,
        } => {
            let index = adapters
                .binary_search_by(|entry| entry.id.cmp(&id))
                .unwrap_or_else(|index| index);
            adapters.insert(
                index,
                AdapterEntry {
                    id,
                    activation_handler,
                    deactivation_handler,
                    state,
                },
            );
            if atspi_bus.is_some() {
                activate_adapter(&mut adapters[index]);
            }
        }
        Message::RemoveAdapter { id } => {
            if let Ok(index) = adapters.binary_search_by(|entry| entry.id.cmp(&id)) {
                adapters.remove(index);
            }
        }
        Message::RegisterInterfaces { node, interfaces } => {
            if let Some(bus) = atspi_bus {
                bus.register_interfaces(node, interfaces).await?
            }
        }
        Message::UnregisterInterfaces {
            adapter_id,
            node_id,
            interfaces,
        } => {
            if let Some(bus) = atspi_bus {
                bus.unregister_interfaces(adapter_id, node_id, interfaces)
                    .await?
            }
        }
        Message::EmitEvent {
            adapter_id,
            event: Event::Object { target, event },
        } => {
            if let Some(bus) = atspi_bus {
                bus.emit_object_event(adapter_id, target, event).await?
            }
        }
        Message::EmitEvent {
            adapter_id,
            event:
                Event::Window {
                    target,
                    name,
                    event,
                },
        } => {
            if let Some(bus) = atspi_bus {
                bus.emit_window_event(adapter_id, target, name, event)
                    .await?;
            }
        }
        Message::EmitEvent {
            adapter_id,
            event: Event::Document { target, event },
        } => {
            if let Some(bus) = atspi_bus {
                bus.emit_document_event(adapter_id, target, event).await?;
            }
        }
        Message::EmitEvent {
            event: Event::Cache(_),
            ..
        } => unreachable!("cache events are sent as EmitCacheAdd/EmitCacheRemove"),
        Message::RetryBus => unreachable!("handled by the event loop"),
        Message::EmitCacheAdd { node } => {
            if let Some(bus) = atspi_bus {
                bus.emit_cache_add(node).await?;
            }
        }
        Message::EmitCacheRemove {
            adapter_id,
            node_id,
        } => {
            if let Some(bus) = atspi_bus {
                bus.emit_cache_remove(adapter_id, node_id).await?;
            }
        }
    }

    Ok(())
}
