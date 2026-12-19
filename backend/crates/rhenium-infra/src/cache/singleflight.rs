use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex},
};

use rhenium_core::{AppError, AppResult, ErrorCode};
use tokio::{sync::watch, time::Instant};

use super::{
    locked::unavailable,
    metrics::{CacheCounter, CacheMetrics},
};

pub(super) struct FlightWait<'a> {
    pub deadline: Instant,
    pub tag: &'a str,
    pub metrics: &'a CacheMetrics,
}

impl FlightWait<'_> {
    pub fn waiting(&self) {
        self.metrics.count(CacheCounter::LockWait, self.tag);
    }

    pub fn timed_out(&self) -> AppError {
        self.metrics.count(CacheCounter::LockTimeout, self.tag);
        unavailable()
    }
}

type SharedFlightResult = Result<String, Arc<AppError>>;

#[derive(Default)]
pub(super) struct FlightTable {
    flights: Mutex<HashMap<String, Arc<Flight>>>,
}

struct Flight {
    result: watch::Sender<Option<SharedFlightResult>>,
}

impl Flight {
    fn new() -> Self {
        let (result, _) = watch::channel(None);
        Self { result }
    }

    fn complete(&self, result: SharedFlightResult) {
        self.result.send_replace(Some(result));
    }

    async fn wait(&self) -> AppResult<String> {
        let mut receiver = self.result.subscribe();
        loop {
            let result = receiver.borrow_and_update().clone();
            if let Some(result) = result {
                return result.map_err(clone_app_error);
            }
            receiver.changed().await.map_err(AppError::internal)?;
        }
    }
}

impl FlightTable {
    pub(super) async fn run<Fut>(
        &self,
        key: String,
        wait: &FlightWait<'_>,
        operation: Fut,
    ) -> AppResult<String>
    where
        Fut: Future<Output = AppResult<String>>,
    {
        let (flight, is_leader) = {
            let mut flights = self.flights.lock().map_err(AppError::internal)?;
            if let Some(flight) = flights.get(&key) {
                (Arc::clone(flight), false)
            } else {
                let flight = Arc::new(Flight::new());
                flights.insert(key.clone(), Arc::clone(&flight));
                (flight, true)
            }
        };
        if !is_leader {
            wait.waiting();
            return tokio::time::timeout_at(wait.deadline, flight.wait())
                .await
                .map_err(|_| wait.timed_out())?;
        }

        let mut cleanup = FlightCleanup {
            table: self,
            key,
            flight: Arc::clone(&flight),
            active: true,
        };
        cleanup.complete(operation.await)
    }

    fn remove(&self, key: &str, flight: &Arc<Flight>) {
        let mut flights = self
            .flights
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if flights
            .get(key)
            .is_some_and(|current| Arc::ptr_eq(current, flight))
        {
            flights.remove(key);
        }
    }
}

struct FlightCleanup<'a> {
    table: &'a FlightTable,
    key: String,
    flight: Arc<Flight>,
    active: bool,
}

impl FlightCleanup<'_> {
    fn complete(&mut self, result: AppResult<String>) -> AppResult<String> {
        let result = result.map_err(Arc::new);
        self.table.remove(&self.key, &self.flight);
        self.flight.complete(result.clone());
        self.active = false;
        result.map_err(clone_app_error)
    }
}

impl Drop for FlightCleanup<'_> {
    fn drop(&mut self) {
        if self.active {
            self.table.remove(&self.key, &self.flight);
            self.flight.complete(Err(Arc::new(AppError::biz(
                ErrorCode::ServiceUnavailable,
                "local cache loader was cancelled",
            ))));
        }
    }
}

fn clone_app_error(error: Arc<AppError>) -> AppError {
    match error.as_ref() {
        AppError::Business {
            code,
            message,
            details: Some(details),
        } => AppError::biz_with_details(*code, message.clone(), details.clone()),
        AppError::Business {
            code,
            message,
            details: None,
        } => AppError::biz(*code, message.clone()),
        AppError::Internal(message) => AppError::internal(message.clone()),
    }
}

#[cfg(test)]
#[path = "singleflight_tests.rs"]
mod tests;
