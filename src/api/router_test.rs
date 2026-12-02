//! Tes level HTTP: membangun Router seperti `main.rs` lalu memanggilnya lewat
//! `oneshot`. Tes ini yang menangkap masalah wiring extension (handler menarik
//! `Extension<Arc<PgPool>>` sementara router menyuntik `Extension<PgPool>`).

use axum::{
    body::Body,
    extract::Extension,
    http::{Request, StatusCode},
    middleware,
    routing::get,
    Router,
};
use sqlx::PgPool;
use std::sync::{Arc, RwLock};
use tower::ServiceExt;

use crate::{api, config::Config, middleware::jwt::role_allowed, middleware::AuthState};

fn test_database_url() -> String {
    std::env::var("TEST_DATABASE_URL")
        .expect("TEST_DATABASE_URL harus diset untuk menjalankan tes (lihat .env.example)")
}

fn test_config() -> Arc<Config> {
    Arc::new(Config {
        database_url: test_database_url(),
        iam_url: "http://localhost:3001".into(),
        iam_jwks_url: "http://localhost:3001/jwks".into(),
        iam_profile_path: "/api/users/me".into(),
        iam_app_slug: None,
        jwt_issuer: None,
        jwt_audience: None,
        mutating_roles: vec!["admin".to_string()],
        minio_endpoint: "localhost:9000".into(),
        minio_access_key: None,
        minio_secret_key: None,
        minio_bucket: "granate-media".into(),
        port: 4004,
        salak_url: "http://localhost:4002".into(),
        cors_allowed_origins: vec![],
    })
}

async fn test_pool() -> PgPool {
    PgPool::connect(&test_database_url()).await.unwrap()
}

/// Router tanpa middleware auth — dipakai untuk menguji wiring extension.
fn app_without_auth(pool: Arc<PgPool>, config: Arc<Config>) -> Router {
    Router::new()
        .route("/health", get(api::health::handler))
        .route("/p/{slug}", get(api::public::product_page))
        .route("/blog/{slug}", get(api::public::blog_post))
        .route("/sitemap.xml", get(api::public::sitemap))
        .nest("/api/v1", api::router())
        .layer(Extension(pool.clone()))
        .layer(Extension((*pool).clone()))
        .layer(Extension(config.clone()))
        .layer(Extension(config.salak_url.clone()))
}

/// Router dengan middleware auth — dipakai untuk menguji 401/403.
fn app_with_auth(pool: Arc<PgPool>, config: Arc<Config>) -> Router {
    let auth_state = Arc::new(AuthState {
        jwks: RwLock::new(jsonwebtoken::jwk::JwkSet { keys: vec![] }),
        jwks_url: config.iam_jwks_url.clone(),
        issuer: config.jwt_issuer.clone(),
        audience: config.jwt_audience.clone(),
        mutating_roles: config.mutating_roles.clone(),
    });

    let protected = api::router()
        .layer(middleware::from_fn(crate::middleware::auth_middleware))
        .layer(Extension(auth_state));

    Router::new()
        .route("/health", get(api::health::handler))
        .nest("/api/v1", protected)
        .layer(Extension(pool.clone()))
        .layer(Extension((*pool).clone()))
        .layer(Extension(config.clone()))
        .layer(Extension(config.salak_url.clone()))
}

#[tokio::test]
async fn test_products_route_does_not_fail_on_missing_extension() {
    let pool = Arc::new(test_pool().await);
    let config = test_config();
    let app = app_without_auth(pool, config);

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/products")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_ne!(
        response.status(),
        StatusCode::INTERNAL_SERVER_ERROR,
        "router harus menyuntik extension yang sama dengan yang diminta handler"
    );
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_protected_route_requires_token() {
    let pool = Arc::new(test_pool().await);
    let config = test_config();
    let app = app_with_auth(pool, config);

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/products")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_sitemap_returns_xml() {
    let pool = Arc::new(test_pool().await);
    let config = test_config();
    let app = app_without_auth(pool, config);

    let response = app
        .oneshot(
            Request::builder()
                .uri("/sitemap.xml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    assert!(
        content_type.contains("application/xml"),
        "content-type harus XML, dapat: {content_type}"
    );
}

#[tokio::test]
async fn test_public_product_page_404_for_unknown_slug() {
    let pool = Arc::new(test_pool().await);
    let config = test_config();
    let app = app_without_auth(pool, config);

    let response = app
        .oneshot(
            Request::builder()
                .uri("/p/tidak-ada-slug-ini")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[test]
fn test_mutating_role_gate() {
    let auth_state = AuthState {
        jwks: RwLock::new(jsonwebtoken::jwk::JwkSet { keys: vec![] }),
        jwks_url: "http://localhost:3001/jwks".into(),
        issuer: None,
        audience: None,
        mutating_roles: vec!["admin".to_string()],
    };

    // Bentuk Mangosteen: satu role string.
    assert!(role_allowed(&auth_state, &["admin".to_string()]));
    assert!(role_allowed(&auth_state, &["ADMIN".to_string()]));
    assert!(!role_allowed(&auth_state, &["user".to_string()]));
    assert!(!role_allowed(&auth_state, &["".to_string()]));

    // Bentuk sanca: beberapa role sekaligus.
    assert!(role_allowed(
        &auth_state,
        &["user".to_string(), "admin".to_string()]
    ));
    assert!(!role_allowed(
        &auth_state,
        &["user".to_string(), "editor".to_string()]
    ));
    // Tanpa role sama sekali (vec kosong) berarti tidak diizinkan.
    assert!(!role_allowed(&auth_state, &[]));
}
