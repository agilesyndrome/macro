//! Models independent of database and HTTP types.

use chrono::{DateTime, Utc};
use document_sub_type::DocumentSubType;

/// An update to the ordering of an existing pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinOrder {
    pub pinned_item_id: String,
    pub pinned_item_type: String,
    pub pin_index: i32,
}

/// A pinned entity with current display metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinEntry {
    pub pin_index: i32,
    pub id: String,
    pub user_id: String,
    pub name: String,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub project_id: Option<String>,
    pub kind: PinKind,
}

/// Metadata specific to the kind of pinned entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinKind {
    Document {
        document_version_id: Option<String>,
        sha: Option<String>,
        file_type: Option<String>,
        document_family_id: Option<i64>,
        branched_from_id: Option<String>,
        branched_from_version_id: Option<i64>,
        sub_type: Option<DocumentSubType>,
        is_completed: Option<bool>,
    },
    Chat {
        is_persistent: Option<bool>,
    },
    Project,
}
