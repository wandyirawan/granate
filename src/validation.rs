//! Validasi input yang dipakai bersama oleh handler API.
//!
//! Aturan mainannya pendek: slug dinormalisasi dan dibatasi, field teks punya
//! batas panjang, data entry diperiksa terhadap skema content type, dan wildcard
//! pada query `ILIKE` di-escape supaya pengguna tidak bisa mengubah meaning.

use serde_json::Value;

use crate::error::AppError;

/// Panjang maksimum slug.
pub const MAX_SLUG_LEN: usize = 200;
/// Panjang maksimum nama.
pub const MAX_NAME_LEN: usize = 200;
/// Panjang maksimum field teks panjang.
pub const MAX_TEXT_LEN: usize = 5_000;
/// Panjang maksimum field SEO.
pub const MAX_SEO_LEN: usize = 300;

/// Ubah teks bebas menjadi slug: huruf kecil, rentetan non-alfanumerik jadi satu
/// hyphen, tanpa hyphen di awal/akhir.
pub fn normalize_slug(input: &str) -> String {
    let mut slug = String::with_capacity(input.len());
    let mut pending_hyphen = false;

    for character in input.chars() {
        if character.is_alphanumeric() {
            if pending_hyphen && !slug.is_empty() {
                slug.push('-');
            }
            pending_hyphen = false;
            slug.extend(character.to_lowercase());
        } else {
            pending_hyphen = true;
        }
    }

    slug
}

/// Validasi slug: panjang, karakter, dan tidak kosong.
pub fn validate_slug(field: &str, slug: &str) -> Result<(), AppError> {
    if slug.is_empty() {
        return Err(AppError::BadRequest(format!("{field} tidak boleh kosong")));
    }

    if slug.chars().count() > MAX_SLUG_LEN {
        return Err(AppError::BadRequest(format!(
            "{field} maksimal {MAX_SLUG_LEN} karakter"
        )));
    }

    if !slug
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '-')
    {
        return Err(AppError::BadRequest(format!(
            "{field} hanya boleh huruf, angka, dan hyphen"
        )));
    }

    Ok(())
}

/// Validasi panjang field teks.
pub fn validate_len(field: &str, value: &str, max: usize) -> Result<(), AppError> {
    if value.chars().count() > max {
        return Err(AppError::BadRequest(format!(
            "{field} maksimal {max} karakter"
        )));
    }

    Ok(())
}

/// Escape wildcard `ILIKE` supaya `%` dan `_` diperlakukan sebagai literal.
pub fn escape_like(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for character in input.chars() {
        if matches!(character, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// Validasi isi entry terhadap skema content type.
///
/// Dua bentuk skema yang didukung:
/// - JSON Schema ringkas: `{"type":"object","properties":{"title":{"type":"string","required":true}}}`
/// - Peta sederhana: `{"title":"string","body":"text"}` — semua field wajib ada.
///
/// Skema kosong atau bentuk yang tidak dikenali dilewati, supaya content type
/// tanpa skema tetap bisa dipakai.
pub fn validate_against_schema(data: &Value, schema: &Value) -> Result<(), AppError> {
    let Some(fields) = schema.as_object() else {
        return Ok(());
    };

    if fields.is_empty() {
        return Ok(());
    }

    if !data.is_object() {
        return Err(AppError::BadRequest(
            "data entry harus berupa objek JSON".to_string(),
        ));
    }

    if let Some(properties) = fields.get("properties").and_then(Value::as_object) {
        for (name, definition) in properties {
            let required = definition
                .get("required")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let expected = definition.get("type").and_then(Value::as_str);

            match data.get(name) {
                Some(value) => {
                    if let Some(expected) = expected {
                        check_type(name, value, expected)?;
                    }
                }
                None if required => {
                    return Err(AppError::BadRequest(format!("field '{name}' wajib diisi")));
                }
                None => {}
            }
        }

        return Ok(());
    }

    for (name, expected) in fields {
        if name == "type" {
            continue;
        }

        let Some(value) = data.get(name) else {
            return Err(AppError::BadRequest(format!("field '{name}' wajib diisi")));
        };

        if let Some(expected) = expected.as_str() {
            check_type(name, value, expected)?;
        }
    }

    Ok(())
}

/// Cocokkan nilai dengan tipe yang diharapkan pada skema.
fn check_type(name: &str, value: &Value, expected: &str) -> Result<(), AppError> {
    let matches = match expected {
        "string" | "text" => value.is_string(),
        "number" | "float" => value.is_number(),
        "integer" | "int" => value.is_i64() || value.is_u64(),
        "boolean" | "bool" => value.is_boolean(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        _ => true,
    };

    if matches {
        Ok(())
    } else {
        Err(AppError::BadRequest(format!(
            "field '{name}' harus bertipe {expected}"
        )))
    }
}
