use axum::{
    extract::{Extension, Json},
    http::{HeaderMap, StatusCode},
    response::Json as ResponseJson,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Deserialize, Serialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct RegisterRequest {
    pub email: String,
    pub password: String,
    pub name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LoginResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
}

/// Profil pemegang token yang diteruskan dari IAM.
///
/// Bentuk responsnya berbeda antar IAM (Mangosteen `/api/users/me` vs sanca
/// `/api/auth/me`), jadi deserialisasinya dibuat toleran: `sub` dipakai
/// sebagai `id`, `email` boleh absen, `role` menerima string maupun array
/// (elemen pertama yang dipakai), dan `active` default aktif.
#[derive(Debug, Serialize, Deserialize)]
pub struct UserInfo {
    #[serde(alias = "sub")]
    pub id: String,
    #[serde(default)]
    pub email: String,
    #[serde(default, deserialize_with = "deserialize_role_as_string")]
    pub role: String,
    #[serde(default = "default_active")]
    pub active: bool,
}

fn default_active() -> bool {
    true
}

/// Deserializer `role` yang menerima string tunggal maupun array of string;
/// array diambil elemen pertamanya karena `UserInfo.role` tetap tunggal.
fn deserialize_role_as_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct RoleVisitor;

    impl<'de> serde::de::Visitor<'de> for RoleVisitor {
        type Value = String;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("string atau array of string")
        }

        fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
            Ok(value.to_string())
        }

        fn visit_string<E: serde::de::Error>(self, value: String) -> Result<Self::Value, E> {
            Ok(value)
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let first = seq.next_element::<String>()?.unwrap_or_default();
            Ok(first)
        }

        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(String::new())
        }
    }

    deserializer.deserialize_any(RoleVisitor)
}

/// Body login yang dikirim ke IAM.
///
/// `app_slug` hanya diset kalau dikonfigurasi (`IAM_APP_SLUG`) — IAM sanca
/// menuntut field itu, Mangosteen mengabaikannya atau tidak menerima sama
/// sekali, jadi jangan ikut dikirim bila tidak perlu.
#[derive(Debug, Serialize)]
struct LoginBody<'a> {
    email: &'a str,
    password: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    app_slug: Option<&'a str>,
}

/// Body register. `name` (Mangosteen) dan `display_name` (sanca) dikirim
/// berdampingan; IAM yang tidak mengenali salah satunya akan mengabaikannya.
#[derive(Debug, Serialize)]
struct RegisterBody<'a> {
    email: &'a str,
    password: &'a str,
    name: Option<&'a str>,
    display_name: Option<&'a str>,
}

pub async fn login(
    Extension(config): Extension<Arc<crate::config::Config>>,
    Json(payload): Json<LoginRequest>,
) -> Result<ResponseJson<LoginResponse>, StatusCode> {
    let client = reqwest::Client::new();
    let login_url = format!("{}/api/auth/login", config.iam_url);

    let body = LoginBody {
        email: &payload.email,
        password: &payload.password,
        app_slug: config.iam_app_slug.as_deref(),
    };

    let response = client
        .post(&login_url)
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            tracing::error!("Failed to call IAM login: {}", e);
            StatusCode::BAD_GATEWAY
        })?;

    if !response.status().is_success() {
        let status =
            StatusCode::from_u16(response.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
        return Err(status);
    }

    let login_response: LoginResponse = response.json().await.map_err(|e| {
        tracing::error!("Failed to parse IAM login response: {}", e);
        StatusCode::BAD_GATEWAY
    })?;

    Ok(ResponseJson(login_response))
}

pub async fn me(
    Extension(config): Extension<Arc<crate::config::Config>>,
    headers: HeaderMap,
) -> Result<ResponseJson<UserInfo>, StatusCode> {
    let auth_header = headers
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .ok_or(StatusCode::UNAUTHORIZED)?;

    let client = reqwest::Client::new();
    let profile_url = format!("{}{}", config.iam_url, config.iam_profile_path);

    let response = client
        .get(&profile_url)
        .header("Authorization", format!("Bearer {}", auth_header))
        .send()
        .await
        .map_err(|e| {
            tracing::error!("Failed to call IAM user info: {}", e);
            StatusCode::BAD_GATEWAY
        })?;

    if !response.status().is_success() {
        return Err(
            StatusCode::from_u16(response.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY)
        );
    }

    let user_info: UserInfo = response.json().await.map_err(|e| {
        tracing::error!("Failed to parse IAM user info: {}", e);
        StatusCode::BAD_GATEWAY
    })?;

    Ok(ResponseJson(user_info))
}

pub async fn register(
    Extension(config): Extension<Arc<crate::config::Config>>,
    Json(payload): Json<RegisterRequest>,
) -> Result<ResponseJson<LoginResponse>, StatusCode> {
    let client = reqwest::Client::new();
    let register_url = format!("{}/api/auth/register", config.iam_url);

    let body = RegisterBody {
        email: &payload.email,
        password: &payload.password,
        name: payload.name.as_deref(),
        display_name: payload.name.as_deref(),
    };

    let response = client
        .post(&register_url)
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            tracing::error!("Failed to call IAM register: {}", e);
            StatusCode::BAD_GATEWAY
        })?;

    if !response.status().is_success() {
        let status =
            StatusCode::from_u16(response.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
        return Err(status);
    }

    let login_response: LoginResponse = response.json().await.map_err(|e| {
        tracing::error!("Failed to parse IAM register response: {}", e);
        StatusCode::BAD_GATEWAY
    })?;

    Ok(ResponseJson(login_response))
}
