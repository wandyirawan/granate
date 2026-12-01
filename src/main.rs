mod api;
mod config;
mod db;
mod error;
mod media;
mod middleware;
mod models;
mod salak;
mod validation;

use axum::{extract::Extension, routing::get, Router};
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "granate=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    if let Err(e) = dotenvy::dotenv() {
        tracing::warn!(
            ".env file not loaded: {}. Using existing environment variables.",
            e
        );
    }

    let config = config::Config::from_env()?;
    let config = Arc::new(config);

    let pool = Arc::new(db::create_pool(&config.database_url).await?);
    sqlx::migrate!().run(pool.as_ref()).await?;

    let jwks = middleware::jwt::fetch_jwks(&config.mangosteen_jwks_url).await?;
    let auth_state = Arc::new(middleware::AuthState {
        jwks: std::sync::RwLock::new(jwks),
        jwks_url: config.mangosteen_jwks_url.clone(),
        issuer: config.jwt_issuer.clone(),
        audience: config.jwt_audience.clone(),
        mutating_roles: config.mutating_roles.clone(),
    });

    // Minio bersifat opsional: bucket dipastikan kalau bisa, kalau tidak
    // aplikasi tetap jalan dan hanya fitur media yang gagal saat dipakai.
    match media::s3_client(&config) {
        Ok(client) => {
            if let Err(err) = media::ensure_bucket(&client, &config.minio_bucket).await {
                tracing::warn!("Minio belum siap, fitur media nonaktif sementara: {err}");
            } else {
                tracing::info!("Minio bucket '{}' siap", config.minio_bucket);
            }
        }
        Err(err) => {
            tracing::warn!("{err}; fitur media nonaktif sementara");
        }
    }

    // Public routes (no auth required)
    let public_routes = Router::new()
        .route("/auth/login", axum::routing::post(api::auth::login))
        .route("/auth/register", axum::routing::post(api::auth::register));

    // Protected routes (auth required)
    let protected_routes = api::router()
        .layer(axum::middleware::from_fn(middleware::auth_middleware))
        .layer(Extension(auth_state));

    let app = Router::new()
        .route("/health", get(api::health::handler))
        // Halaman publik tidak butuh token: konten yang sudah published
        // harus bisa dibaca crawler dan pengunjung tanpa login.
        .route("/p/{slug}", get(api::public::product_page))
        .route("/blog/{slug}", get(api::public::blog_post))
        .route("/sitemap.xml", get(api::public::sitemap))
        .nest("/api/v1/auth", public_routes)
        .nest("/api/v1", protected_routes)
        // products/public handlers extract Extension<Arc<DbPool>>, while the
        // older handlers extract Extension<PgPool>. Provide both so neither
        // group fails with "Missing request extension".
        .layer(Extension(pool.clone()))
        .layer(Extension((*pool).clone()))
        .layer(Extension(config.clone()))
        .layer(Extension(config.salak_url.clone()))
        .layer(cors_layer(&config))
        .layer(TraceLayer::new_for_http());

    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    tracing::info!("Granate CMS starting on {}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

/// CORS dibatasi ke origin yang diizinkan; `*` berarti semua origin.
fn cors_layer(config: &config::Config) -> CorsLayer {
    use tower_http::cors::AllowOrigin;

    if config
        .cors_allowed_origins
        .iter()
        .any(|origin| origin == "*")
    {
        return CorsLayer::permissive();
    }

    let origins: Vec<axum::http::HeaderValue> = config
        .cors_allowed_origins
        .iter()
        .filter_map(|origin| origin.parse().ok())
        .collect();

    CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods(tower_http::cors::Any)
        .allow_headers(tower_http::cors::Any)
}
