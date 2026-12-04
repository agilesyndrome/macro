use crate::model::response::pin::GetPinsResponse;
use crate::{
    api::context::{ApiContext, AuthorizationService},
    model::response::pin::UserPinsResponse,
};
use axum::extract::State;
use axum::{http::StatusCode, response::IntoResponse};
use macro_authorization::{MacroAuthorizationExtractor, UserOrInternal};
use model::response::{GenericErrorResponse, GenericResponse};

/// Gets the users pinned items
#[utoipa::path(
        get,
        path = "/pins",
        responses(
            (status = 200, body=GetPinsResponse),
            (status = 401, body=GenericErrorResponse),
            (status = 500, body=GenericErrorResponse),
        )
    )]
#[tracing::instrument(skip(ctx, user), fields(user_id=?user.authorization.user.macro_user_id))]
pub async fn get_pins_handler(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
) -> impl IntoResponse {
    let pins = match ctx.pins.get_pins(
        user.authorization.user.macro_user_id.as_ref(),
    )
    .await
    {
        Ok(pins) => pins,
        Err(err) => {
            tracing::error!(error=?err, user_id=?user.authorization.user.macro_user_id, "failed to get users pinned items");
            return GenericResponse::builder()
                .message("failed to get pins")
                .is_error(true)
                .send(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    let pins = match pins.into_iter().map(map_pin).collect::<anyhow::Result<Vec<_>>>() {
        Ok(pins) => pins,
        Err(err) => {
            tracing::error!(error=?err, user_id=?user.authorization.user.macro_user_id, "failed to get users pinned items");
            return GenericResponse::builder()
                .message("failed to get pins")
                .is_error(true)
                .send(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    let response_data = UserPinsResponse { recent: pins };

    GenericResponse::builder()
        .data(&response_data)
        .send(StatusCode::OK)
}

fn map_pin(pin: pins::domain::models::PinEntry) -> anyhow::Result<model::pin::PinnedItem> {
    use model::{
        activity::map_item::{map_chat_item, map_document_item},
        item::{Item, map_item::map_project_item},
    };
    use pins::domain::models::PinKind;

    // Preserve the legacy API response and reuse existing metadata mapping.
    let item = match pin.kind {
        PinKind::Document {
            document_version_id,
            sha,
            file_type,
            document_family_id,
            branched_from_id,
            branched_from_version_id,
            sub_type,
            is_completed,
        } => Item::Document(map_document_item(
            pin.id,
            pin.user_id,
            document_version_id,
            pin.name,
            pin.created_at,
            pin.updated_at,
            sha,
            file_type,
            document_family_id,
            branched_from_id,
            branched_from_version_id,
            pin.project_id,
            sub_type,
            is_completed,
        )?),
        PinKind::Chat { is_persistent } => Item::Chat(map_chat_item(
            pin.id,
            pin.user_id,
            pin.name,
            pin.created_at,
            pin.updated_at,
            pin.project_id,
            is_persistent,
        )?),
        PinKind::Project => Item::Project(map_project_item(
            pin.id,
            pin.user_id,
            pin.name,
            pin.created_at,
            pin.updated_at,
            None,
            pin.project_id,
        )?),
    };

    Ok(model::pin::PinnedItem {
        pin_index: pin.pin_index,
        activity: item.clone(),
        item,
    })
}
