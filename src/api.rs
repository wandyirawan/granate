use axum::{
    routing::{delete, get, post, put},
    Router,
};

pub mod auth;
mod content_types;
mod entries;
pub mod health;
pub mod media;
pub mod products;
pub mod public;
mod tags;

#[cfg(test)]
mod products_test;
#[cfg(test)]
mod router_test;
#[cfg(test)]
mod tags_test;

pub fn router() -> Router {
    Router::new()
        .route("/entries", post(entries::create))
        .route("/entries", get(entries::list))
        .route("/entries/{id}", get(entries::get))
        .route("/entries/{id}", put(entries::update))
        .route("/entries/{id}", delete(entries::delete))
        .route("/content-types", post(content_types::create))
        .route("/content-types", get(content_types::list))
        .route("/content-types/{id}", get(content_types::get))
        .route("/content-types/{id}", put(content_types::update))
        .route("/content-types/{id}", delete(content_types::delete))
        .route("/tags", post(tags::create))
        .route("/tags", get(tags::list))
        .route("/tags/{id}", delete(tags::delete).put(tags::update))
        .route(
            "/entries/{entry_id}/tags/{tag_id}",
            post(tags::attach_tag).delete(tags::detach_tag),
        )
        .route("/media/upload", post(media::upload))
        .route("/media", get(media::list_media))
        .route("/auth/me", get(auth::me))
        .route("/health", get(health::handler))
        .route("/products", get(products::list).post(products::create))
        // `slug` dan `id` tidak boleh jadi dua parameter berbeda di posisi
        // yang sama: axum menolak_router itu (panic saat start). Karena itu
        // pencarian by slug memakai segmen statis `/products/slug/{slug}`.
        .route("/products/slug/{slug}", get(products::get_by_slug))
        .route("/products/search", get(products::search))
        .route(
            "/products/{id}",
            get(products::get_by_id)
                .put(products::update)
                .delete(products::delete),
        )
        .route("/products/{id}/variants", post(products::add_variant))
        .route(
            "/products/{id}/variants/{variant_id}",
            delete(products::remove_variant),
        )
        .route("/products/{id}/seo", put(products::update_seo))
}
