use axum::{
    extract::{Extension, Path, Query},
    http::StatusCode,
    response::Json,
};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use crate::salak;
use crate::{
    config::Config,
    db::DbPool,
    error::{self, AppError},
    models::*,
    validation,
};

pub async fn list(
    Extension(pool): Extension<Arc<DbPool>>,
) -> Result<Json<Vec<ParentProduct>>, AppError> {
    let products = sqlx::query_as!(
        ParentProduct,
        r#"
        SELECT id, name, slug, description, thumbnail_media_id, option_types, status, seo_title, seo_description, seo_keywords, created_at, updated_at
        FROM parent_products
        ORDER BY created_at DESC
        "#
    )
    .fetch_all(pool.as_ref())
    .await?;

    Ok(Json(products))
}

pub async fn create(
    Extension(pool): Extension<Arc<DbPool>>,
    Extension(_config): Extension<Arc<Config>>,
    Json(payload): Json<CreateParentProduct>,
) -> Result<Json<ParentProduct>, AppError> {
    validation::validate_len("name", &payload.name, validation::MAX_NAME_LEN)?;
    if let Some(description) = payload.description.as_deref() {
        validation::validate_len("description", description, validation::MAX_TEXT_LEN)?;
    }

    // Slug dibuat dari nama: huruf kecil, satu hyphen per pemisah.
    let slug = generate_slug(&payload.name);
    if slug.is_empty() {
        return Err(AppError::BadRequest(
            "nama produk harus mengandung huruf atau angka".to_string(),
        ));
    }
    validation::validate_slug("slug", &slug)?;

    let product = sqlx::query_as!(
        ParentProduct,
        r#"
        INSERT INTO parent_products (name, slug, description, thumbnail_media_id, option_types, status, seo_title, seo_description, seo_keywords)
        VALUES ($1, $2, $3, $4, $5, 'draft', '', '', '')
        RETURNING id, name, slug, description, thumbnail_media_id, option_types, status, seo_title, seo_description, seo_keywords, created_at, updated_at
        "#,
        payload.name,
        slug,
        payload.description,
        payload.thumbnail_media_id,
        payload.option_types.map(|v| json!(v)).unwrap_or_else(|| json!([]))
    )
    .fetch_one(pool.as_ref())
    .await
    .map_err(error::from_sqlx)?;

    Ok(Json(product))
}

pub async fn get_by_slug(
    Path(slug): Path<String>,
    Extension(pool): Extension<Arc<DbPool>>,
    Extension(config): Extension<Arc<Config>>,
) -> Result<Json<ParentProductWithVariants>, AppError> {
    // Fetch parent product by slug
    let product = sqlx::query_as!(
        ParentProduct,
        r#"
        SELECT id, name, slug, description, thumbnail_media_id, option_types, status, seo_title, seo_description, seo_keywords, created_at, updated_at
        FROM parent_products
        WHERE slug = $1
        "#,
        slug
    )
    .fetch_one(pool.as_ref())
    .await?;

    // Fetch all variants for this parent product
    let variants = sqlx::query_as!(
        ProductVariant,
        r#"
        SELECT id, parent_id, salak_sku, option_values, is_default AS "is_default!: bool", sort_order AS "sort_order!: i32", created_at
        FROM product_variants
        WHERE parent_id = $1
        ORDER BY sort_order, created_at
        "#,
        product.id
    )
    .fetch_all(pool.as_ref())
    .await?;

    // Create variant list with salak data — attempt Salak API, fallback gracefully
    let mut variant_with_salak_list = Vec::new();

    // Fetch all Salak products once for efficiency
    let salak_products_map = match salak::list_products(&config.salak_url).await {
        Ok(products) => {
            // Create a map from SKU to product for efficient lookup
            let mut map = std::collections::HashMap::new();
            for product in products {
                map.insert(product.sku.clone(), product);
            }
            Some(map)
        }
        Err(_) => {
            // Salak unreachable — return None for all variants (graceful degradation)
            None
        }
    };

    for variant in &variants {
        let salak_data = if variant.salak_sku.is_empty() {
            None
        } else {
            // Try to fetch data from Salak API if available
            match &salak_products_map {
                Some(map) => map.get(&variant.salak_sku).cloned().map(|mut product| {
                    // We're only interested in the name, price, stock from Salak
                    product.id = 0; // Reset to 0 since we're not using the actual Salak ID
                    product
                }),
                None => None, // Salak unreachable — graceful degradation
            }
        };

        variant_with_salak_list.push(VariantWithSalak {
            id: variant.id,
            salak_sku: variant.salak_sku.clone(),
            option_values: variant.option_values.clone(),
            is_default: variant.is_default,
            sort_order: variant.sort_order,
            salak_data,
        });
    }

    let product_with_variants = ParentProductWithVariants {
        id: product.id,
        name: product.name,
        slug: product.slug,
        description: product.description,
        thumbnail_media_id: product.thumbnail_media_id,
        option_types: product.option_types,
        status: product.status,
        variants: variant_with_salak_list,
        created_at: product.created_at,
        updated_at: product.updated_at,
    };

    Ok(Json(product_with_variants))
}

