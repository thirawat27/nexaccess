// New in nexaccess (2026).

//! Waiting for many answers at the same time.

use std::{
	future::{poll_fn, Future},
	pin::Pin,
	task::Poll,
};

/// How many calls wait for an answer at the same time. With more, a search gets no faster.
pub(crate) const MOST: usize = 64;

/// What `call` gives for each of `items`, in their order, with up to [`MOST`] at the same time.
pub(crate) async fn for_each<'a, T, F>(items: &'a [T], call: impl Fn(&'a T) -> F) -> Vec<F::Output>
where
	F: Future,
{
	let mut results = Vec::with_capacity(items.len());
	for items in items.chunks(MOST) {
		let mut waiting: Vec<Pin<Box<F>>> = items.iter().map(|item| Box::pin(call(item))).collect();
		let mut done: Vec<Option<F::Output>> = waiting.iter().map(|_| None).collect();
		// An answer to one of them has all the others polled too, which costs next to nothing.
		poll_fn(|context| {
			let mut all_done = true;
			for (future, done) in waiting.iter_mut().zip(&mut done) {
				if done.is_none() {
					match future.as_mut().poll(context) {
						Poll::Ready(output) => *done = Some(output),
						Poll::Pending => all_done = false,
					}
				}
			}
			if all_done {
				Poll::Ready(())
			} else {
				Poll::Pending
			}
		})
		.await;
		results.extend(done.into_iter().flatten());
	}
	results
}

#[cfg(test)]
mod tests {
	use super::{for_each, MOST};
	use std::{cell::Cell, future::poll_fn, task::Poll};

	#[tokio::test]
	async fn keeps_the_order_and_does_not_wait_for_one_after_the_other() {
		let items: Vec<usize> = (0..=2 * MOST).collect();
		let running = Cell::new(0);
		let most = Cell::new(0);
		let results = for_each(&items, |&item| {
			let (running, most) = (&running, &most);
			// The first ones need the most polls.
			let mut left = MOST - item % MOST;
			let mut started = false;
			poll_fn(move |context| {
				if !started {
					started = true;
					running.set(running.get() + 1);
					most.set(most.get().max(running.get()));
				}
				left -= 1;
				if left == 0 {
					running.set(running.get() - 1);
					return Poll::Ready(item * 10);
				}
				context.waker().wake_by_ref();
				Poll::Pending
			})
		})
		.await;
		assert_eq!(results, items.iter().map(|item| item * 10).collect::<Vec<_>>());
		assert_eq!((running.get(), most.get()), (0, MOST));
	}
}
