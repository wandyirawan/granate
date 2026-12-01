use serde::Deserialize;
use std::sync::RwLock;

pub mod jwt;

#[derive(Debug, Deserialize, Clone)]
#[allow(dead_code)]
pub struct Claims {
    pub sub: String,
    #[serde(default)]
    pub email: String,
    /// Role tunggal dari IAM. String kosong berarti token tidak membawa role.
    #[serde(default)]
    pub role: String,
    /// Scope/permission dari IAM; boleh kosong.
    #[serde(default)]
    pub scope: Vec<String>,
    pub exp: usize,
}

/// State autentikasi: JWKS yang bisa di-refresh plus expectation token.
pub struct AuthState {
    pub jwks: RwLock<jsonwebtoken::jwk::JwkSet>,
    pub jwks_url: String,
    /// Issuer yang diharapkan. `None` berarti issuer tidak diperiksa.
    pub issuer: Option<String>,
    /// Audience yang diharapkan. `None` berarti aud tetap wajib ada, tapi
    /// nilainya bebas.
    pub audience: Option<String>,
    /// Role yang boleh menjalankan route mutasi. `Some(["*"])` = semua role.
    pub mutating_roles: Vec<String>,
}

pub use jwt::jwt_middleware as auth_middleware;

pub struct AuthenticatedUser(pub Claims);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for AuthenticatedUser {
    type Rejection = axum::http::StatusCode;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        let claims = parts.extensions.get::<Claims>().cloned();
        match claims {
            Some(claims) => Ok(AuthenticatedUser(claims)),
            None => Err(axum::http::StatusCode::UNAUTHORIZED),
        }
    }
}

/// Apakah klaim user memuat permission/scope tertentu.
#[allow(dead_code)]
pub fn has_scope(claims: &Claims, wanted: &str) -> bool {
    claims
        .scope
        .iter()
        .any(|scope| scope == wanted || scope == "*")
}
