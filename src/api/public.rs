//! Halaman publik untuk consumption tanpa login: halaman produk, artikel blog,
//! dan sitemap XML.
//!
//! Semua nilai yang berasal dari database masuk ke HTML/XML lewat [`escape`],
//! supaya konten yang disunting user tidak bisa menyuntikkan markup sendiri.

use axum::{
    extract::{Extension, Path},
    http::{header, HeaderValue, StatusCode},
    response::Html,
};
use std::sync::Arc;

use crate::{
    db::DbPool,
    error::AppError,
    models::{Entry, ParentProduct, ProductVariant},
};

/// Basis URL untuk tautan absolut di sitemap; bisa diatur lewat env.
const DEFAULT_PUBLIC_BASE_URL: &str = "https://localhost:4004";

/// Halaman produk publik. Hanya produk berstatus `published` yang tampil.
pub async fn product_page(
    Path(slug): Path<String>,
    Extension(pool): Extension<Arc<DbPool>>,
) -> Result<Html<String>, AppError> {
    let product = sqlx::query_as!(
        ParentProduct,
        r#"SELECT id, name, slug, description, thumbnail_media_id, option_types, status,
                  seo_title, seo_description, seo_keywords, created_at, updated_at
           FROM parent_products WHERE slug = $1 AND status = 'published'"#,
        slug
    )
    .fetch_optional(pool.as_ref())
    .await?
    .ok_or(AppError::NotFound)?;

    let variants = sqlx::query_as!(
        ProductVariant,
        r#"SELECT id, parent_id, salak_sku, option_values,
                  is_default AS "is_default!: bool", sort_order AS "sort_order!: i32", created_at
           FROM product_variants WHERE parent_id = $1 ORDER BY sort_order"#,
        product.id
    )
    .fetch_all(pool.as_ref())
    .await?;

    let title = escape(product.seo_title.as_deref().unwrap_or(&product.name));
    let description = escape(product.description.as_deref().unwrap_or(""));
    let meta_description = escape(product.seo_description.as_deref().unwrap_or(""));
    let keywords = escape(product.seo_keywords.as_deref().unwrap_or(""));

    let variant_rows = variants
        .iter()
        .map(|variant| {
            let sku = escape(&variant.salak_sku);
            let options = escape(&variant.option_values.to_string());
            format!("<li>SKU: {sku} — options: {options}</li>")
        })
        .collect::<Vec<_>>()
        .join("\n");

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="id">
<head><meta charset="UTF-8"><title>{title}</title>
<meta name="description" content="{meta_description}">
<meta name="keywords" content="{keywords}">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{meta_description}">
<link rel="stylesheet" href="https://unpkg.com/@picocss/pico@latest/css/pico.min.css">
</head>
<body><main class="container">
<h1>{title}</h1>
<p>{description}</p>
<h2>Variants</h2><ul>{variant_rows}</ul>
</main></body></html>"#
    );

    Ok(Html(html))
}

/// Artikel blog publik. Hanya entri berstatus `published` yang tampil.
pub async fn blog_post(
    Path(slug): Path<String>,
    Extension(pool): Extension<Arc<DbPool>>,
) -> Result<Html<String>, AppError> {
    let entry = sqlx::query_as!(
        Entry,
        r#"SELECT id, content_type_id, author_id, slug, status, data, meta, published_at, created_at, updated_at
           FROM entries WHERE slug = $1 AND status = 'published'"#,
        slug
    )
    .fetch_optional(pool.as_ref())
    .await?
    .ok_or(AppError::NotFound)?;

    let title = escape(
        entry
            .data
            .get("title")
            .and_then(|value| value.as_str())
            .unwrap_or("Blog Post"),
    );
    let content = escape(
        entry
            .data
            .get("content")
            .and_then(|value| value.as_str())
            .unwrap_or(""),
    );
    let author = escape(
        entry
            .meta
            .get("author")
            .and_then(|value| value.as_str())
            .unwrap_or("Unknown Author"),
    );
    let published_at = entry
        .published_at
        .map(|time| time.to_rfc3339())
        .unwrap_or_else(|| "Unknown".to_string());

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="id">
<head><meta charset="UTF-8"><title>{title} - Blog</title>
<meta property="og:title" content="{title}">
<meta property="og:description" content="{content}">
<link rel="stylesheet" href="https://unpkg.com/@picocss/pico@latest/css/pico.min.css">
</head>
<body><main class="container">
<h1>{title}</h1>
<p><em>By {author} on {published_at}</em></p>
<p>{content}</p>
</main></body></html>"#
    );

    Ok(Html(html))
}

/// Sitemap XML berisi seluruh produk dan artikel yang dipublikasikan.
pub async fn sitemap(
    Extension(pool): Extension<Arc<DbPool>>,
) -> Result<(StatusCode, [(header::HeaderName, HeaderValue); 1], String), AppError> {
    let products = sqlx::query_as!(
        ParentProduct,
        r#"SELECT id, name, slug, description, thumbnail_media_id, option_types, status,
                  seo_title, seo_description, seo_keywords, created_at, updated_at
           FROM parent_products WHERE status = 'published'"#
    )
    .fetch_all(pool.as_ref())
    .await?;

    let entries = sqlx::query_as!(
        Entry,
        r#"SELECT id, content_type_id, author_id, slug, status, data, meta, published_at, created_at, updated_at
           FROM entries WHERE status = 'published'"#
    )
    .fetch_all(pool.as_ref())
    .await?;

    let base = public_base_url();
    let mut urls = Vec::with_capacity(products.len() + entries.len());

    for product in &products {
        urls.push(format!(
            "<url><loc>{}</loc></url>",
            escape(&format!("{base}/p/{}", product.slug))
        ));
    }

    for entry in &entries {
        urls.push(format!(
            "<url><loc>{}</loc></url>",
            escape(&format!("{base}/blog/{}", entry.slug))
        ));
    }

    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
{}
</urlset>"#,
        urls.join("\n")
    );

    Ok((
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/xml; charset=utf-8"),
        )],
        xml,
    ))
}

/// Basis URL untuk tautan absolut, tanpa slash di akhir.
fn public_base_url() -> String {
    std::env::var("PUBLIC_BASE_URL")
        .ok()
        .map(|value| value.trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_PUBLIC_BASE_URL.to_string())
}

/// Escape karakter markup supaya aman masuk HTML maupun XML.
fn escape(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for character in input.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&#39;"),
            _ => output.push(character),
        }
    }
    output
}
