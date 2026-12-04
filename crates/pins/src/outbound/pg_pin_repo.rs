//! PostgreSQL implementation of the legacy pin repository.

use anyhow::Context;
use document_sub_type::DocumentSubType;
use sqlx::{Pool, Postgres};
use system_properties::{StatusOption, SystemPropertyKey};

use crate::domain::{
    models::{PinEntry, PinKind, PinOrder},
    ports::PinRepository,
};

/// PostgreSQL-backed legacy pin repository.
#[derive(Clone)]
pub struct PgPinRepository {
    db: Pool<Postgres>,
}

impl PgPinRepository {
    pub fn new(db: Pool<Postgres>) -> Self {
        Self { db }
    }
}

impl PinRepository for PgPinRepository {
    #[tracing::instrument(skip(self))]
    async fn upsert_pin(
        &self,
        user_id: &str,
        pinned_item_id: &str,
        pinned_item_type: &str,
        pin_index: i32,
    ) -> anyhow::Result<()> {
        sqlx::query!(
            r#"
        INSERT INTO "Pin" ("userId", "pinnedItemId", "pinnedItemType", "pinIndex", "createdAt", "updatedAt")
        VALUES ($1, $2, $3, $4, NOW(), NOW())
        ON CONFLICT ("userId", "pinnedItemId", "pinnedItemType") DO UPDATE
        SET "updatedAt" = NOW();
        "#,
            user_id,
            pinned_item_id,
            pinned_item_type,
            pin_index,
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    #[tracing::instrument(skip(self))]
    async fn get_pins(&self, user_id: &str) -> anyhow::Result<Vec<PinEntry>> {
        let total_pins = sqlx::query!(
            r#"
        SELECT COUNT(*) as "count"
        FROM "Pin"
        WHERE "userId" = $1
        "#,
            user_id,
        )
        .fetch_one(&self.db)
        .await?
        .count
        .unwrap_or(0);

        if total_pins == 0 {
            return Ok(vec![]);
        }

        let status_property_id = SystemPropertyKey::STATUS_UUID;
        let completed_option_id = StatusOption::COMPLETED_UUID.to_string();

        let result: Vec<PinEntry> = sqlx::query!(
            r#"
    WITH PinnedItems AS (
        SELECT
            p."pinnedItemId" as pin_item_id,
            p."pinnedItemType" as pin_item_type,
            p."pinIndex" as pin_index
        FROM "Pin" p
        WHERE p."userId" = $1
    ), Combined AS (
        SELECT
            'document' as "item_type!",
            d.id as "id!",
            CAST(COALESCE(di.id, db.id) as TEXT) as "document_version_id",
            d.owner as "user_id!",
            d.name as "name!",
            d."branchedFromId" as "branched_from_id",
            d."branchedFromVersionId" as "branched_from_version_id",
            d."documentFamilyId" as "document_family_id",
            d."fileType" as "file_type",
            d."createdAt"::timestamptz as "created_at",
            d."updatedAt"::timestamptz as "updated_at",
            d."projectId" as "project_id",
            di.sha as "sha",
            NULL as "is_persistent",
            dt.sub_type as "sub_type?: DocumentSubType",
            pi.pin_index as "pin_index",
            CASE 
                WHEN dt.sub_type = 'task' 
                    AND ep_status.values->'value' ? $2
                THEN true 
                WHEN dt.sub_type = 'task'
                THEN false
                ELSE NULL 
            END as "is_completed"
        FROM "Document" d
        LEFT JOIN document_sub_type dt ON dt.document_id = d.id
        LEFT JOIN entity_properties ep_status 
            ON dt.sub_type = 'task'
            AND ep_status.entity_id = d.id 
            AND ep_status.entity_type = 'TASK'
            AND ep_status.property_definition_id = $3
        INNER JOIN PinnedItems pi ON pi.pin_item_id = d.id AND pi.pin_item_type = 'document'
        LEFT JOIN LATERAL (
            SELECT
                b.id
            FROM
                "DocumentBom" b
            WHERE
                b."documentId" = d.id
            ORDER BY
                b."createdAt" DESC
            LIMIT 1
        ) db ON true
        LEFT JOIN LATERAL (
            SELECT
                i.id,
                i."documentId",
                i."sha",
                i."createdAt",
                i."updatedAt"
            FROM
                "DocumentInstance" i
            WHERE
                i."documentId" = d.id
            ORDER BY
                i."updatedAt" DESC
            LIMIT 1
        ) di ON true
        UNION ALL
        SELECT
            'chat' as "item_type!",
            c.id as "id!",
            NULL as "document_version_id",
            c."userId" as "user_id!",
            c.name as "name!",
            NULL as "branched_from_id",
            NULL as "branched_from_version_id",
            NULL as "document_family_id",
            NULL as "file_type",
            c."createdAt"::timestamptz as "created_at",
            c."updatedAt"::timestamptz as "updated_at",
            c."projectId" as "project_id",
            NULL as "sha",
            c."isPersistent" as "is_persistent",
            NULL as sub_type,
            pi.pin_index as "pin_index",
            NULL as "is_completed"
        FROM "Chat" c
        INNER JOIN PinnedItems pi ON pi.pin_item_id = c.id AND pi.pin_item_type = 'chat'
        UNION ALL
        SELECT
            'project' as "item_type!",
            p.id as "id!",
            NULL as "document_version_id",
            p."userId" as "user_id!",
            p.name as "name!",
            NULL as "branched_from_id",
            NULL as "branched_from_version_id",
            NULL as "document_family_id",
            NULL as "file_type",
            p."createdAt"::timestamptz as "created_at",
            p."updatedAt"::timestamptz as "updated_at",
            p."parentId" as "project_id",
            NULL as "sha",
            NULL as "is_persistent",
            NULL as sub_type,
            pi.pin_index as "pin_index",
            NULL as "is_completed"
        FROM "Project" p
        INNER JOIN PinnedItems pi ON pi.pin_item_id = p.id AND pi.pin_item_type = 'project'
    )
    SELECT * FROM Combined
    ORDER BY pin_index ASC
    "#,
            user_id,
            completed_option_id,
            status_property_id,
        )
        .try_map(|r| {
            let pin_index: i32 =
                r.pin_index
                    .context("pin index is present")
                    .map_err(|e| sqlx::Error::TypeNotFound {
                        type_name: e.to_string(),
                    })?;
            let kind = match r.item_type.as_ref() {
                "document" => PinKind::Document {
                    document_version_id: r.document_version_id,
                    sha: r.sha,
                    file_type: r.file_type,
                    document_family_id: r.document_family_id,
                    branched_from_id: r.branched_from_id,
                    branched_from_version_id: r.branched_from_version_id,
                    sub_type: r.sub_type,
                    is_completed: r.is_completed,
                },
                "chat" => PinKind::Chat {
                    is_persistent: r.is_persistent,
                },
                "project" => PinKind::Project,
                _ => {
                    return Err(sqlx::Error::TypeNotFound {
                        type_name: r.item_type,
                    });
                }
            };

            Ok(PinEntry {
                pin_index,
                id: r.id,
                user_id: r.user_id,
                name: r.name,
                created_at: r.created_at,
                updated_at: r.updated_at,
                project_id: r.project_id,
                kind,
            })
        })
        .fetch_all(&self.db)
        .await?;

        Ok(result)
    }

    #[tracing::instrument(skip(self))]
    async fn remove_pin(
        &self,
        user_id: &str,
        pinned_item_id: &str,
        pinned_item_type: &str,
    ) -> anyhow::Result<()> {
        sqlx::query!(
            r#"
        DELETE FROM "Pin" WHERE "userId" = $1 AND "pinnedItemId" = $2 AND "pinnedItemType" = $3
        "#,
            user_id,
            pinned_item_id,
            pinned_item_type,
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    #[tracing::instrument(skip(self))]
    #[allow(clippy::disallowed_methods, reason = "legacy code. fix later")]
    async fn reorder_pins(
        &self,
        user_id: &str,
        pins: Vec<PinOrder>,
    ) -> anyhow::Result<()> {
        if pins.is_empty() {
            tracing::trace!("no pins to reorder");
            return Ok(());
        }
        let pinned_item_ids: Vec<&str> = pins.iter().map(|pin| pin.pinned_item_id.as_str()).collect();
        let pinned_item_types: Vec<&str> = pins
            .iter()
            .map(|pin| pin.pinned_item_type.as_str())
            .collect();
        let pin_indices: Vec<i32> = pins.iter().map(|pin| pin.pin_index).collect();

        sqlx::query(
            r#"
        UPDATE "Pin"
        SET "pinIndex" = data."pinIndex", "updatedAt" = NOW()
        FROM (
            SELECT
                unnest($1::text[]) AS "pinnedItemId",
                unnest($2::text[]) AS "pinnedItemType",
                unnest($3::int[]) AS "pinIndex"
        ) AS data
        WHERE
            "Pin"."userId" = $4
            AND "Pin"."pinnedItemId" = data."pinnedItemId"
            AND "Pin"."pinnedItemType" = data."pinnedItemType"
        "#,
        )
        .bind(&pinned_item_ids)
        .bind(&pinned_item_types)
        .bind(&pin_indices)
        .bind(user_id)
        .execute(&self.db)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::{Pool, Postgres};

    #[sqlx::test(migrations = "../macro_db_client/migrations", fixtures(path = "../../../macro_db_client/fixtures", scripts("basic_pinned_document")))]
    async fn test_upsert_pin(pool: Pool<Postgres>) {
        PgPinRepository::new(pool.clone()).upsert_pin(
            "macro|user@user.com",
            "document-one",
            "document",
            0,
        )
        .await
        .unwrap();

        let time = sqlx::query!(
            r#"
            SELECT "createdAt", "updatedAt" FROM "Pin" WHERE "userId" = $1 AND "pinnedItemId" = $2 and "pinnedItemType" = $3
            "#,
            "macro|user@user.com",
            "document-one",
            "document",
        )
        .fetch_one(&pool.clone())
        .await
        .unwrap();

        assert_ne!(time.createdAt, time.updatedAt);

        PgPinRepository::new(pool.clone()).upsert_pin(
            "macro|user@user.com",
            "document-two",
            "document",
            0,
        )
        .await
        .unwrap();

        let time = sqlx::query!(
            r#"
            SELECT "createdAt", "updatedAt" FROM "Pin" WHERE "userId" = $1 AND "pinnedItemId" = $2 and "pinnedItemType" = $3
            "#,
            "macro|user@user.com",
            "document-two",
            "document"
        ).fetch_one(&pool.clone()).await.unwrap();

        assert_eq!(time.createdAt, time.updatedAt);
    }

    #[sqlx::test(migrations = "../macro_db_client/migrations", fixtures(path = "../../../macro_db_client/fixtures", scripts("basic_user_with_lots_of_documents")))]
    async fn test_get_pins(pool: Pool<Postgres>) {
        let pins = PgPinRepository::new(pool.clone()).get_pins("macro|user@user.com").await.unwrap();

        assert_eq!(pins.len(), 7);
        let ids: Vec<String> = pins
            .iter()
            .map(|item| item.id.clone())
            .collect();

        assert_eq!(
            ids,
            vec![
                "project-one".to_string(),
                "document-six".to_string(),
                "document-two".to_string(),
                "document-three".to_string(),
                "document-four".to_string(),
                "document-five".to_string(),
                "document-one".to_string(),
            ]
        );
    }

    #[sqlx::test(migrations = "../macro_db_client/migrations", fixtures(path = "../../../macro_db_client/fixtures", scripts("basic_user_with_lots_of_documents")))]
    async fn test_get_pins_no_pins(pool: Pool<Postgres>) {
        // document doesn't exist
        let documents = PgPinRepository::new(pool.clone()).get_pins("bad_user").await.unwrap();

        assert_eq!(documents.len(), 0);
        assert_eq!(documents, vec![]);
    }

    #[sqlx::test(migrations = "../macro_db_client/migrations", fixtures(path = "../../../macro_db_client/fixtures", scripts("basic_pinned_document")))]
    async fn test_remove_pin(pool: Pool<Postgres>) {
        // document doesn't exist
        PgPinRepository::new(pool.clone()).remove_pin(
            "macro|user@user.com",
            "document-one",
            "document",
        )
        .await
        .unwrap();

        let result = sqlx::query!(
            r#"
            SELECT "pinnedItemId" FROM "Pin" WHERE "userId" = $1 AND "pinnedItemId" = $2 AND "pinnedItemType" = $3
            "#,
            "macro|user@user.com",
            "document-one",
            "document",
        )
        .fetch_one(&pool.clone())
        .await;

        assert_eq!(result.is_err(), true);
        assert_eq!(
            result.err().unwrap().to_string(),
            "no rows returned by a query that expected to return at least one row"
        );

        PgPinRepository::new(pool.clone()).remove_pin(
            "macro|user@user.com",
            "document-random",
            "document",
        )
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = "../macro_db_client/migrations", fixtures(path = "../../../macro_db_client/fixtures", scripts("basic_user_with_lots_of_documents")))]
    async fn test_reorder_pins(pool: Pool<Postgres>) {
        PgPinRepository::new(pool.clone()).reorder_pins(
            "macro|user@user.com",
            vec![
                PinOrder {
                    pinned_item_id: "document-one".into(),
                    pinned_item_type: "document".into(),
                    pin_index: 0,
                },
                PinOrder {
                    pinned_item_id: "document-two".into(),
                    pinned_item_type: "document".into(),
                    pin_index: 5,
                },
                PinOrder {
                    pinned_item_id: "document-three".into(),
                    pinned_item_type: "document".into(),
                    pin_index: 4,
                },
                PinOrder {
                    pinned_item_id: "document-four".into(),
                    pinned_item_type: "document".into(),
                    pin_index: 3,
                },
                PinOrder {
                    pinned_item_id: "document-five".into(),
                    pinned_item_type: "document".into(),
                    pin_index: 2,
                },
                PinOrder {
                    pinned_item_id: "document-six".into(),
                    pinned_item_type: "document".into(),
                    pin_index: 1,
                },
            ],
        )
        .await
        .unwrap();

        let mut result = sqlx::query!(
            r#"
            SELECT "pinnedItemId" as "pinned_item_id" FROM "Pin"
            WHERE "userId" = $1
            ORDER BY "pinIndex" ASC
            "#,
            "macro|user@user.com",
        )
        .fetch_all(&pool.clone())
        .await
        .unwrap();

        let result = result
            .iter_mut()
            .map(|r| r.pinned_item_id.clone())
            .collect::<Vec<_>>();

        assert_eq!(
            result,
            vec![
                "project-one",
                "document-one",
                "document-six",
                "document-five",
                "document-four",
                "document-three",
                "document-two",
            ]
        );
    }
}
