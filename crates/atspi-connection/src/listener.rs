use std::future::Future;

/// A background task that ends when this is dropped.
#[derive(Debug)]
pub(crate) enum Listener {
	#[cfg(feature = "tokio")]
	Tokio(tokio::task::JoinHandle<()>),
	ZRuntime { _task: zruntime::Task<(), zruntime::Shared> },
}

impl Listener {
	/// On the runtime zbus uses as well: Tokio if the caller runs on it, or else its own.
	pub(crate) fn spawn(future: impl Future<Output = ()> + Send + 'static) -> Self {
		#[cfg(feature = "tokio")]
		if let Ok(runtime) = tokio::runtime::Handle::try_current() {
			return Self::Tokio(runtime.spawn(future));
		}
		Self::ZRuntime { _task: zruntime::spawn(future) }
	}
}

impl Drop for Listener {
	fn drop(&mut self) {
		match self {
			#[cfg(feature = "tokio")]
			Self::Tokio(task) => task.abort(),
			// Dropping the task is enough.
			Self::ZRuntime { .. } => {}
		}
	}
}
