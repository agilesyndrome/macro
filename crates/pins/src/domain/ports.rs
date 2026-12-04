//! Persistence contract for legacy pins.

use std::future::Future;

use super::models::{PinEntry, PinOrder};

/// User-scoped pin persistence.
pub trait PinRepository: Send + Sync + 'static {
    /// Insert a pin or refresh its timestamp without replacing its index.
    fn upsert_pin(
        &self,
        user_id: &str,
        pinned_item_id: &str,
        pinned_item_type: &str,
        pin_index: i32,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Return existing pinned entities in ascending pin order.
    fn get_pins(
        &self,
        user_id: &str,
    ) -> impl Future<Output = anyhow::Result<Vec<PinEntry>>> + Send;

    /// Remove a user's pin; a missing pin is a successful no-op.
    fn remove_pin(
        &self,
        user_id: &str,
        pinned_item_id: &str,
        pinned_item_type: &str,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Update existing pin indices atomically for the specified user.
    fn reorder_pins(
        &self,
        user_id: &str,
        pins: Vec<PinOrder>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;
}
