use crate::{error::AppError, middleware::AuthenticatedUser, models::Tag};
use axum::{
    extract::{Extension, Path},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct CreateTagRequest {
    pub name: String,
    pub slug: String,
}

pub async fn create(
    Extension(pool): Extension<PgPool>,
    AuthenticatedUser(_claims): AuthenticatedUser,
    Json(req): Json<CreateTagRequest>,
) -> Result<Json<Tag>, AppError> {
    let tag = sqlx::query_as::<_, Tag>("INSERT INTO tags (name, slug) VALUES ($1, $2) RETURNING *")
        .bind(&req.name)
        .bind(&req.slug)
        .fetch_one(&pool)
        .await?;

    Ok(Json(tag))
}

pub async fn list(Extension(pool): Extension<PgPool>) -> Result<Json<Vec<Tag>>, AppError> {
    let tags = sqlx::query_as::<_, Tag>("SELECT * FROM tags ORDER BY name")
        .fetch_all(&pool)
        .await?;

    Ok(Json(tags))
}

pub async fn delete(
    Extension(pool): Extension<PgPool>,
    Path(id): Path<Uuid>,
    AuthenticatedUser(_claims): AuthenticatedUser,
) -> Result<StatusCode, AppError> {
    let result = sqlx::query("DELETE FROM tags WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct UpdateTagRequest {
    pub name: Option<String>,
    pub slug: Option<String>,
}

/// Maps unique-constraint violations on tags to a 400, leaving other DB errors intact.
fn map_tag_write_error(err: sqlx::Error) -> AppError {
    match &err {
        sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
            AppError::BadRequest("A tag with that name or slug already exists".to_string())
        }
        _ => AppError::Database(err),
    }
}

/// PUT /tags/{id} — partial update of name and/or slug.
/// Returns 404 if the tag does not exist, 400 for empty values or name/slug conflicts.
pub async fn update(
    Extension(pool): Extension<PgPool>,
    Path(id): Path<Uuid>,
    AuthenticatedUser(_claims): AuthenticatedUser,
    Json(req): Json<UpdateTagRequest>,
) -> Result<Json<Tag>, AppError> {
    if let Some(name) = &req.name {
        if name.trim().is_empty() {
            return Err(AppError::BadRequest(
                "Tag name must not be empty".to_string(),
            ));
        }
    }
    if let Some(slug) = &req.slug {
        if slug.trim().is_empty() {
            return Err(AppError::BadRequest(
                "Tag slug must not be empty".to_string(),
            ));
        }
    }

    let tag = sqlx::query_as::<_, Tag>(
        "UPDATE tags
         SET name = COALESCE($1, name),
             slug = COALESCE($2, slug)
         WHERE id = $3
         RETURNING id, name, slug",
    )
    .bind(req.name)
    .bind(req.slug)
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(map_tag_write_error)?
    .ok_or(AppError::NotFound)?;

    Ok(Json(tag))
}

/// POST /entries/{entry_id}/tags/{tag_id} — idempotent tag assignment.
/// Re-attaching an already attached tag is a no-op (ON CONFLICT DO NOTHING).
/// Missing entry/tag yields 404 via the FK violation; repeated calls return 204.
pub async fn attach_tag(
    Extension(pool): Extension<PgPool>,
    Path((entry_id, tag_id)): Path<(Uuid, Uuid)>,
    AuthenticatedUser(_claims): AuthenticatedUser,
) -> Result<StatusCode, AppError> {
    match sqlx::query(
        "INSERT INTO entry_tags (entry_id, tag_id)
         VALUES ($1, $2)
         ON CONFLICT (entry_id, tag_id) DO NOTHING",
    )
    .bind(entry_id)
    .bind(tag_id)
    .execute(&pool)
    .await
    {
        Ok(_) => Ok(StatusCode::NO_CONTENT),
        Err(sqlx::Error::Database(db_err)) if db_err.is_foreign_key_violation() => {
            Err(AppError::NotFound)
        }
        Err(err) => Err(AppError::Database(err)),
    }
}

/// DELETE /entries/{entry_id}/tags/{tag_id} — idempotent tag removal.
/// Detaching a tag that is not attached is a no-op and still returns 204.
pub async fn detach_tag(
    Extension(pool): Extension<PgPool>,
    Path((entry_id, tag_id)): Path<(Uuid, Uuid)>,
    AuthenticatedUser(_claims): AuthenticatedUser,
) -> Result<StatusCode, AppError> {
    sqlx::query("DELETE FROM entry_tags WHERE entry_id = $1 AND tag_id = $2")
        .bind(entry_id)
        .bind(tag_id)
        .execute(&pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Tags attached to an entry, ordered by name.
/// Intended to be called from `entries::get` before it builds its response.
pub async fn tags_for_entry(pool: &PgPool, entry_id: Uuid) -> Result<Vec<Tag>, AppError> {
    let tags = sqlx::query_as::<_, Tag>(
        "SELECT t.id, t.name, t.slug
         FROM tags t
         INNER JOIN entry_tags et ON et.tag_id = t.id
         WHERE et.entry_id = $1
         ORDER BY t.name, t.id",
    )
    .bind(entry_id)
    .fetch_all(pool)
    .await?;

    Ok(tags)
}
