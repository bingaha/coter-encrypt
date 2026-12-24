use std::{
 fs,
 path::{Path, PathBuf},
 time::Duration,
};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool, Row};

const CONFIG_FILE_NAME: &str = "mysql-datasource.json";

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MysqlDatasourceConfig {
 pub host: String,
 pub port: u16,
 pub database: String,
 pub username: String,
 #[serde(default, skip_serializing_if = "Option::is_none")]
 pub password: Option<String>,
 #[serde(default = "default_connect_timeout_seconds")]
 pub connect_timeout_seconds: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MysqlDatasourceConfigView {
 pub host: String,
 pub port: u16,
 pub database: String,
 pub username: String,
 pub has_password: bool,
 pub connect_timeout_seconds: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredMysqlDatasourceConfig {
 host: String,
 port: u16,
 database: String,
 username: String,
 #[serde(default, skip_serializing_if = "String::is_empty")]
 password: String,
 #[serde(default = "default_connect_timeout_seconds")]
 connect_timeout_seconds: u64,
}

#[derive(Debug, Clone)]
struct ResolvedMysqlDatasourceConfig {
 host: String,
 port: u16,
 database: String,
 username: String,
 password: String,
 connect_timeout_seconds: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CertQueryRequest {
 #[serde(default)]
 pub main_name: String,
 pub business_type: String,
 /// 地区编码（robot_template.area_id）。有值且主体名为空时，按“地区 + 办理类型”查询该地区全部单位。
 #[serde(default)]
 pub area_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CertQueryAreaOption {
 pub area_id: String,
 pub area_name: String,
 pub area_code: String,
 /// 该地区有效账号数（robot_website_account.login_key 去重）
 pub account_count: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualCertRequest {
 /// 目标账号编码（robot_website_account.login_key）
 pub login_key: String,
 /// 用户手动粘贴的 certInfo 明文 JSON
 pub cert_info: String,
 /// 办理项目，写入 assistant_cert.blxm
 #[serde(default)]
 pub blxm: Option<String>,
 /// 地区编码（拼音），写入 assistant_cert.area_code
 #[serde(default)]
 pub area_code: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualCertResponse {
 /// 可直接执行的 INSERT SQL（id 自增，不写入）
 pub sql: String,
 /// 写入 cert_info_enc 的密文（便于核对）
 pub cipher_text: String,
 /// 实际使用的凭证列：cert_info 或 cert_info_enc
 pub cert_column: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CertQueryAccount {
 pub id: Option<String>,
 pub company_name: Option<String>,
 pub login_key: String,
 pub business_type: Option<String>,
 pub dwbh: Option<String>,
 pub area_id: Option<String>,
 /// 地区编码（robot_template.area_code，拼音），用于生成本地凭证文件名
 pub area_code: Option<String>,
 /// 纳税人识别号，生成 INSERT 时为方便核对一并返回
 pub nsrsbh: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CertQueryCert {
 pub cert_info: String,
 pub update_time: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CertQueryItem {
 pub account: CertQueryAccount,
 pub cert: Option<CertQueryCert>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CertQueryResponse {
 pub items: Vec<CertQueryItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobotTaskFeedbackQueryRequest {
 pub task_id: String,
 #[serde(default)]
 pub schema_name: Option<String>,
 #[serde(default)]
 pub status_condition: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RobotTaskUserFeedbackRow {
 pub id: String,
 pub status: Option<String>,
 pub msg: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RobotTaskUserInsFeedbackRow {
 pub id: String,
 pub task_user_id: Option<String>,
 pub status: Option<String>,
 pub msg: Option<String>,
 pub feedback_ed: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RobotTaskFeedbackQueryResponse {
 pub task_users: Vec<RobotTaskUserFeedbackRow>,
 pub task_user_ins: Vec<RobotTaskUserInsFeedbackRow>,
}

pub async fn load_mysql_datasource_config() -> Result<Option<MysqlDatasourceConfigView>, String> {
 let Some(stored) = read_stored_config()? else {
 return Ok(None);
 };

 Ok(Some(to_config_view(&stored)))
}

pub async fn save_mysql_datasource_config(
 config: MysqlDatasourceConfig,
) -> Result<MysqlDatasourceConfigView, String> {
 validate_config(&config)?;

 let previous = read_stored_config()?;
 let password = match config.password {
 Some(password) if !password.is_empty() => password,
 _ => previous
 .as_ref()
 .map(|p| p.password.clone())
 .unwrap_or_default(),
 };

 if password.is_empty() {
 return Err("数据库密码不能为空".to_string());
 }

 let stored = StoredMysqlDatasourceConfig {
 host: config.host.trim().to_string(),
 port: config.port,
 database: config.database.trim().to_string(),
 username: config.username.trim().to_string(),
 password,
 connect_timeout_seconds: config.connect_timeout_seconds,
 };

 write_stored_config(&stored)?;
 Ok(to_config_view(&stored))
}

pub async fn test_mysql_datasource(config: Option<MysqlDatasourceConfig>) -> Result<(), String> {
 let stored = resolve_config(config)?;
 let pool = connect_pool(&stored).await?;
 sqlx::query("SELECT 1")
 .execute(&pool)
 .await
 .map_err(|error| format!("测试 MySQL 连接失败: {error}"))?;
 pool.close().await;

 Ok(())
}

pub async fn query_cert_info(request: CertQueryRequest) -> Result<CertQueryResponse, String> {
 let main_name = request.main_name.trim();
 let business_type = request.business_type.trim();
 let area_id = request
 .area_id
 .as_deref()
 .map(|value| value.trim())
 .filter(|value| !value.is_empty());

 if business_type.is_empty() {
 return Err("办理类型不能为空".to_string());
 }

 if main_name.is_empty() && area_id.is_none() {
 return Err("主体名和地区至少填写一".to_string());
 }

 let stored = resolve_config(None)?;
 let pool = connect_pool(&stored).await?;
 let cols = resolve_assistant_cert_columns(&pool).await?;
 let accounts = query_accounts(&pool, main_name, business_type, area_id).await?;
 let mut items = Vec::with_capacity(accounts.len());

 for account in accounts {
 let cert = query_latest_cert(&pool, &cols, &account.login_key).await?;
 items.push(CertQueryItem { account, cert });
 }

 pool.close().await;
 Ok(CertQueryResponse { items })
}

/// 查询地区选项：只返回“有效账号 + 有效网站”组合下真实存在数据的地区，按账号数倒序。
pub async fn list_cert_query_areas() -> Result<Vec<CertQueryAreaOption>, String> {
  let stored = resolve_config(None)?;
  let pool = connect_pool(&stored).await?;

  let rows = sqlx::query(
    r#"
    SELECT CAST(rw.area_id AS CHAR) AS area_id,
           COALESCE(rt.area_name, CONCAT('地区', rw.area_id)) AS area_name,
           COALESCE(rt.area_code, '') AS area_code,
           COUNT(DISTINCT rwa.login_key) AS account_count
    FROM robot_website_account rwa
    JOIN robot_account ra ON rwa.account_id = ra.id
    JOIN robot_website rw ON rwa.website_id = rw.id
    LEFT JOIN robot_template rt ON rt.area_id = rw.area_id
    WHERE rwa.valid = 1
      AND ra.status = 1
      AND rw.valid = 1
      AND rw.area_id > 0
    GROUP BY rw.area_id, rt.area_name, rt.area_code
    ORDER BY account_count DESC, rw.area_id
    "#,
  )
  .fetch_all(&pool)
  .await
  .map_err(|error| format!("查询地区列表失败: {error}"))?;

  let areas = rows
    .into_iter()
    .map(|row| CertQueryAreaOption {
      area_id: row.try_get::<String, _>("area_id").unwrap_or_default(),
      area_name: row.try_get::<String, _>("area_name").unwrap_or_default(),
      area_code: row.try_get::<String, _>("area_code").unwrap_or_default(),
      account_count: row.try_get::<i64, _>("account_count").unwrap_or(0),
    })
    .collect();

  pool.close().await;
  Ok(areas)
}

/// 手动填写 certInfo：校验 JSON → 按网厅口径加密 → 生成 assistant_cert 的 INSERT SQL。
pub async fn build_manual_cert_insert(request: ManualCertRequest) -> Result<ManualCertResponse, String> {
  let login_key = request.login_key.trim().to_string();
  if login_key.is_empty() {
    return Err("login_key 不能为空".to_string());
  }

  let stored = resolve_config(None)?;
  let pool = connect_pool(&stored).await?;
  let cols = resolve_assistant_cert_columns(&pool).await?;
  pool.close().await;

  let is_enc = cols.cert_column == "cert_info_enc";
  let plain = crate::cert_info_sql::normalize_cert_info(&request.cert_info)?;
  let cipher_text = if is_enc {
    crate::cert_info_sql::encrypt_cert_info(&plain)?
  } else {
    String::new()
  };

  let sql = crate::cert_info_sql::build_insert_sql(
    &cols,
    &crate::cert_info_sql::ManualCertSqlInput {
      account_code: login_key,
      cert_info: plain,
      blxm: request.blxm,
      area_code: request.area_code,
      cert_column_is_enc: is_enc,
    },
  )?;

  Ok(ManualCertResponse {
    sql,
    cipher_text,
    cert_column: cols.cert_column,
  })
}

pub async fn query_robot_task_feedback_data(
 request: RobotTaskFeedbackQueryRequest,
) -> Result<RobotTaskFeedbackQueryResponse, String> {
 let task_id = parse_task_id(&request.task_id)?;
 let schema_name = normalize_schema_name(request.schema_name.as_deref())?;
 let stored = resolve_config(None)?;
 let pool = connect_pool(&stored).await?;

 let status_condition = parse_optional_task_id(request.status_condition.as_deref())?;
 let task_users =
 query_robot_task_users(&pool, task_id, status_condition, schema_name.as_deref()).await?;
 let task_user_ins =
 query_robot_task_user_ins(&pool, task_id, status_condition, schema_name.as_deref())
 .await?;

 pool.close().await;
 Ok(RobotTaskFeedbackQueryResponse {
 task_users,
 task_user_ins,
 })
}

async fn query_accounts(
 pool: &MySqlPool,
 main_name: &str,
 business_type: &str,
 area_id: Option<&str>,
) -> Result<Vec<CertQueryAccount>, String> {
 // 主体名按“包含”模糊筛选（选了地区时同样生效）；两个条件都为空时由上层拒绝。
 // 输入里的 % _ \ 由 escape_like_pattern 转义，避免被当作通配符。
 let main_pattern = escape_like_pattern(main_name);
 let main_clause = if main_name.is_empty() { "" } else { " AND ra.main_name LIKE ?" };
 let area_clause = if area_id.is_some() { " AND rw.area_id = ?" } else { "" };
 let sql = format!(
 r#"
 SELECT CAST(rwa.id AS CHAR) AS id,
 ra.main_name AS company_name,
 rwa.login_key,
 rw.blxm AS business_type,
 rwa.dwbh,
 CAST(rw.area_id AS CHAR) AS area_id,
 COALESCE(rt.area_code, '') AS area_code,
 CAST(ra.nsrsbh AS CHAR) AS nsrsbh
 FROM robot_website_account rwa
 JOIN robot_account ra ON rwa.account_id = ra.id
 JOIN robot_website rw ON rwa.website_id = rw.id
 LEFT JOIN robot_template rt ON rt.area_id = rw.area_id
 WHERE rw.blxm = ?{main_clause}{area_clause}
 AND rwa.valid = 1
 AND ra.status = 1
 AND rw.valid = 1
 ORDER BY ra.main_name, rwa.id
 "#,
 );
 let mut query = sqlx::query(&sql).bind(business_type);
 if !main_name.is_empty() {
 query = query.bind(&main_pattern);
 }
 if let Some(area_id) = area_id {
 query = query.bind(area_id);
 }
 let rows = query
 .fetch_all(pool)
 .await
 .map_err(|error| format!("查询账号失败: {error}"))?;

 rows.into_iter()
 .map(|row| {
 let login_key: Option<String> = row
 .try_get("login_key")
 .map_err(|error| format!("读取 login_key 失败: {error}"))?;
 let login_key = login_key
 .map(|value| value.trim().to_string())
 .filter(|value| !value.is_empty())
 .ok_or_else(|| "账号记录缺少 login_key".to_string())?;

 Ok(CertQueryAccount {
 id: row.try_get("id").unwrap_or(None),
 company_name: row.try_get("company_name").unwrap_or(None),
 login_key,
 business_type: row.try_get("business_type").unwrap_or(None),
 dwbh: row.try_get("dwbh").unwrap_or(None),
 area_id: row.try_get("area_id").unwrap_or(None),
 area_code: row.try_get("area_code").unwrap_or(None),
 nsrsbh: row.try_get("nsrsbh").unwrap_or(None),
 })
 })
 .collect()
}

async fn resolve_assistant_cert_columns(
  pool: &MySqlPool,
) -> Result<crate::cert_info_sql::AssistantCertColumns, String> {
  let rows = sqlx::query(
    r#"
    SELECT COLUMN_NAME
    FROM information_schema.COLUMNS
    WHERE TABLE_SCHEMA = DATABASE()
      AND TABLE_NAME = 'assistant_cert'
    "#,
  )
  .fetch_all(pool)
  .await
  .map_err(|error| format!("检测 assistant_cert 表结构失败: {error}"))?;

  let mut names: Vec<String> = rows
    .into_iter()
    .filter_map(|row| row.try_get::<String, _>("COLUMN_NAME").ok())
    .collect();
  names.sort();
  let has = |name: &str| names.iter().any(|n| n == name);

  let cert_column = if has("cert_info") {
    "cert_info".to_string()
  } else if has("cert_info_enc") {
    "cert_info_enc".to_string()
  } else {
    return Err("assistant_cert 表缺少 cert_info / cert_info_enc 列，请联系 DBA 确认表结构".to_string());
  };

  Ok(crate::cert_info_sql::AssistantCertColumns {
    cert_column,
    has_area_code: has("area_code"),
    has_blxm: has("blxm"),
    has_create_time: has("create_time"),
    has_update_time: has("update_time"),
    has_last_check_time: has("last_check_time"),
    has_member_id: has("member_id"),
    has_business_type: has("business_type"),
    has_website_type: has("website_type"),
    has_insurance_types: has("insurance_types"),
    has_cert_type: has("cert_type"),
    has_union_code: has("union_code"),
    has_valid: has("valid"),
  })
}

async fn query_latest_cert(
 pool: &MySqlPool,
 cols: &crate::cert_info_sql::AssistantCertColumns,
 account_code: &str,
) -> Result<Option<CertQueryCert>, String> {
 let cert_column = format!("`{}`", cols.cert_column);
 let is_enc = cols.cert_column == "cert_info_enc";
 // assistant_cert.cert_info 在新库中已改为 cert_info_enc（加密存储），按实际存在的列动态查询，
 // 并统一别名为 cert_info，保持前端接口不变。
 let sql = format!(
 r#"
 SELECT {cert_column} AS cert_info,
 CAST(update_time AS CHAR) AS update_time
 FROM assistant_cert
 WHERE account_code = ?
 AND valid = 1
 ORDER BY update_time DESC
 LIMIT 1
 "#
 );
 let row = sqlx::query(&sql)
 .bind(account_code)
 .fetch_optional(pool)
 .await
 .map_err(|error| format!("查询 cert_info 失败: {error}"))?;

 row.map(|row| {
 let raw: Option<String> = row
 .try_get("cert_info")
 .map_err(|error| format!("读取 cert_info 失败: {error}"))?;
 let raw = raw.unwrap_or_default();
 // 新库 cert_info_enc 为加密存储：查询成功后在本机解密，页面最终展示解密后的 JSON 明文。
 // 解密为独立实现（crate::cert_info_decrypt），不复用加解密工具代码。
 let cert_info = if is_enc && !raw.trim().is_empty() {
 crate::cert_info_decrypt::decrypt_cert_info_enc(&raw).map_err(|error| {
 format!("cert_info_enc 解密失败（account_code={account_code}）: {error}")
 })?
 } else {
 raw
 };
 Ok(CertQueryCert {
 cert_info,
 update_time: row.try_get("update_time").unwrap_or(None),
 })
 })
 .transpose()
}

async fn query_robot_task_users(
 pool: &MySqlPool,
 task_id: i64,
 status_condition: Option<i64>,
 schema_name: Option<&str>,
) -> Result<Vec<RobotTaskUserFeedbackRow>, String> {
 let table = qualify_table_name(schema_name, "robot_task_user");
 let status_clause = if status_condition.is_some() {
 " AND status = ?"
 } else {
 ""
 };
 let sql = format!(
 r#"
 SELECT CAST(id AS CHAR) AS id,
 CAST(status AS CHAR) AS status,
 msg
 FROM {table}
 WHERE task_id = ?{status_clause}
 ORDER BY id
 "#
 );

 let mut query = sqlx::query(&sql).bind(task_id);
 if let Some(sc) = status_condition {
 query = query.bind(sc);
 }
 let rows = query
 .fetch_all(pool)
 .await
 .map_err(|error| format!("查询 robot_task_user 失败: {error}"))?;

 rows.into_iter()
 .map(|row| {
 let id: Option<String> = row
 .try_get("id")
 .map_err(|error| format!("读取 robot_task_user.id 失败: {error}"))?;
 let id = id
 .map(|value| value.trim().to_string())
 .filter(|value| !value.is_empty())
 .ok_or_else(|| "robot_task_user 记录缺少 id".to_string())?;

 Ok(RobotTaskUserFeedbackRow {
 id,
 status: row.try_get("status").unwrap_or(None),
 msg: row.try_get("msg").unwrap_or(None),
 })
 })
 .collect()
}

async fn query_robot_task_user_ins(
 pool: &MySqlPool,
 task_id: i64,
 status_condition: Option<i64>,
 schema_name: Option<&str>,
) -> Result<Vec<RobotTaskUserInsFeedbackRow>, String> {
 let table = qualify_table_name(schema_name, "robot_task_user_ins");
 let status_clause = if status_condition.is_some() {
 " AND status = ?"
 } else {
 ""
 };
 let sql = format!(
 r#"
 SELECT CAST(id AS CHAR) AS id,
 CAST(task_user_id AS CHAR) AS task_user_id,
 CAST(status AS CHAR) AS status,
 msg,
 CAST(feedback_ed AS CHAR) AS feedback_ed
 FROM {table}
 WHERE task_id = ?{status_clause}
 ORDER BY id
 "#
 );

 let mut query = sqlx::query(&sql).bind(task_id);
 if let Some(sc) = status_condition {
 query = query.bind(sc);
 }
 let rows = query
 .fetch_all(pool)
 .await
 .map_err(|error| format!("查询 robot_task_user_ins 失败: {error}"))?;

 rows.into_iter()
 .map(|row| {
 let id: Option<String> = row
 .try_get("id")
 .map_err(|error| format!("读取 robot_task_user_ins.id 失败: {error}"))?;
 let id = id
 .map(|value| value.trim().to_string())
 .filter(|value| !value.is_empty())
 .ok_or_else(|| "robot_task_user_ins 记录缺少 id".to_string())?;

 Ok(RobotTaskUserInsFeedbackRow {
 id,
 task_user_id: row.try_get("task_user_id").unwrap_or(None),
 status: row.try_get("status").unwrap_or(None),
 msg: row.try_get("msg").unwrap_or(None),
 feedback_ed: row.try_get("feedback_ed").unwrap_or(None),
 })
 })
 .collect()
}

async fn connect_pool(config: &ResolvedMysqlDatasourceConfig) -> Result<MySqlPool, String> {
 let url = format!(
 "mysql://{}:{}@{}:{}/{}",
 percent_encode(&config.username),
 percent_encode(&config.password),
 config.host.trim(),
 config.port,
 percent_encode(&config.database)
 );

 MySqlPoolOptions::new()
 .max_connections(2)
 .acquire_timeout(Duration::from_secs(config.connect_timeout_seconds))
 .connect(&url)
 .await
 .map_err(|error| format!("连接 MySQL 失败: {error}"))
}

/// 把主体名包装成 LIKE 的“包含”模式：转义 `%`、`_`、`\`，避免用户输入被当作通配符。
fn escape_like_pattern(input: &str) -> String {
  let escaped = input
    .replace('\\', "\\\\")
    .replace('%', "\\%")
    .replace('_', "\\_");
  format!("%{escaped}%")
}

fn parse_task_id(input: &str) -> Result<i64, String> {
 let trimmed = input.trim();

 if trimmed.is_empty() {
 return Err("task_id 不能为空".to_string());
 }

 if !trimmed.chars().all(|char| char.is_ascii_digit()) {
 return Err("task_id 只能包含数字".to_string());
 }

 let normalized = trimmed.trim_start_matches('0');
 let normalized = if normalized.is_empty() {
 "0"
 } else {
 normalized
 };
 let task_id = normalized
 .parse::<i64>()
 .map_err(|_| "task_id 超出支持范围".to_string())?;

 if task_id <= 0 {
 return Err("task_id 必须大于 0".to_string());
 }

 Ok(task_id)
}

fn parse_optional_task_id(value: Option<&str>) -> Result<Option<i64>, String> {
 match value {
 Some(input) if !input.trim().is_empty() => parse_task_id(input).map(Some),
 _ => Ok(None),
 }
}
fn normalize_schema_name(input: Option<&str>) -> Result<Option<String>, String> {
 let Some(input) = input else {
 return Ok(None);
 };

 let trimmed = input.trim();
 if trimmed.is_empty() {
 return Ok(None);
 }

 if !trimmed
 .chars()
 .all(|char| char.is_ascii_alphanumeric() || char == '_')
 {
 return Err("库名只能包含字母、数字和下划线".to_string());
 }

 Ok(Some(trimmed.to_string()))
}

fn qualify_table_name(schema_name: Option<&str>, table_name: &str) -> String {
 match schema_name {
 Some(schema_name) => format!("`{schema_name}`.`{table_name}`"),
 None => format!("`{table_name}`"),
 }
}

fn resolve_config(
 incoming: Option<MysqlDatasourceConfig>,
) -> Result<ResolvedMysqlDatasourceConfig, String> {
 match incoming {
 Some(config) => {
 validate_config(&config)?;
 Ok(ResolvedMysqlDatasourceConfig {
 host: config.host.trim().to_string(),
 port: config.port,
 database: config.database.trim().to_string(),
 username: config.username.trim().to_string(),
 password: config.password.unwrap_or_default(),
 connect_timeout_seconds: config.connect_timeout_seconds,
 })
 }
 None => {
 let stored =
 read_stored_config()?.ok_or_else(|| "请先配置 MySQL 数据源".to_string())?;
 Ok(ResolvedMysqlDatasourceConfig {
 host: stored.host,
 port: stored.port,
 database: stored.database,
 username: stored.username,
 password: stored.password,
 connect_timeout_seconds: stored.connect_timeout_seconds,
 })
 }
 }
}

fn validate_config(config: &MysqlDatasourceConfig) -> Result<(), String> {
 if config.host.trim().is_empty() {
 return Err("数据库地址不能为空".to_string());
 }

 if config.port == 0 {
 return Err("数据库端口不合法".to_string());
 }

 if config.database.trim().is_empty() {
 return Err("数据库名不能为空".to_string());
 }

 if config.username.trim().is_empty() {
 return Err("数据库账号不能为空".to_string());
 }

 if config.connect_timeout_seconds == 0 {
 return Err("连接超时时间必须大于 0".to_string());
 }

 Ok(())
}

fn read_stored_config() -> Result<Option<StoredMysqlDatasourceConfig>, String> {
 let path = config_path()?;

 if !path.is_file() {
 return Ok(None);
 }

 let content = fs::read_to_string(&path)
 .map_err(|error| format!("读取数据源配置失败 {}: {error}", path.display()))?;
 let stored: StoredMysqlDatasourceConfig =
 serde_json::from_str(&content).map_err(|error| format!("解析数据源配置失败: {error}"))?;

 Ok(Some(stored))
}

fn write_stored_config(config: &StoredMysqlDatasourceConfig) -> Result<(), String> {
 let path = config_path()?;
 let parent = path
 .parent()
 .ok_or_else(|| format!("数据源配置路径不合法: {}", path.display()))?;

 fs::create_dir_all(parent)
 .map_err(|error| format!("创建数据源配置目录失败 {}: {error}", parent.display()))?;

 let content = serde_json::to_string_pretty(config)
 .map_err(|error| format!("序列化数据源配置失败: {error}"))?;
 fs::write(&path, content)
 .map_err(|error| format!("保存数据源配置失败 {}: {error}", path.display()))
}

fn to_config_view(config: &StoredMysqlDatasourceConfig) -> MysqlDatasourceConfigView {
 MysqlDatasourceConfigView {
 host: config.host.clone(),
 port: config.port,
 database: config.database.clone(),
 username: config.username.clone(),
 has_password: !config.password.is_empty(),
 connect_timeout_seconds: config.connect_timeout_seconds,
 }
}

fn config_path() -> Result<PathBuf, String> {
 let dirs = ProjectDirs::from("com", "coter", "CoterEncrypt")
 .ok_or_else(|| "无法定位应用配置目录".to_string())?;

 Ok(dirs.config_dir().join(CONFIG_FILE_NAME))
}

fn default_connect_timeout_seconds() -> u64 {
 8
}

fn percent_encode(input: &str) -> String {
 input
 .bytes()
 .flat_map(|byte| match byte {
 b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
 vec![byte as char]
 }
 _ => format!("%{byte:02X}").chars().collect(),
 })
 .collect()
}

#[allow(dead_code)]
fn config_file_exists_in(path: &Path) -> bool {
 path.join(CONFIG_FILE_NAME).is_file()
}

#[cfg(test)]
mod tests {
 use super::{
 normalize_schema_name, parse_task_id, escape_like_pattern, percent_encode, qualify_table_name,
 MysqlDatasourceConfig,
 };

 #[test]
 fn escape_like_pattern_wraps_and_escapes_wildcards() {
 assert_eq!(escape_like_pattern("万达"), "%万达%");
 assert_eq!(escape_like_pattern("100%"), "%100\\%%");
 assert_eq!(escape_like_pattern("a_b"), "%a\\_b%");
 }

 #[test]
 fn percent_encode_encodes_url_reserved_characters() {
 assert_eq!(percent_encode("user:name@db"), "user%3Aname%40db");
 assert_eq!(percent_encode("abc-_.~123"), "abc-_.~123");
 }

 #[test]
 fn config_default_timeout_is_deserialized() {
 let config: MysqlDatasourceConfig = serde_json::from_str(
 r#"{
 "host": "127.0.0.1",
 "port": 3306,
 "database": "robot",
 "username": "root",
 "password": "secret"
 }"#,
 )
 .unwrap();

 assert_eq!(config.connect_timeout_seconds, 8);
 }

 #[test]
 fn robot_task_query_helpers_validate_input() {
 assert_eq!(parse_task_id("0209425").unwrap(), 209425);
 assert!(parse_task_id("abc").is_err());
 assert!(parse_task_id("0").is_err());
 assert_eq!(
 normalize_schema_name(Some("platform_crawler")).unwrap(),
 Some("platform_crawler".to_string())
 );
 assert!(normalize_schema_name(Some("platform-crawler")).is_err());
 assert_eq!(
 qualify_table_name(Some("platform_crawler"), "robot_task_user"),
 "`platform_crawler`.`robot_task_user`"
 );
 }
}
