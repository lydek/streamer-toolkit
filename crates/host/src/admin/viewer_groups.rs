//! 自訂身分組: the streamer's own viewer groups and who is in them. Admin only: the console listener has none of this.

use super::viewer_details::Changing;
use super::*;

/// A custom group for a tag or a filter. `name` is the streamer's text: render it as text. `color` is `#rrggbb`.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ViewerGroupTag {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) color: String,
}

impl From<viewers::Group> for ViewerGroupTag {
    fn from(g: viewers::Group) -> Self {
        Self {
            id: g.id,
            name: g.name,
            color: g.color,
        }
    }
}

/// `name` is the streamer's text: render it as text.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ViewerGroup {
    id: String,
    name: String,
    /// `#rrggbb`.
    color: String,
    /// Whether chat shows its tag.
    show_in_chat: bool,
    members: i64,
}

impl From<viewers::Group> for ViewerGroup {
    fn from(g: viewers::Group) -> Self {
        Self {
            id: g.id,
            name: g.name,
            color: g.color,
            show_in_chat: g.show_in_chat,
            members: g.members,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct NewViewerGroup {
    /// 1 to 20 characters.
    name: String,
    /// `#rrggbb`.
    color: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct ViewerGroupBody {
    name: String,
    color: String,
    show_in_chat: bool,
}

fn refused(e: viewers::GroupError) -> Response {
    use viewers::{GroupError, InvalidGroup};
    let (status, code) = match e {
        GroupError::Invalid(InvalidGroup::Name) => {
            (StatusCode::BAD_REQUEST, "viewers.invalid_group_name")
        }
        GroupError::Invalid(InvalidGroup::Color) => {
            (StatusCode::BAD_REQUEST, "viewers.invalid_color")
        }
        GroupError::Invalid(InvalidGroup::NameTaken) => {
            (StatusCode::CONFLICT, "viewers.group_name_taken")
        }
        GroupError::Invalid(InvalidGroup::Full) => {
            (StatusCode::CONFLICT, "viewers.too_many_groups")
        }
        GroupError::NotFound => (StatusCode::NOT_FOUND, "viewers.group_not_found"),
        GroupError::Storage(e) => return viewer_list::storage_error(e),
    };
    error(status, code)
}

pub(crate) fn routes(
    db: sqlx::SqlitePool,
    bus: Arc<toolkit_core::bus::EventBus>,
    chat_roles: crate::chat_roles::ChatRoles,
) -> Router {
    Router::new()
        .route(
            "/api/admin/viewers/groups",
            get(list_viewer_groups).post(add_viewer_group),
        )
        .route(
            "/api/admin/viewers/groups/{group_id}",
            put(set_viewer_group).delete(delete_viewer_group),
        )
        .route(
            "/api/admin/viewers/{twitch_user_id}/groups/{group_id}",
            put(join_viewer_group).delete(leave_viewer_group),
        )
        .with_state(Changing {
            db,
            bus,
            chat_roles,
        })
}

/// Oldest first.
#[utoipa::path(
    get,
    path = "/api/admin/viewers/groups",
    tag = "admin",
    responses(
        (status = 200, body = Vec<ViewerGroup>),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
    )
)]
async fn list_viewer_groups(State(s): State<Changing>) -> Response {
    match viewers::groups(&s.db).await {
        Ok(groups) => Json(
            groups
                .into_iter()
                .map(ViewerGroup::from)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(e) => viewer_list::storage_error(e),
    }
}

#[utoipa::path(
    post,
    path = "/api/admin/viewers/groups",
    tag = "admin",
    request_body = NewViewerGroup,
    responses(
        (status = 201, body = ViewerGroup),
        (status = 400, description = "`viewers.invalid_group_name` or `viewers.invalid_color`", body = ErrorBody),
        (status = 409, description = "`viewers.group_name_taken` or `viewers.too_many_groups`", body = ErrorBody),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
    )
)]
async fn add_viewer_group(State(s): State<Changing>, Json(body): Json<NewViewerGroup>) -> Response {
    match viewers::create_group(&s.db, &body.name, &body.color).await {
        Ok(group) => {
            s.announce().await;
            (StatusCode::CREATED, Json(ViewerGroup::from(group))).into_response()
        }
        Err(e) => refused(e),
    }
}

#[utoipa::path(
    put,
    path = "/api/admin/viewers/groups/{group_id}",
    tag = "admin",
    params(("group_id" = String, Path)),
    request_body = ViewerGroupBody,
    responses(
        (status = 204),
        (status = 400, description = "`viewers.invalid_group_name` or `viewers.invalid_color`", body = ErrorBody),
        (status = 404, description = "`viewers.group_not_found`", body = ErrorBody),
        (status = 409, description = "`viewers.group_name_taken`", body = ErrorBody),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
    )
)]
async fn set_viewer_group(
    State(s): State<Changing>,
    Path(id): Path<String>,
    Json(body): Json<ViewerGroupBody>,
) -> Response {
    match viewers::update_group(&s.db, &id, &body.name, &body.color, body.show_in_chat).await {
        Ok(()) => {
            s.announce().await;
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => refused(e),
    }
}

/// The viewers in it stay.
#[utoipa::path(
    delete,
    path = "/api/admin/viewers/groups/{group_id}",
    tag = "admin",
    params(("group_id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`viewers.group_not_found`", body = ErrorBody),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
    )
)]
async fn delete_viewer_group(State(s): State<Changing>, Path(id): Path<String>) -> Response {
    match viewers::delete_group(&s.db, &id).await {
        Ok(true) => {
            s.announce().await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => refused(viewers::GroupError::NotFound),
        Err(e) => viewer_list::storage_error(e),
    }
}

async fn membership(s: Changing, viewer: &str, group: &str, member: bool) -> Response {
    match viewers::set_member(&s.db, group, viewer, member).await {
        Ok(true) => {
            s.announce().await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "viewers.group_not_found"),
        Err(e) => viewer_list::storage_error(e),
    }
}

#[utoipa::path(
    put,
    path = "/api/admin/viewers/{twitch_user_id}/groups/{group_id}",
    tag = "admin",
    params(("twitch_user_id" = String, Path), ("group_id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`viewers.group_not_found`: no such group, or no such viewer", body = ErrorBody),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
    )
)]
async fn join_viewer_group(
    State(s): State<Changing>,
    Path((viewer, group)): Path<(String, String)>,
) -> Response {
    membership(s, &viewer, &group, true).await
}

#[utoipa::path(
    delete,
    path = "/api/admin/viewers/{twitch_user_id}/groups/{group_id}",
    tag = "admin",
    params(("twitch_user_id" = String, Path), ("group_id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`viewers.group_not_found`: no such group, or no such viewer", body = ErrorBody),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
    )
)]
async fn leave_viewer_group(
    State(s): State<Changing>,
    Path((viewer, group)): Path<(String, String)>,
) -> Response {
    membership(s, &viewer, &group, false).await
}