/// Detail satu produk berdasarkan id.
pub async fn get_by_id(
    Path(id): Path<Uuid>,
    Extension(pool): Extension<Arc<DbPool>>,
) -> Result<Json<ParentProduct>, AppError> {
    let product = sqlx::query_as!(
        ParentProduct,
        r#"
        SELECT id, name, slug, description, thumbnail_media_id, option_types, status, seo_title, seo_description, seo_keywords, created_at, updated_at
        FROM parent_products
        WHERE id = $1
        "#,
        id
    )
    .fetch_optional(pool.as_ref())
    .await?
    .ok_or(AppError::NotFound)?;

    Ok(Json(product))
}

pub async fn update(
    Path(id): Path<Uuid>,
    Extension(pool): Extension<Arc<DbPool>>,
    Json(payload): Json<UpdateParentProduct>,
) -> Result<Json<ParentProduct>, AppError> {
    if let Some(name) = payload.name.as_deref() {
        validation::validate_len("name", name, validation::MAX_NAME_LEN)?;
    }
    if let Some(description) = payload.description.as_deref() {
        validation::validate_len("description", description, validation::MAX_TEXT_LEN)?;
    }
    if let Some(seo_title) = payload.seo_title.as_deref() {
        validation::validate_len("seo_title", seo_title, validation::MAX_SEO_LEN)?;
    }
    if let Some(seo_description) = payload.seo_description.as_deref() {
        validation::validate_len("seo_description", seo_description, validation::MAX_SEO_LEN)?;
    }
    if let Some(seo_keywords) = payload.seo_keywords.as_deref() {
        validation::validate_len("seo_keywords", seo_keywords, validation::MAX_SEO_LEN)?;
    }

    let product = sqlx::query_as!(
        ParentProduct,
        r#"
        UPDATE parent_products
        SET name = COALESCE($1, name),
            description = COALESCE($2, description),
            thumbnail_media_id = COALESCE($3, thumbnail_media_id),
            option_types = COALESCE($4, option_types),
            status = COALESCE($5, status),
            seo_title = COALESCE($6, seo_title),
            seo_description = COALESCE($7, seo_description),
            seo_keywords = COALESCE($8, seo_keywords),
            updated_at = NOW()
        WHERE id = $9
        RETURNING id, name, slug, description, thumbnail_media_id, option_types, status, seo_title, seo_description, seo_keywords, created_at, updated_at
        "#,
        payload.name,
        payload.description,
        payload.thumbnail_media_id,
        payload.option_types.map(|v| json!(v)).unwrap_or_else(|| json!([])),
        payload.status,
        payload.seo_title,
        payload.seo_description,
        payload.seo_keywords,
        id
    )
    .fetch_one(pool.as_ref())
    .await
    .map_err(error::from_sqlx)?;

    Ok(Json(product))
}

