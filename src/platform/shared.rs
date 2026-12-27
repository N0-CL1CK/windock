//! Estado de um serviço, escrito em segundo plano e lido pela interface.

use std::sync::Mutex;

pub struct Shared<T>(Mutex<T>);

impl<T: Clone + PartialEq> Shared<T> {
    pub const fn new(value: T) -> Self {
        Self(Mutex::new(value))
    }

    pub fn get(&self) -> T {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Guarda o valor e, se ele mudou, pede para a interface redesenhar.
    pub fn set(&self, value: T) {
        let mut current = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if *current != value {
            *current = value;
            drop(current);
            crate::ui::post_wake();
        }
    }
}
