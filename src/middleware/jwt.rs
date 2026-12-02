use anyhow::Context;
use axum::{
    body::Body,
    extract::Extension,
    http::{Request, StatusCode},
    middleware::Next,
    response::Response,
};
use jsonwebtoken::{decode, decode_header, jwk::JwkSet, DecodingKey, Validation};
use std::sync::Arc;

/// Ambil JWKS dari IAM.
pub async fn fetch_jwks(url: &str) -> anyhow::Result<JwkSet> {
    let response = reqwest::get(url).await.context("Failed to fetch JWKS")?;
    let jwks: JwkSet = response.json().await.context("Failed to parse JWKS")?;
    Ok(jwks)
}

/// Middleware autentikasi JWT (RS256) dengan JWKS dari IAM.
///
/// Kalau `kid` tidak ditemukan di JWKS yang di-cache, JWKS di-refresh sekali
/// lalu dicoba lagi — jadi rotasi key di IAM tidak memaksa restart aplikasi.
pub async fn jwt_middleware(
    Extension(auth_state): Extension<Arc<super::AuthState>>,
    mut request: Request<Body>,
    next: Next,
) -> Result<Response, StatusCode> {
    let auth_header = request
        .headers()
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "));

    let token = auth_header.ok_or(StatusCode::UNAUTHORIZED)?;

    let header = decode_header(token).map_err(|e| {
        tracing::warn!("Failed to decode token header: {}", e);
        StatusCode::UNAUTHORIZED
    })?;

    let kid = header.kid.ok_or_else(|| {
        tracing::warn!("No kid in token header");
        StatusCode::UNAUTHORIZED
    })?;

    let jwk = match auth_state
        .jwks
        .read()
        .ok()
        .and_then(|set| set.find(&kid).cloned())
    {
        Some(jwk) => jwk,
        None => {
            // Key mungkin baru dirotasi: refresh JWKS lalu cari lagi.
            tracing::info!("kid {kid} tidak ada di JWKS cache, mencoba refresh");
            match refresh_jwks(&auth_state).await {
                Ok(()) => auth_state
                    .jwks
                    .read()
                    .ok()
                    .and_then(|set| set.find(&kid).cloned())
                    .ok_or_else(|| {
                        tracing::warn!("kid {kid} tetap tidak ada setelah refresh JWKS");
                        StatusCode::UNAUTHORIZED
                    })?,
                Err(err) => {
                    tracing::warn!("Refresh JWKS gagal: {err}");
                    return Err(StatusCode::UNAUTHORIZED);
                }
            }
        }
    };

    let decoding_key = DecodingKey::from_jwk(&jwk).map_err(|e| {
        tracing::warn!("Failed to convert JWK to DecodingKey: {}", e);
        StatusCode::UNAUTHORIZED
    })?;

    let validation = validation_for(&auth_state);

    let token_data = decode::<super::Claims>(token, &decoding_key, &validation).map_err(|e| {
        tracing::warn!("Token validation failed: {}", e);
        StatusCode::UNAUTHORIZED
    })?;

    // Route mutasi butuh role yang diizinkan; daftar role datang dari config
    // sehingga bisa disesuaikan tanpa recompile.
    if is_mutating(request.method()) && !role_allowed(&auth_state, &token_data.claims.role) {
        tracing::warn!(
            "Role {:?} tidak diizinkan untuk {} {}",
            token_data.claims.role,
            request.method(),
            request.uri().path()
        );
        return Err(StatusCode::FORBIDDEN);
    }

    request.extensions_mut().insert(token_data.claims);
    Ok(next.run(request).await)
}

/// Method yang mengubah data.
fn is_mutating(method: &axum::http::Method) -> bool {
    matches!(
        *method,
        axum::http::Method::POST
            | axum::http::Method::PUT
            | axum::http::Method::PATCH
            | axum::http::Method::DELETE
    )
}

/// Apakah salah satu role user ada di daftar role yang diizinkan.
///
/// Token bisa membawa satu role (Mangosteen, string tunggal) atau banyak
/// (sanca, array) — keduanya sudah dinormalisasi ke `Vec<String>` di `Claims`.
pub fn role_allowed(auth_state: &super::AuthState, roles: &[String]) -> bool {
    if auth_state
        .mutating_roles
        .iter()
        .any(|allowed| allowed == "*")
    {
        return true;
    }

    auth_state.mutating_roles.iter().any(|allowed| {
        roles
            .iter()
            .any(|role| allowed.eq_ignore_ascii_case(role.trim()))
    })
}

/// Aturan validasi token mengikuti konfigurasi aplikasi.
///
/// `exp` dan `sub` selalu wajib; `aud` wajib ada (nilai dicek kalau
/// `IAM_JWT_AUDIENCE` diset); `iss` dicek kalau dikonfigurasi.
fn validation_for(auth_state: &super::AuthState) -> Validation {
    let mut validation = Validation::new(jsonwebtoken::Algorithm::RS256);
    validation.set_required_spec_claims(&["exp", "sub", "aud"]);

    if let Some(audience) = auth_state.audience.as_deref() {
        validation.set_audience(&[audience]);
    }

    if let Some(issuer) = auth_state.issuer.as_deref() {
        validation.set_issuer(&[issuer]);
    }

    validation
}

/// Refresh JWKS dari IAM dan simpan ke cache.
async fn refresh_jwks(auth_state: &super::AuthState) -> anyhow::Result<()> {
    let fresh = fetch_jwks(&auth_state.jwks_url).await?;

    if let Ok(mut cache) = auth_state.jwks.write() {
        *cache = fresh;
    }

    Ok(())
}
