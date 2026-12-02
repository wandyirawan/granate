#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    /// Base URL IAM (Mangosteen atau sanca) untuk proxy login/register/me.
    pub iam_url: String,
    /// Endpoint JWKS yang dipakai verifikasi RS256 JWT.
    pub iam_jwks_url: String,
    /// Path profil pemegang token di IAM. Bervariasi antar provider
    /// (Mangosteen: `/api/users/me`, sanca: `/api/auth/me` atau `/userinfo`),
    /// jadi bisa dikonfigurasi lewat `IAM_PROFILE_PATH`.
    pub iam_profile_path: String,
    /// Slug app untuk IAM yang butuh `app_slug` pada login (sanca).
    /// `None` berarti body login dikirim tanpa field itu.
    pub iam_app_slug: Option<String>,
    /// Issuer yang diharapkan pada token. `None` = issuer tidak diperiksa.
    pub jwt_issuer: Option<String>,
    /// Audience yang diharapkan pada token. `None` = aud wajib ada, nilainya bebas.
    pub jwt_audience: Option<String>,
    /// Role yang boleh menjalankan route mutasi. `["*"]` berarti semua role.
    pub mutating_roles: Vec<String>,
    pub minio_endpoint: String,
    /// Kredensial Minio. Tidak ada nilai default: tanpa ini fitur media
    /// menolak upload dengan pesan jelas, bukan diam-diam memakai secret bawaan.
    pub minio_access_key: Option<String>,
    pub minio_secret_key: Option<String>,
    pub minio_bucket: String,
    pub port: u16,
    pub salak_url: String,
    /// Origin browser yang boleh memanggil API. Kosong = hanya same-origin.
    pub cors_allowed_origins: Vec<String>,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url = std::env::var("DATABASE_URL").map_err(|_| {
            anyhow::anyhow!("DATABASE_URL not found. Create a .env file or export the variable.")
        })?;

        let iam_url = env_with_alias("IAM_URL", "MANGOSTEEN_URL").ok_or_else(|| {
            anyhow::anyhow!(
                "IAM_URL not found (legacy alias MANGOSTEEN_URL also checked). \
                 Create a .env file or export the variable."
            )
        })?;

        let iam_jwks_url =
            env_with_alias("IAM_JWKS_URL", "MANGOSTEEN_JWKS_URL").ok_or_else(|| {
                anyhow::anyhow!(
                    "IAM_JWKS_URL not found (legacy alias MANGOSTEEN_JWKS_URL also checked). \
                 Create a .env file or export the variable."
                )
            })?;

        let iam_profile_path = env_with_alias("IAM_PROFILE_PATH", "MANGOSTEEN_PROFILE_PATH")
            .unwrap_or_else(|| "/api/users/me".into());

        let salak_url =
            std::env::var("SALAK_URL").unwrap_or_else(|_| "http://localhost:4002".into());

        let mut mutating_roles = split_list(
            std::env::var("MUTATING_ROLES").unwrap_or_else(|_| "admin,superadmin".into()),
        );
        if mutating_roles.is_empty() {
            mutating_roles.push("*".to_string());
        }

        let cors_allowed_origins =
            split_list(std::env::var("CORS_ALLOWED_ORIGINS").unwrap_or_default());

        Ok(Config {
            database_url,
            iam_url,
            iam_jwks_url,
            iam_profile_path,
            iam_app_slug: env_with_alias("IAM_APP_SLUG", "MANGOSTEEN_APP_SLUG"),
            jwt_issuer: env_with_alias("IAM_JWT_ISSUER", "MANGOSTEEN_JWT_ISSUER"),
            jwt_audience: env_with_alias("IAM_JWT_AUDIENCE", "MANGOSTEEN_JWT_AUDIENCE"),
            mutating_roles,
            salak_url,
            minio_endpoint: std::env::var("MINIO_ENDPOINT")
                .unwrap_or_else(|_| "localhost:9000".into()),
            minio_access_key: optional_env("MINIO_ACCESS_KEY"),
            minio_secret_key: optional_env("MINIO_SECRET_KEY"),
            minio_bucket: std::env::var("MINIO_BUCKET").unwrap_or_else(|_| "granate-media".into()),
            cors_allowed_origins,
            port: std::env::var("PORT")
                .unwrap_or_else(|_| "4004".to_string())
                .parse()?,
        })
    }
}

/// Baca env var opsional: kosong dianggap tidak di-set.
fn optional_env(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Baca env var dengan nama baru, mundur ke alias lama (nama ber-branding
/// Mangosteen) supaya konfigurasi yang sudah jalan tetap tidak rusak.
fn env_with_alias(new_key: &str, old_key: &str) -> Option<String> {
    optional_env(new_key).or_else(|| optional_env(old_key))
}

/// Pecah daftar yang dipisahkan koma dan buang entri kosong.
fn split_list(raw: String) -> Vec<String> {
    raw.split(',')
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}
