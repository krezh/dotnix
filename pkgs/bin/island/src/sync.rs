use std::sync::{
    Arc, Condvar, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicUsize, Ordering},
};

/// Recovers a lock a panicking worker held, so what it guarded keeps being served.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How many hold a [`Watching`], such as islands showing a panel that a worker works harder for.
#[derive(Clone, Default)]
pub struct Watchers(Arc<Count>);

#[derive(Default)]
struct Count {
    held: AtomicUsize,
    bell: Arc<Bell>,
}

/// Rung when something starts watching.
#[derive(Default)]
struct Bell {
    lock: Mutex<()>,
    started: Condvar,
}

impl Watchers {
    /// Counted apart from these, but heard by the same [`Watchers::wait_either`].
    pub fn beside(&self) -> Self {
        Self(Arc::new(Count {
            held: AtomicUsize::new(0),
            bell: self.0.bell.clone(),
        }))
    }

    /// Runs `on_first` when nothing was watching before.
    pub fn watch(&self, on_first: impl FnOnce()) -> Watching {
        if self.0.held.fetch_add(1, Ordering::SeqCst) == 0 {
            {
                // Held so a `wait` between its check and its sleep still hears this.
                let _held = lock(&self.0.bell.lock);
                self.0.bell.started.notify_all();
            }
            on_first();
        }
        Watching(self.clone())
    }

    pub fn watching(&self) -> bool {
        self.0.held.load(Ordering::SeqCst) > 0
    }

    /// Sleeps until something watches.
    pub fn wait(&self) {
        self.wait_until(|| self.watching());
    }

    /// Sleeps until something watches these or `other`, made with [`Watchers::beside`].
    pub fn wait_either(&self, other: &Self) {
        debug_assert!(Arc::ptr_eq(&self.0.bell, &other.0.bell));
        self.wait_until(|| self.watching() || other.watching());
    }

    fn wait_until(&self, watched: impl Fn() -> bool) {
        let bell = &self.0.bell;
        let guard = lock(&bell.lock);
        drop(
            bell.started
                .wait_while(guard, |()| !watched())
                .unwrap_or_else(PoisonError::into_inner),
        );
    }
}

/// Watches until dropped.
pub struct Watching(Watchers);

impl Drop for Watching {
    fn drop(&mut self) {
        self.0.0.held.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
#[path = "sync_test.rs"]
mod tests;
