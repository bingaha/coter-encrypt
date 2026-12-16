//! 在线凭证查询：手动填写 certInfo 后，按网厅口径加密并生成 `assistant_cert` 的 INSERT SQL。
//!
//! 与 `cert_info_decrypt` 一样，本模块刻意不依赖“加解密工具”（`coter-core::crypto`
//! 或 `src-tauri::crypto`），只用第三方 `aes` / `ecb` / `base64` 基础库，避免后续
//! 加解密工具改版影响凭证查询。加密口径与 Java 侧 `CertInfoEncryptUtil.encrypt`
//! 完全一致：`AES-128-ECB-PKCS5Padding`，密钥 `7fK2pQ9mLx4Nw8Rc`，密文 Base64。

use aes::cipher::{block_padding::Pkcs7, BlockEncryptMut, KeyInit};
use aes::Aes128;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use ecb::Encryptor;
use serde_json::Value;

/// 网厅写入 `assistant_cert.cert_info_enc` 的 AES-128 密钥（与 Java 侧一致，不可更改）。
const CERT_INFO_KEY: &[u8] = b"7fK2pQ9mLx4Nw8Rc";

/// 现场确认的 `assistant_cert` 列清单（`information_schema.COLUMNS`）。
#[derive(Debug, Clone)]
pub struct AssistantCertColumns {
  /// 明文列 `cert_info`（旧库）或密文列 `cert_info_enc`（当前库），数据库里存在哪一个就用哪一个。
  pub cert_column: String,
  /// 是否存在这些列，决定是否在 INSERT 中显式写入。
  pub has_area_code: bool,
  pub has_blxm: bool,
  pub has_create_time: bool,
  pub has_update_time: bool,
  pub has_last_check_time: bool,
  pub has_member_id: bool,
  pub has_business_type: bool,
  pub has_website_type: bool,
  pub has_insurance_types: bool,
  pub has_cert_type: bool,
  pub has_union_code: bool,
  pub has_valid: bool,
}

#[derive(Debug, Clone)]
pub struct ManualCertSqlInput {
  pub account_code: String,
  pub cert_info: String,
  pub blxm: Option<String>,
  pub area_code: Option<String>,
  pub cert_column_is_enc: bool,
}

/// 把明文 certInfo 按网厅口径加密成 Base64 密文。
pub fn encrypt_cert_info(plain: &str) -> Result<String, String> {
  if plain.trim().is_empty() {
    return Err("certInfo 不能为空".to_string());
  }
  let encrypted = Encryptor::<Aes128>::new_from_slice(CERT_INFO_KEY)
    .map_err(|error| format!("certInfo 加密初始化失败: {error}"))?
    .encrypt_padded_vec_mut::<Pkcs7>(plain.as_bytes());
  Ok(STANDARD.encode(encrypted))
}

/// 校验 certInfo 是否为合法 JSON（支持一键粘贴时带 BOM / 首尾空白）。
pub fn normalize_cert_info(input: &str) -> Result<String, String> {
  let trimmed = input.trim().trim_start_matches('\u{feff}').trim();
  if trimmed.is_empty() {
    return Err("certInfo 不能为空".to_string());
  }
  let value: Value =
    serde_json::from_str(trimmed).map_err(|error| format!("certInfo 不是合法 JSON: {error}"))?;
  if !value.is_object() {
    return Err("certInfo 必须是 JSON 对象（形如 {\"cookies\":\"[...]\"}）".to_string());
  }
  Ok(trimmed.to_string())
}

fn sql_quote(value: &str) -> String {
  let escaped = value
    .replace('\\', "\\\\")
    .replace('\'', "\\'")
    .replace('\n', "\\n")
    .replace('\r', "\\r");
  format!("'{escaped}'")
}

