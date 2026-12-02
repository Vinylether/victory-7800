//! Separate producer locks for deferred GPU resource releases. Each object
//! retains its existing completion number; the caller still applies bury lag.
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicUsize, Ordering};

const SHARDS: usize = 32;
fn active_shards() -> usize {
    static COUNT: OnceLock<usize> = OnceLock::new();
    *COUNT.get_or_init(|| std::env::var("VICTORY_RETIRE_SHARDS").ok()
        .and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, SHARDS))
}
thread_local! {
    static SHARD: usize = {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        NEXT.fetch_add(1, Ordering::Relaxed) % active_shards()
    };
}

#[repr(align(64))]
struct Shard<T>(Mutex<VecDeque<(u64, T)>>);
pub(crate) struct Queue<T>([Shard<T>; SHARDS]);

impl<T> Queue<T> {
    pub(crate) const fn new() -> Self {
        Self([const { Shard(Mutex::new(VecDeque::new())) }; SHARDS])
    }
    pub(crate) fn push(&self, after: u64, object: T) {
        self.extend(after, std::iter::once(object));
    }
    pub(crate) fn extend(&self, after: u64, objects: impl Iterator<Item=T>) {
        SHARD.with(|&index| self.extend_on(index, after, objects));
    }
    fn extend_on(&self, index: usize, after: u64, objects: impl Iterator<Item=T>) {
        self.0[index].0.lock().unwrap_or_else(|e| e.into_inner())
            .extend(objects.map(|object| (after, object)));
    }
    pub(crate) fn ready(&self, finished: u64) -> Vec<(u64, T)> {
        let mut done = Vec::new();
        for shard in &self.0 {
            let mut queue = shard.0.lock().unwrap_or_else(|e| e.into_inner());
            let count = queue.iter().take_while(|(after, _)| *after <= finished).count();
            done.extend(queue.drain(..count));
        }
        // Resources are dropped only by the caller, with no queue lock held.
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    struct Resource(Arc<AtomicUsize>);
    impl Drop for Resource {
        fn drop(&mut self) { self.0.fetch_add(1, Ordering::Relaxed); }
    }
    #[test]
    fn concurrent_producers_keep_completion_numbers_and_drop_exactly_once() {
        let queue = Arc::new(Queue::new());
        let released = Arc::new(AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for producer in 0..64 {
                let (queue, released) = (queue.clone(), released.clone());
                scope.spawn(move || {
                    for fence in 1..=8 {
                        queue.extend_on(producer % SHARDS, fence,
                            (0..7).map(|_| Resource(released.clone())));
                    }
                });
            }
        });
        assert!(queue.ready(0).is_empty());
        assert_eq!(released.load(Ordering::Relaxed), 0);
        for finished in 1..=8 {
            let done = queue.ready(finished);
            assert!(done.iter().all(|(after, _)| *after <= finished));
            let expected = released.load(Ordering::Relaxed) + done.len();
            drop(done);
            assert_eq!(released.load(Ordering::Relaxed), expected);
        }
        assert_eq!(released.load(Ordering::Relaxed), 64 * 8 * 7);
        assert!(queue.ready(u64::MAX).is_empty());
    }
    #[test]
    fn overtaking_and_other_shards_do_not_release_an_object_early() {
        let queue = Queue::new();
        queue.extend_on(0, 12, std::iter::once("new"));
        queue.extend_on(0, 10, std::iter::once("late"));
        queue.extend_on(1, 11, std::iter::once("independent"));
        assert!(queue.ready(10).is_empty());
        assert_eq!(queue.ready(11), [(11, "independent")]);
        assert_eq!(queue.ready(12), [(12, "new"), (10, "late")]);
    }
}
