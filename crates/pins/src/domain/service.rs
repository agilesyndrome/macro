//! Legacy pin use cases.

use super::{
    models::{PinEntry, PinOrder},
    ports::PinRepository,
};

/// Pin operations after the caller has performed existing access extraction.
#[derive(Clone)]
pub struct PinService<R> {
    repo: R,
}

impl<R: PinRepository> PinService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    pub async fn upsert_pin(
        &self,
        user_id: &str,
        pinned_item_id: &str,
        pinned_item_type: &str,
        pin_index: i32,
    ) -> anyhow::Result<()> {
        self.repo
            .upsert_pin(user_id, pinned_item_id, pinned_item_type, pin_index)
            .await
    }

    pub async fn get_pins(&self, user_id: &str) -> anyhow::Result<Vec<PinEntry>> {
        self.repo.get_pins(user_id).await
    }

    pub async fn remove_pin(
        &self,
        user_id: &str,
        pinned_item_id: &str,
        pinned_item_type: &str,
    ) -> anyhow::Result<()> {
        self.repo
            .remove_pin(user_id, pinned_item_id, pinned_item_type)
            .await
    }

    pub async fn reorder_pins(&self, user_id: &str, pins: Vec<PinOrder>) -> anyhow::Result<()> {
        // An empty reorder never needs a database round trip.
        if pins.is_empty() {
            return Ok(());
        }

        self.repo.reorder_pins(user_id, pins).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct RecordingRepo {
        reordered: Arc<Mutex<Vec<(String, Vec<PinOrder>)>>>,
    }

    impl PinRepository for RecordingRepo {
        async fn upsert_pin(&self, _: &str, _: &str, _: &str, _: i32) -> anyhow::Result<()> {
            unreachable!("not used by reorder tests")
        }

        async fn get_pins(&self, _: &str) -> anyhow::Result<Vec<PinEntry>> {
            unreachable!("not used by reorder tests")
        }

        async fn remove_pin(&self, _: &str, _: &str, _: &str) -> anyhow::Result<()> {
            unreachable!("not used by reorder tests")
        }

        async fn reorder_pins(&self, user_id: &str, pins: Vec<PinOrder>) -> anyhow::Result<()> {
            self.reordered.lock().unwrap().push((user_id.to_owned(), pins));
            Ok(())
        }
    }

    #[tokio::test]
    async fn empty_reorder_skips_repository() {
        let repo = RecordingRepo::default();
        let service = PinService::new(repo.clone());
        service.reorder_pins("user-one", vec![]).await.unwrap();
        assert!(repo.reordered.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn reorder_preserves_user_and_indices() {
        let repo = RecordingRepo::default();
        let service = PinService::new(repo.clone());
        let pins = vec![
            PinOrder {
                pinned_item_id: "document-one".into(),
                pinned_item_type: "document".into(),
                pin_index: 4,
            },
            PinOrder {
                pinned_item_id: "chat-one".into(),
                pinned_item_type: "chat".into(),
                pin_index: 1,
            },
        ];
        service.reorder_pins("user-one", pins.clone()).await.unwrap();
        assert_eq!(*repo.reordered.lock().unwrap(), vec![("user-one".into(), pins)]);
    }
}