/// 生成插入 `assistant_cert` 的 INSERT 语句。
///
/// 除 `id`（自增）外的列全部显式写入：时间列显式给 `NOW()`，避免依赖表默认值是否自动填充；
/// 数值/枚举列取与服务端一致的口径（`valid=1`、`member_id/business_type/website_type/cert_type=0`、
/// `insurance_types/union_code` 空串）。
pub fn build_insert_sql(cols: &AssistantCertColumns, input: &ManualCertSqlInput) -> Result<String, String> {
  let account_code = input.account_code.trim();
  if account_code.is_empty() {
    return Err("account_code（login_key）不能为空".to_string());
  }
  if cols.cert_column != "cert_info" && cols.cert_column != "cert_info_enc" {
    return Err(format!(
      "未知的凭证列: {}（应为 cert_info 或 cert_info_enc）",
      cols.cert_column
    ));
  }

  let plain = normalize_cert_info(&input.cert_info)?;
  let stored_value = if input.cert_column_is_enc {
    encrypt_cert_info(&plain)?
  } else {
    plain
  };

  let mut columns = vec!["`account_code`".to_string(), format!("`{}`", cols.cert_column)];
  let mut values = vec![sql_quote(account_code), sql_quote(&stored_value)];

  if cols.has_create_time {
    columns.push("`create_time`".to_string());
    values.push("NOW()".to_string());
  }
  if cols.has_update_time {
    columns.push("`update_time`".to_string());
    values.push("NOW()".to_string());
  }
  if cols.has_last_check_time {
    columns.push("`last_check_time`".to_string());
    values.push("NOW()".to_string());
  }
  if cols.has_member_id {
    columns.push("`member_id`".to_string());
    values.push("0".to_string());
  }
  if cols.has_valid {
    columns.push("`valid`".to_string());
    values.push("1".to_string());
  }
  if cols.has_business_type {
    columns.push("`business_type`".to_string());
    values.push("0".to_string());
  }
  if cols.has_website_type {
    columns.push("`website_type`".to_string());
    values.push("1".to_string());
  }
  if cols.has_insurance_types {
    columns.push("`insurance_types`".to_string());
    values.push("''".to_string());
  }
  if cols.has_area_code {
    columns.push("`area_code`".to_string());
    values.push(sql_quote(input.area_code.as_deref().unwrap_or("").trim()));
  }
  if cols.has_blxm {
    columns.push("`blxm`".to_string());
    values.push(sql_quote(input.blxm.as_deref().unwrap_or("").trim()));
  }
  if cols.has_cert_type {
    columns.push("`cert_type`".to_string());
    values.push("0".to_string());
  }
  if cols.has_union_code {
    columns.push("`union_code`".to_string());
    values.push("''".to_string());
  }

  Ok(format!(
    "INSERT INTO `assistant_cert` (\n  {}\n) VALUES (\n  {}\n);",
    columns.join(",\n  "),
    values.join(",\n  ")
  ))
}

#[cfg(test)]
mod tests {
  use super::*;

  fn full_columns() -> AssistantCertColumns {
    AssistantCertColumns {
      cert_column: "cert_info_enc".to_string(),
      has_area_code: true,
      has_blxm: true,
      has_create_time: true,
      has_update_time: true,
      has_last_check_time: true,
      has_member_id: true,
      has_business_type: true,
      has_website_type: true,
      has_insurance_types: true,
      has_cert_type: true,
      has_union_code: true,
      has_valid: true,
    }
  }

  #[test]
  fn encrypt_round_trips_with_decrypt_module() {
    let plain = r#"{"cookies":"[{\"name\":\"SESSION\",\"value\":\"abc\"}]"}"#;
    let cipher = encrypt_cert_info(plain).unwrap();
    let back = crate::cert_info_decrypt::decrypt_cert_info_enc(&cipher).unwrap();
    assert_eq!(back, plain);
  }

  /// 与 Java `CertInfoEncryptUtil.encrypt` 指纹对齐的固定密文（明文见下方断言）。
  #[test]
  fn encrypt_matches_java_fingerprint() {
    let plain = r#"{"cookies":"[{\"name\":\"SESSION\",\"value\":\"abc\"}]","dwzh":"55196"}"#;
    let expected = "Xca22apxIr4I+wjtLmpOO3Ahnp3py1Kj0Kzpv1qqETzoL9hZw6KyJg/JoOH+nidREPHDskuu2aQY3coKPyB5VYSf6e57oDGq8ATVDMP66DI=";
    assert_eq!(encrypt_cert_info(plain).unwrap(), expected);
  }

  #[test]
  fn insert_sql_has_no_id_and_all_other_columns() {
    let input = ManualCertSqlInput {
      account_code: "abc123".to_string(),
      cert_info: r#"{"cookies":"[]"}"#.to_string(),
      blxm: Some("公积金".to_string()),
      area_code: Some("nanjing".to_string()),
      cert_column_is_enc: true,
    };
    let sql = build_insert_sql(&full_columns(), &input).unwrap();
    assert!(sql.starts_with("INSERT INTO `assistant_cert` ("));
    assert!(!sql.contains("`id`"), "id 必须自增，不能写入: {sql}");
    for col in [
      "account_code",
      "cert_info_enc",
      "create_time",
      "update_time",
      "last_check_time",
      "member_id",
      "valid",
      "business_type",
      "website_type",
      "insurance_types",
      "area_code",
      "blxm",
      "cert_type",
      "union_code",
    ] {
      assert!(sql.contains(&format!("`{col}`")), "缺少列 {col}: {sql}");
    }
    assert!(sql.contains("NOW()"));
  }

  #[test]
  fn insert_sql_escapes_single_quotes() {
    let input = ManualCertSqlInput {
      account_code: "a'b".to_string(),
      cert_info: r#"{"k":"it's"}"#.to_string(),
      blxm: None,
      area_code: None,
      cert_column_is_enc: false,
    };
    let sql = build_insert_sql(&full_columns(), &input).unwrap();
    assert!(sql.contains("a\\'b"), "单引号需转义: {sql}");
  }

  #[test]
  fn rejects_invalid_cert_info() {
    let input = ManualCertSqlInput {
      account_code: "abc".to_string(),
      cert_info: "not json".to_string(),
      blxm: None,
      area_code: None,
      cert_column_is_enc: true,
    };
    assert!(build_insert_sql(&full_columns(), &input).is_err());
  }
}