pub async fn delete(
    Path(id): Path<Uuid>,
    Extension(pool): Extension<Arc<DbPool>>,
) -> Result<StatusCode, AppError> {
    sqlx::query!(
        r#"
        UPDATE parent_products
        SET status = 'archived'
        WHERE id = $1
        "#,
        id
    )
    .execute(pool.as_ref())
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn add_variant(
    Path(parent_id): Path<Uuid>,
    Extension(pool): Extension<Arc<DbPool>>,
    Extension(_config): Extension<Arc<Config>>,
    Json(payload): Json<AddVariant>,
) -> Result<Json<ProductVariant>, AppError> {
    let is_default = payload.is_default.unwrap_or(false);
    let sort_order = payload.sort_order.unwrap_or(0);
    let option_values = payload.option_values.unwrap_or_else(|| json!({}));

    let variant = sqlx::query_as!(
        ProductVariant,
        r#"
        INSERT INTO product_variants (parent_id, salak_sku, option_values, is_default, sort_order)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id, parent_id, salak_sku, option_values, is_default AS "is_default!: bool", sort_order AS "sort_order!: i32", created_at
        "#,
        parent_id,
        payload.salak_sku,
        option_values,
        is_default,
        sort_order,
    )
    .fetch_one(pool.as_ref())
    .await?;

    Ok(Json(variant))
}

pub async fn remove_variant(
    Path((parent_id, variant_id)): Path<(Uuid, Uuid)>,
    Extension(pool): Extension<Arc<DbPool>>,
) -> Result<StatusCode, AppError> {
    sqlx::query!(
        r#"
        DELETE FROM product_variants
        WHERE parent_id = $1 AND id = $2
        "#,
        parent_id,
        variant_id
    )
    .execute(pool.as_ref())
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn search(
    Query(params): Query<HashMap<String, String>>,
    Extension(pool): Extension<Arc<DbPool>>,
) -> Result<Json<Vec<ParentProduct>>, AppError> {
    // Wildcard `%` dan `_` di-escape supaya '%' dari pengguna tidak berarti
    // "cocok semua".
    let q = match params.get("q") {
        Some(term) => format!("%{}%", validation::escape_like(term)),
        None => "%".to_string(),
    };
    let products = sqlx::query_as!(
        ParentProduct,
        "SELECT id, name, slug, description, thumbnail_media_id, option_types, status,
                seo_title, seo_description, seo_keywords, created_at, updated_at
         FROM parent_products
         WHERE name ILIKE $1 OR slug ILIKE $1
         ORDER BY created_at DESC LIMIT 20",
        q
    )
    .fetch_all(pool.as_ref())
    .await?;
    Ok(Json(products))
}

pub async fn update_seo(
    Path(id): Path<Uuid>,
    Extension(pool): Extension<Arc<DbPool>>,
    Json(payload): Json<UpdateSeoRequest>,
) -> Result<Json<ParentProduct>, AppError> {
    if let Some(seo_title) = payload.seo_title.as_deref() {
        validation::validate_len("seo_title", seo_title, validation::MAX_SEO_LEN)?;
    }
    if let Some(seo_description) = payload.seo_description.as_deref() {
        validation::validate_len("seo_description", seo_description, validation::MAX_SEO_LEN)?;
    }
    if let Some(seo_keywords) = payload.seo_keywords.as_deref() {
        validation::validate_len("seo_keywords", seo_keywords, validation::MAX_SEO_LEN)?;
    }
    let product = sqlx::query_as!(
        ParentProduct,
        "UPDATE parent_products SET 
            seo_title = COALESCE($1, seo_title),
            seo_description = COALESCE($2, seo_description),
            seo_keywords = COALESCE($3, seo_keywords),
            updated_at = NOW()
         WHERE id = $4
         RETURNING id, name, slug, description, thumbnail_media_id, option_types, status,
                   seo_title, seo_description, seo_keywords, created_at, updated_at",
        payload.seo_title,
        payload.seo_description,
        payload.seo_keywords,
        id
    )
    .fetch_one(pool.as_ref())
    .await?;
    Ok(Json(product))
}

// Helper function to generate slug from name
fn generate_slug(name: &str) -> String {
    validation::normalize_slug(name)
}
