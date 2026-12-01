#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub mangosteen_url: String,
    pub mangosteen_jwks_url: String,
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

        let mangosteen_url = std::env::var("MANGOSTEEN_URL").map_err(|_| {
            anyhow::anyhow!("MANGOSTEEN_URL not found. Create a .env file or export the variable.")
        })?;

        let mangosteen_jwks_url = std::env::var("MANGOSTEEN_JWKS_URL").map_err(|_| {
            anyhow::anyhow!(
                "MANGOSTEEN_JWKS_URL not found. Create a .env file or export the variable."
            )
        })?;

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
            mangosteen_url,
            mangosteen_jwks_url,
            jwt_issuer: optional_env("MANGOSTEEN_JWT_ISSUER"),
            jwt_audience: optional_env("MANGOSTEEN_JWT_AUDIENCE"),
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

/// Pecah daftar yang dipisahkan koma dan buang entri kosong.
fn split_list(raw: String) -> Vec<String> {
    raw.split(',')
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}
