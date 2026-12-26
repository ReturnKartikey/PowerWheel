pub mod app;
pub mod audio;
pub mod engines;
pub mod jobs;
pub mod jump_list;
pub mod models;
pub mod operations;
pub mod paths;
pub mod pdf_annotate;
pub mod platform;
pub mod settings;
pub mod ui;
pub mod updater;

use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Acquires a mutex guard, recovering cleanly if a previous holder panicked.
pub fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Acquires a read guard on an `RwLock`, recovering cleanly if poisoned.
pub fn read_or_recover<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|e| e.into_inner())
}

/// Acquires a write guard on an `RwLock`, recovering cleanly if poisoned.
pub fn write_or_recover<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(|e| e.into_inner())
}
