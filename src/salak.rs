use crate::error::AppError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SalakProduct {
    pub id: i32,
    pub name: String,
    pub sku: String,
    pub price: Option<f64>,
    pub stock: Option<i32>,
}

/// Ambil daftar produk dari Salak. Kalau Salak tidak terjangkau, pemanggil
/// yang memutuskan cara degradasinya (misal `salak_data` jadi `null`).
pub async fn list_products(base_url: &str) -> Result<Vec<SalakProduct>, AppError> {
    let url = format!("{}/products", base_url.trim_end_matches('/'));
    let client = reqwest::Client::new();

    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|e| AppError::SalakApiError(e.to_string()))?;

    if response.status().is_success() {
        let products: Vec<SalakProduct> = response
            .json()
            .await
            .map_err(|e| AppError::SalakApiError(e.to_string()))?;
        Ok(products)
    } else {
        Err(AppError::SalakApiError(format!(
            "Failed to fetch products: {}",
            response.status()
        )))
    }
}
