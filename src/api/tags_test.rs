use axum::{
    extract::{Extension, Path},
    http::StatusCode,
    Json,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    api::tags::{attach_tag, detach_tag, tags_for_entry, update, UpdateTagRequest},
    error::AppError,
    middleware::{AuthenticatedUser, Claims},
};

async fn test_pool() -> PgPool {
    PgPool::connect(
        &std::env::var("TEST_DATABASE_URL")
            .expect("TEST_DATABASE_URL harus diset untuk menjalankan tes (lihat .env.example)"),
    )
    .await
    .unwrap()
}

fn auth() -> AuthenticatedUser {
    AuthenticatedUser(Claims {
        sub: Uuid::new_v4().to_string(),
        email: "tags-test@example.com".into(),
        role: vec!["admin".to_string()],
        scope: vec![],
        exp: u64::MAX as usize,
    })
}

async fn clean_db(pool: &PgPool) {
    sqlx::query("DELETE FROM entry_tags")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM tags").execute(pool).await.unwrap();
    sqlx::query("DELETE FROM entries")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM content_types")
        .execute(pool)
        .await
        .unwrap();
}

async fn seed_tag(pool: &PgPool, name: &str, slug: &str) -> Uuid {
    sqlx::query_scalar::<_, Uuid>("INSERT INTO tags (name, slug) VALUES ($1, $2) RETURNING id")
        .bind(name)
        .bind(slug)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn seed_entry(pool: &PgPool) -> Uuid {
    let unique = Uuid::new_v4().to_string();
    let ct_id = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO content_types (name, slug) VALUES ($1, $2) RETURNING id",
    )
    .bind(format!("ct-{unique}"))
    .bind(format!("ct-{unique}"))
    .fetch_one(pool)
    .await
    .unwrap();

    sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO entries (content_type_id, author_id, slug) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(ct_id)
    .bind(Uuid::new_v4())
    .bind(format!("entry-{unique}"))
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn test_update_tag_name_and_slug() {
    let pool = test_pool().await;
    clean_db(&pool).await;

    let id = seed_tag(&pool, "Old Name", "old-name").await;
    let result = update(
        Extension(pool.clone()),
        Path(id),
        auth(),
        Json(UpdateTagRequest {
            name: Some("New Name".into()),
            slug: Some("new-name".into()),
        }),
    )
    .await;
    assert!(result.is_ok(), "update failed: {:?}", result.err());

    let tag = result.unwrap().0;
    assert_eq!(tag.name, "New Name");
    assert_eq!(tag.slug, "new-name");

    clean_db(&pool).await;
}

#[tokio::test]
async fn test_update_tag_slug_only() {
    let pool = test_pool().await;
    clean_db(&pool).await;

    let id = seed_tag(&pool, "Keep Name", "keep-name").await;
    let tag = update(
        Extension(pool.clone()),
        Path(id),
        auth(),
        Json(UpdateTagRequest {
            name: None,
            slug: Some("fresh-slug".into()),
        }),
    )
    .await
    .unwrap()
    .0;

    assert_eq!(tag.name, "Keep Name");
    assert_eq!(tag.slug, "fresh-slug");

    clean_db(&pool).await;
}

#[tokio::test]
async fn test_update_tag_not_found() {
    let pool = test_pool().await;
    clean_db(&pool).await;

    let result = update(
        Extension(pool.clone()),
        Path(Uuid::new_v4()),
        auth(),
        Json(UpdateTagRequest {
            name: Some("Ghost".into()),
            slug: None,
        }),
    )
    .await;

    assert!(matches!(result, Err(AppError::NotFound)));

    clean_db(&pool).await;
}

#[tokio::test]
async fn test_update_tag_duplicate_slug_is_bad_request() {
    let pool = test_pool().await;
    clean_db(&pool).await;

    let _first = seed_tag(&pool, "First", "taken-slug").await;
    let second = seed_tag(&pool, "Second", "second-slug").await;
    let result = update(
        Extension(pool.clone()),
        Path(second),
        auth(),
        Json(UpdateTagRequest {
            name: None,
            slug: Some("taken-slug".into()),
        }),
    )
    .await;

    assert!(matches!(result, Err(AppError::BadRequest(_))));

    clean_db(&pool).await;
}

#[tokio::test]
async fn test_update_tag_empty_name_is_bad_request() {
    let pool = test_pool().await;
    clean_db(&pool).await;

    let id = seed_tag(&pool, "Valid", "valid").await;
    let result = update(
        Extension(pool.clone()),
        Path(id),
        auth(),
        Json(UpdateTagRequest {
            name: Some("   ".into()),
            slug: None,
        }),
    )
    .await;

    assert!(matches!(result, Err(AppError::BadRequest(_))));

    clean_db(&pool).await;
}

#[tokio::test]
async fn test_attach_detach_and_tags_for_entry_are_idempotent() {
    let pool = test_pool().await;
    clean_db(&pool).await;

    let entry_id = seed_entry(&pool).await;
    let alpha = seed_tag(&pool, "Alpha", "alpha").await;
    let beta = seed_tag(&pool, "Beta", "beta").await;

    for tag_id in [alpha, beta] {
        let status = attach_tag(Extension(pool.clone()), Path((entry_id, tag_id)), auth())
            .await
            .unwrap();
        assert_eq!(status, StatusCode::NO_CONTENT);

        // Re-attaching must not error or duplicate the row.
        attach_tag(Extension(pool.clone()), Path((entry_id, tag_id)), auth())
            .await
            .unwrap();
    }

    let attached = tags_for_entry(&pool, entry_id).await.unwrap();
    assert_eq!(attached.len(), 2);
    assert_eq!(attached[0].slug, "alpha");
    assert_eq!(attached[1].slug, "beta");

    let status = detach_tag(Extension(pool.clone()), Path((entry_id, alpha)), auth())
        .await
        .unwrap();
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Detaching an already detached tag is a no-op.
    detach_tag(Extension(pool.clone()), Path((entry_id, alpha)), auth())
        .await
        .unwrap();

    let attached = tags_for_entry(&pool, entry_id).await.unwrap();
    assert_eq!(attached.len(), 1);
    assert_eq!(attached[0].slug, "beta");

    clean_db(&pool).await;
}

#[tokio::test]
async fn test_attach_missing_tag_is_not_found() {
    let pool = test_pool().await;
    clean_db(&pool).await;

    let entry_id = seed_entry(&pool).await;
    let result = attach_tag(
        Extension(pool.clone()),
        Path((entry_id, Uuid::new_v4())),
        auth(),
    )
    .await;

    assert!(matches!(result, Err(AppError::NotFound)));

    clean_db(&pool).await;
}
