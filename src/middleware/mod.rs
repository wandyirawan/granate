use serde::Deserialize;
use std::sync::RwLock;

pub mod jwt;

#[derive(Debug, Deserialize, Clone)]
#[allow(dead_code)]
pub struct Claims {
    pub sub: String,
    #[serde(default)]
    pub email: String,
    /// Role dari IAM. Bentuk klaimnya berbeda antar provider: Mangosteen
    /// mengirim string tunggal, sanca mengirim array. Keduanya dinormalisasi
    /// ke `Vec<String>` lewat `deserialize_roles`; string kosong (klaim
    /// Mangosteen tanpa role) menghasilkan vec kosong.
    #[serde(default, deserialize_with = "deserialize_roles")]
    pub role: Vec<String>,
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

/// Deserializer klaim `role` yang menerima string tunggal maupun array of
/// string, karena bentuk klaimnya berbeda antar IAM (Mangosteen vs sanca).
fn deserialize_roles<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct RolesVisitor;

    impl<'de> serde::de::Visitor<'de> for RolesVisitor {
        type Value = Vec<String>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("string atau array of string")
        }

        // String kosong berarti token tidak membawa role (semantik lama
        // Mangosteen); dinormalisasi ke vec kosong, bukan vec berisi "".
        fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
            if value.is_empty() {
                return Ok(Vec::new());
            }
            Ok(vec![value.to_string()])
        }

        fn visit_string<E: serde::de::Error>(self, value: String) -> Result<Self::Value, E> {
            if value.is_empty() {
                return Ok(Vec::new());
            }
            Ok(vec![value])
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut roles = Vec::new();
            while let Some(role) = seq.next_element::<String>()? {
                roles.push(role);
            }
            Ok(roles)
        }

        // Klaim `role: null` dianggap sama dengan tidak membawa role.
        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
    }

    deserializer.deserialize_any(RolesVisitor)
}

/// Apakah klaim user memuat permission/scope tertentu.
#[allow(dead_code)]
pub fn has_scope(claims: &Claims, wanted: &str) -> bool {
    claims
        .scope
        .iter()
        .any(|scope| scope == wanted || scope == "*")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bentuk klaim Mangosteen: `role` string tunggal.
    #[test]
    fn claims_dengan_role_string() {
        let claims: Claims = serde_json::from_value(serde_json::json!({
            "sub": "u-1",
            "email": "u@example.com",
            "role": "admin",
            "scope": ["products.read"],
            "exp": 4102444800u64,
        }))
        .expect("token dengan role string harus valid");

        assert_eq!(claims.role, vec!["admin".to_string()]);
    }

    /// Bentuk klaim sanca: `role` array of string.
    #[test]
    fn claims_dengan_role_array() {
        let claims: Claims = serde_json::from_value(serde_json::json!({
            "sub": "u-2",
            "role": ["admin", "editor"],
            "scope": [],
            "exp": 4102444800u64,
        }))
        .expect("token dengan role array harus valid");

        assert_eq!(claims.role, vec!["admin".to_string(), "editor".to_string()]);
    }

    /// Role kosong/null/absen tidak boleh membuat token ditolak.
    #[test]
    fn claims_tanpa_role_tetap_valid() {
        let kosong: Claims = serde_json::from_value(serde_json::json!({
            "sub": "u-3",
            "role": "",
            "exp": 4102444800u64,
        }))
        .expect("role string kosong harus valid");
        assert!(kosong.role.is_empty());

        let null: Claims = serde_json::from_value(serde_json::json!({
            "sub": "u-4",
            "role": null,
            "exp": 4102444800u64,
        }))
        .expect("role null harus valid");
        assert!(null.role.is_empty());

        let absen: Claims = serde_json::from_value(serde_json::json!({
            "sub": "u-5",
            "exp": 4102444800u64,
        }))
        .expect("klaim role absen harus valid");
        assert!(absen.role.is_empty());
    }
}
