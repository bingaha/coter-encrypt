use std::{fs, net::SocketAddr, path::PathBuf, time::Duration};

use directories::ProjectDirs;
use futures_util::{SinkExt, StreamExt};
use rand::{distributions::Alphanumeric, Rng};
use serde::{Deserialize, Serialize};
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use blowfish::{
 cipher::{BlockEncrypt, KeyInit},
 Blowfish,
};
use serde_json::{json, Value};
use tauri_plugin_opener::OpenerExt;
use crate::http_client;
use crate::local_browser;
use crate::yunsheng_auth;
use tokio::{
 io::{AsyncReadExt, AsyncWriteExt},
 net::{TcpListener, TcpStream},
 time::timeout,
};
use tokio_tungstenite::{accept_hdr_async, tungstenite::handshake::server};
use url::{form_urlencoded, Url};

const CONFIG_DIR_QUALIFIER: &str = "com";
const CONFIG_DIR_ORGANIZATION: &str = "coter";
const CONFIG_DIR_APPLICATION: &str = "CoterEncrypt";
const PLUGIN_CONFIG_FILE_NAME: &str = "browser-bridge.json";
const URL_MAPPINGS_FILE_NAME: &str = "website-url-mappings.json";
const BRIDGE_TIMEOUT_SECONDS: u64 = 30;
const HTTP_REQUEST_LIMIT_BYTES: usize = 8192;
const AGENT_OPEN_API_BASE: &str = "https://gateway.yunsheng.cn/robot-api";
const AGENT_OPEN_WEBSITE_HALL_PATH: &str = "/boss/robotWebsite/openWebsiteHall";
const ID_ENCRYPTER_SALT: &[u8] = b"FZvIAvgfQRfKKzFjHi_hndypTFCSWVRl";

/// 插件 manifest 中 `key` 固定后生成的扩展 ID。
/// 桌面程序、网页端和插件三处必须使用同一个 ID。
pub const FIXED_BROWSER_EXTENSION_ID: &str = "kiimpmmmlfdnlemajkknpbmhiaaijdjm";

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserBridgeConfig {
 #[serde(default)]
 pub extension_id: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebsiteUrlMapping {
 pub area_id: String,
 pub business_type: String,
 pub url: String,
 #[serde(default, skip_serializing_if = "Option::is_none")]
 pub storage_rules: Option<Vec<StorageRule>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageRule {
 pub storage: String,
 pub key: String,
 pub source: StorageSource,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSource {
 #[serde(default, skip_serializing_if = "Option::is_none")]
 pub path: Option<String>,
 #[serde(default, skip_serializing_if = "Option::is_none")]
 pub value: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageItem {
 pub storage: String,
 pub key: String,
 pub value: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenWithCookiesRequest {
 pub area_id: String,
 pub business_type: String,
 pub cert_info: String,
 #[serde(default)]
 pub browser_id: Option<String>,
}

/// 通过智能体查询登录凭证打开网厅；本机网站配置优先覆盖智能体返回的内容。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenWithAgentRequest {
 pub website_account_id: String,
 #[serde(default)]
 pub area_id: String,
 #[serde(default)]
 pub business_type: String,
 #[serde(default)]
 pub cert_info: String,
 #[serde(default)]
 pub browser_id: Option<String>,
}

/// 智能体打开网厅接口返回的数据。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentOpenWebsiteHallData {
 #[serde(default)]
 cookies: Option<Vec<BridgeCookie>>,
 #[serde(default)]
 storage_items: Option<Vec<StorageItem>>,
}

/// 直接指定目标 URL + Cookie 请求头字符串（供云生设置等场景，不走 area_id 映射）。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenUrlWithCookieHeaderRequest {
 pub target_url: String,
 pub cookie_header: String,
 #[serde(default)]
 pub browser_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenWithCookiesResponse {
 pub target_url: String,
 pub written: usize,
 pub errors: Vec<String>,
 #[serde(default, skip_serializing_if = "Option::is_none")]
 pub notice: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BridgePayload {
 r#type: &'static str,
 request_id: String,
 target_url: String,
 cookies: Vec<BridgeCookie>,
 #[serde(default, skip_serializing_if = "Vec::is_empty")]
 storage_items: Vec<StorageItem>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct BridgeCookie {
 #[serde(default, skip_serializing_if = "Option::is_none")]
 domain: Option<String>,
 /// chrome.cookies.set 的 url；须与 domain 同站。token_inner 固定为 gateway。
 #[serde(default, skip_serializing_if = "Option::is_none")]
 url: Option<String>,
 #[serde(default, skip_serializing_if = "Option::is_none")]
 expiration_date: Option<f64>,
 #[serde(default)]
 http_only: bool,
 name: String,
 #[serde(default = "default_cookie_path")]
 path: String,
 #[serde(default)]
 secure: bool,
 #[serde(default, skip_serializing_if = "Option::is_none")]
 same_site: Option<String>,
 value: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgeResult {
 r#type: Option<String>,
 request_id: Option<String>,
 ok: bool,
 #[serde(default)]
 written: usize,
 #[serde(default)]
 errors: Vec<String>,
}

pub fn load_browser_bridge_config() -> Result<BrowserBridgeConfig, String> {
    let path = browser_bridge_config_path()?;

    if !path.is_file() {
        return Ok(BrowserBridgeConfig {
            extension_id: FIXED_BROWSER_EXTENSION_ID.to_string(),
        });
    }

    let content = fs::read_to_string(&path)
        .map_err(|error| format!("读取浏览器插件配置失败 {}: {error}", path.display()))?;

    // 兼容旧配置文件：插件 ID 已由 manifest.key 固定，读取时统一覆盖。
    let _: BrowserBridgeConfig = serde_json::from_str(&content)
        .map_err(|error| format!("解析浏览器插件配置失败: {error}"))?;

    Ok(BrowserBridgeConfig {
        extension_id: FIXED_BROWSER_EXTENSION_ID.to_string(),
    })
}

pub fn save_browser_bridge_config(
    _config: BrowserBridgeConfig,
) -> Result<BrowserBridgeConfig, String> {
    let normalized = BrowserBridgeConfig {
        extension_id: FIXED_BROWSER_EXTENSION_ID.to_string(),
    };

    validate_extension_id(&normalized.extension_id)?;
    write_json_file(&browser_bridge_config_path()?, &normalized)?;

    Ok(normalized)
}

pub fn load_website_url_mappings() -> Result<Vec<WebsiteUrlMapping>, String> {
 let path = website_url_mappings_path()?;

 if !path.is_file() {
 let mappings = default_url_mappings();
 write_json_file(&path, &mappings)?;
 return Ok(mappings);
 }

 let content = fs::read_to_string(&path)
 .map_err(|error| format!("读取网站地址映射失败 {}: {error}", path.display()))?;
 let mappings: Vec<WebsiteUrlMapping> =
 serde_json::from_str(&content).map_err(|error| format!("解析网站地址映射失败: {error}"))?;

 validate_url_mappings(&mappings)?;
 Ok(mappings)
}

pub fn save_website_url_mapping(
 mapping: WebsiteUrlMapping,
) -> Result<Vec<WebsiteUrlMapping>, String> {
 let normalized = WebsiteUrlMapping {
 area_id: mapping.area_id.trim().to_string(),
 business_type: mapping.business_type.trim().to_string(),
 url: mapping.url.trim().to_string(),
 storage_rules: mapping.storage_rules,
 };

 validate_url_mappings(std::slice::from_ref(&normalized))?;

 let mut mappings = load_website_url_mappings()?;
 if let Some(existing) = mappings.iter_mut().find(|item| {
 item.area_id.trim() == normalized.area_id
 && item.business_type.trim() == normalized.business_type
 }) {
 *existing = normalized;
 } else {
 mappings.push(normalized);
 }

 validate_url_mappings(&mappings)?;
 write_json_file(&website_url_mappings_path()?, &mappings)?;

 Ok(mappings)
}

pub fn open_app_config_dir(app: tauri::AppHandle) -> Result<(), String> {
 let dir = app_config_dir()?;
 fs::create_dir_all(&dir)
 .map_err(|error| format!("创建应用配置目录失败 {}: {error}", dir.display()))?;
 let dir_display = dir.display().to_string();

 app.opener()
 .open_path(dir_display, None::<&str>)
 .map_err(|error| format!("打开应用配置目录失败: {error}"))
}

pub async fn open_default_browser_with_cookies(
 app: tauri::AppHandle,
 request: OpenWithCookiesRequest,
) -> Result<OpenWithCookiesResponse, String> {
 let mapping = find_mapping(&request.area_id, &request.business_type)?;
 let target_url = mapping.url.clone();
 let cookies = extract_cookies(&request.cert_info)?;
 let storage_items = resolve_storage_items(
 &request.cert_info,
 mapping.storage_rules.as_deref(),
 )?;

 if cookies.is_empty() && storage_items.is_empty() {
 return Err("cert_info 中未找到 cookies 或存储规则".to_string());
 }

 open_browser_bridge(
 app,
 target_url,
 cookies,
 storage_items,
 request_browser_id(request.browser_id.as_deref()),
 )
 .await
}

/// 通过智能体接口查询登录凭证并打开网厅。
///
/// 智能体返回登录地址、Cookie 和存储项；本机网站映射存在时，登录地址和存储规则优先覆盖智能体返回内容。
pub async fn open_default_browser_with_agent(
 app: tauri::AppHandle,
 request: OpenWithAgentRequest,
) -> Result<OpenWithCookiesResponse, String> {
 let account_id_text = request.website_account_id.trim();
 if account_id_text.is_empty() {
  return Err("网站账号 ID 为空，无法通过智能体打开".to_string());
 }
 let account_id = account_id_text
  .parse::<i64>()
  .map_err(|_| "网站账号 ID 格式不正确，无法通过智能体打开".to_string())?;

 // 打开地址和存储规则必须来自本机配置；本机未配置时直接报错，不使用智能体返回的网站配置。
 let mapping = find_mapping(&request.area_id, &request.business_type)?;
 let target_url = mapping.url.trim().to_string();
 let agent = query_agent_open_payload(Some(&app), account_id).await?;
 let cookies = agent
  .cookies
  .unwrap_or_default()
  .into_iter()
  .map(normalize_cookie)
  .collect::<Result<Vec<_>, _>>()?;
 let mut storage_items = agent.storage_items.unwrap_or_default();
 if let Some(rules) = mapping.storage_rules.as_deref() {
  let local_items = resolve_storage_items(&request.cert_info, Some(rules))?;
  storage_items = overlay_storage_items(storage_items, local_items);
 }

 if target_url.is_empty() {
  return Err("本机配置的网站地址为空，无法通过智能体打开".to_string());
 }
 let parsed = Url::parse(&target_url).map_err(|error| format!("登录地址不合法: {error}"))?;
 if !matches!(parsed.scheme(), "http" | "https") {
  return Err("登录地址只支持 http/https".to_string());
 }
 if cookies.is_empty() && storage_items.is_empty() {
  return Err("未获取到可写入浏览器的登录信息".to_string());
 }

 open_browser_bridge(
  app,
  target_url,
  cookies,
  storage_items,
  request_browser_id(request.browser_id.as_deref()),
 )
 .await
}

/// 将网站账号数字编号加密为智能体接口要求的编号字符串。
fn encode_agent_id(id: i64) -> Result<String, String> {
 let cipher: Blowfish = Blowfish::new_from_slice(ID_ENCRYPTER_SALT)
  .map_err(|error| format!("初始化编号加密失败: {error}"))?;
 let mut block: blowfish::cipher::Block<Blowfish> = Default::default();
 block.copy_from_slice(&id.to_be_bytes());
 cipher.encrypt_block(&mut block);
 let encoded = BASE64_STANDARD.encode(block);
 Ok(encoded
  .trim_end_matches('=')
  .replace('+', "-")
  .replace('/', "_"))
}

/// 按网站账号编号向智能体查询打开网厅所需的登录信息。
async fn query_agent_open_payload(
 app: Option<&tauri::AppHandle>,
 website_account_id: i64,
) -> Result<AgentOpenWebsiteHallData, String> {
 let proxy = http_client::load_http_proxy_config().unwrap_or_default();
 let client = yunsheng_auth::build_yunsheng_http_client(&proxy)?;
 let url = format!("{AGENT_OPEN_API_BASE}{AGENT_OPEN_WEBSITE_HALL_PATH}");
 let body = json!({ "id": encode_agent_id(website_account_id)? });

 let response = yunsheng_auth::with_auth_retry(app, |cookies| {
  let client = client.clone();
  let url = url.clone();
  let body = body.clone();
  async move {
   let builder = client.post(&url).json(&body);
   let builder = yunsheng_auth::apply_auth_headers(builder, &cookies);
   let response = builder
    .send()
    .await
    .map_err(|error| format!("请求智能体接口失败: {error}"))?;
   let status = response.status().as_u16();
   let text = response
    .text()
    .await
    .map_err(|error| format!("读取智能体接口响应失败: {error}"))?;
   let parsed: Value =
    serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }));
   Ok((status, parsed))
  }
 })
 .await?;

 let data = response
  .get("data")
  .filter(|value| !value.is_null())
  .ok_or_else(|| "智能体未返回打开网厅的数据".to_string())?;
 serde_json::from_value::<AgentOpenWebsiteHallData>(data.clone())
  .map_err(|error| format!("解析智能体返回的打开网厅数据失败: {error}"))
}

/// 用 Cookie 请求头字符串桥接打开指定 URL（不依赖 area_id 网站映射）。
pub async fn open_browser_with_url_cookie_header(
 app: tauri::AppHandle,
 request: OpenUrlWithCookieHeaderRequest,
) -> Result<OpenWithCookiesResponse, String> {
 let target_url = request.target_url.trim().to_string();
 if target_url.is_empty() {
 return Err("目标 URL 不能为空".to_string());
 }
 let parsed = Url::parse(&target_url)
 .map_err(|error| format!("目标 URL 不合法: {error}"))?;
 if !matches!(parsed.scheme(), "http" | "https") {
 return Err("目标 URL 只支持 http/https".to_string());
 }

 let cookies = cookies_from_header(&request.cookie_header, &target_url)?;
 if cookies.is_empty() {
 return Err("Cookie 为空或无法解析，请先配置完整 Cookie".to_string());
 }

 open_browser_bridge(
 app,
 target_url,
 cookies,
 Vec::new(),
 request_browser_id(request.browser_id.as_deref()),
 )
 .await
}

fn request_browser_id(value: Option<&str>) -> Option<String> {
 value
 .map(str::trim)
 .filter(|value| !value.is_empty() && *value != local_browser::DEFAULT_BROWSER_ID)
 .map(str::to_string)
}

async fn open_browser_bridge(
 app: tauri::AppHandle,
 target_url: String,
 cookies: Vec<BridgeCookie>,
 storage_items: Vec<StorageItem>,
 browser_id: Option<String>,
) -> Result<OpenWithCookiesResponse, String> {
 let config = load_browser_bridge_config()?;
 validate_extension_id(&config.extension_id)?;
 let target_browser = match browser_id.as_deref() {
 Some(id) => Some(local_browser::resolve_browser(id)?),
 None => None,
 };

 let request_id = random_token(18);
 let token = random_token(32);
 let listener = TcpListener::bind("127.0.0.1:0")
 .await
 .map_err(|error| format!("启动本地 WebSocket 失败: {error}"))?;
 let addr = listener
 .local_addr()
 .map_err(|error| format!("读取本地 WebSocket 端口失败: {error}"))?;

 let bridge_url = format!(
 "http://127.0.0.1:{}/bridge?token={}&extensionId={}",
 addr.port(),
 token,
 config.extension_id
 );

 let payload = BridgePayload {
 r#type: "openWithCookies",
 request_id: request_id.clone(),
 target_url: target_url.clone(),
 cookies,
 storage_items,
 };

 let notice = if let Some(browser) = target_browser.as_ref() {
 local_browser::open_url_in_browser(browser, &bridge_url)?
 } else {
 app.opener()
 .open_url(bridge_url, None::<&str>)
 .map_err(|error| format!("打开本地浏览器桥接页失败: {error}"))?;
 None
 };

 let result = timeout(
 Duration::from_secs(BRIDGE_TIMEOUT_SECONDS),
 serve_bridge_once(listener, addr, token, request_id, payload),
 )
 .await
 .map_err(|_| match target_browser.as_ref() {
 Some(browser) => format!(
 "等待浏览器插件响应超时，请确认浏览器「{}」已安装并启用 Cookie Bridge 插件",
 browser.name
 ),
 None => "等待浏览器插件响应超时，请确认默认浏览器已安装并启用 Cookie Bridge 插件"
 .to_string(),
 })?;
 let result = result?;

 Ok(OpenWithCookiesResponse {
 target_url,
 written: result.written,
 errors: result.errors,
 notice,
 })
}

async fn serve_bridge_once(
 listener: TcpListener,
 addr: SocketAddr,
 token: String,
 request_id: String,
 payload: BridgePayload,
) -> Result<BridgeResult, String> {
 loop {
 let (stream, _) = listener
 .accept()
 .await
 .map_err(|error| format!("等待浏览器插件连接失败: {error}"))?;

 if is_websocket_connection(&stream).await? {
 return serve_websocket_connection(stream, addr, &token, request_id, payload).await;
 }

 serve_http_connection(stream, &token).await?;
 }
}

async fn serve_websocket_connection(
 stream: TcpStream,
 addr: SocketAddr,
 token: &str,
 request_id: String,
 payload: BridgePayload,
) -> Result<BridgeResult, String> {
 let mut accepted = false;
 let mut rejected_reason = String::new();

 let mut websocket = accept_hdr_async(stream, |request: &server::Request, response| {
 if request.uri().path() == "/ws" && query_contains_token(request.uri().query(), token) {
 accepted = true;
 Ok(response)
 } else {
 rejected_reason = "浏览器插件连接令牌不匹配".to_string();
 Err(server::ErrorResponse::new(Some(rejected_reason.clone())))
 }
 })
 .await
 .map_err(|error| {
 if rejected_reason.is_empty() {
 format!("建立 WebSocket 连接失败 {addr}: {error}")
 } else {
 rejected_reason
 }
 })?;

 if !accepted {
 return Err("浏览器插件连接未通过校验".to_string());
 }

 let payload_text = serde_json::to_string(&payload)
 .map_err(|error| format!("序列化浏览器打开任务失败: {error}"))?;
 websocket
 .send(tokio_tungstenite::tungstenite::Message::Text(
 payload_text.into(),
 ))
 .await
 .map_err(|error| format!("发送浏览器打开任务失败: {error}"))?;

 let Some(message) = websocket.next().await else {
 return Err("浏览器插件未返回执行结果".to_string());
 };
 let message = message.map_err(|error| format!("读取浏览器插件结果失败: {error}"))?;
 let text = message
 .to_text()
 .map_err(|error| format!("浏览器插件结果不是文本消息: {error}"))?;
 let result: BridgeResult =
 serde_json::from_str(text).map_err(|error| format!("解析浏览器插件结果失败: {error}"))?;

 if result.r#type.as_deref() != Some("openWithCookiesResult") {
 return Err("浏览器插件结果类型不正确".to_string());
 }

 if result.request_id.as_deref() != Some(&request_id) {
 return Err("浏览器插件结果 requestId 不匹配".to_string());
 }

 if !result.ok {
 let message = if result.errors.is_empty() {
 "浏览器插件写入 Cookie 失败".to_string()
 } else {
 result.errors.join("; ")
 };
 return Err(message);
 }

 Ok(result)
}

async fn is_websocket_connection(stream: &TcpStream) -> Result<bool, String> {
 let mut buffer = [0_u8; 1024];
 let read = stream
 .peek(&mut buffer)
 .await
 .map_err(|error| format!("读取浏览器桥接请求失败: {error}"))?;

 if read == 0 {
 return Ok(false);
 }

 let request_head = String::from_utf8_lossy(&buffer[..read]).to_ascii_lowercase();
 Ok(request_head.starts_with("get /ws") && request_head.contains("\r\nupgrade: websocket"))
}

async fn serve_http_connection(mut stream: TcpStream, token: &str) -> Result<(), String> {
 let request = read_http_request(&mut stream).await?;
 let response = build_http_response(&request, token);

 stream
 .write_all(response.as_bytes())
 .await
 .map_err(|error| format!("写入本地浏览器桥接页失败: {error}"))?;
 stream
 .shutdown()
 .await
 .map_err(|error| format!("关闭本地浏览器桥接连接失败: {error}"))
}

async fn read_http_request(stream: &mut TcpStream) -> Result<String, String> {
 let mut buffer = Vec::new();
 let mut chunk = [0_u8; 1024];

 loop {
 let read = stream
 .read(&mut chunk)
 .await
 .map_err(|error| format!("读取本地浏览器桥接请求失败: {error}"))?;

 if read == 0 {
 break;
 }

 buffer.extend_from_slice(&chunk[..read]);

 if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
 break;
 }

 if buffer.len() > HTTP_REQUEST_LIMIT_BYTES {
 return Err("本地浏览器桥接请求过大".to_string());
 }
 }

 String::from_utf8(buffer).map_err(|error| format!("本地浏览器桥接请求不是 UTF-8: {error}"))
}

fn build_http_response(request: &str, token: &str) -> String {
 let Some(first_line) = request.lines().next() else {
 return http_text_response("400 Bad Request", "请求不完整");
 };

 let mut parts = first_line.split_whitespace();
 let method = parts.next().unwrap_or_default();
 let target = parts.next().unwrap_or_default();

 if method != "GET" {
 return http_text_response("405 Method Not Allowed", "只支持 GET 请求");
 }

 if target.starts_with("/favicon.ico") {
 return "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n".to_string();
 }

 if !target.starts_with("/bridge") {
 return http_text_response("404 Not Found", "桥接页面不存在");
 }

 if !request_target_contains_token(target, token) {
 return http_text_response("403 Forbidden", "桥接令牌不正确");
 }

 http_html_response(bridge_page_html())
}

fn http_html_response(body: &str) -> String {
 format!(
 "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
 body.as_bytes().len(),
 body
 )
}

fn http_text_response(status: &str, message: &str) -> String {
 format!(
 "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
 message.as_bytes().len(),
 message
 )
}

fn bridge_page_html() -> &'static str {
 r#"<!doctype html>
<html lang="zh-CN">
 <head>
 <meta charset="UTF-8">
 <meta name="viewport" content="width=device-width, initial-scale=1.0">
 <title>Coter Cookie Bridge</title>
 <style>
 * { box-sizing: border-box; }
 body {
 min-width: 360px;
 min-height: 240px;
 margin: 0;
 display: grid;
 place-items: center;
 font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Arial, sans-serif;
 color: #1f2328;
 background: #f6f8fa;
 }
 main {
 width: min(420px, calc(100vw - 32px));
 padding: 28px;
 border: 1px solid #d8dee4;
 border-radius: 8px;
 background: #ffffff;
 box-shadow: 0 8px 24px rgba(140, 149, 159, 0.2);
 text-align: center;
 }
 .mark {
 width: 48px;
 height: 48px;
 margin: 0 auto 16px;
 display: grid;
 place-items: center;
 border-radius: 8px;
 color: #ffffff;
 background: #18a058;
 font-size: 22px;
 font-weight: 700;
 }
 h1 {
 margin: 0 0 10px;
 font-size: 20px;
 line-height: 1.25;
 }
 p {
 margin: 0;
 color: #57606a;
 font-size: 14px;
 line-height: 1.6;
 overflow-wrap: anywhere;
 }
 </style>
 </head>
 <body>
 <main>
 <div class="mark">C</div>
 <h1>正在写入登录态</h1>
 <p id="status">正在等待浏览器插件连接...</p>
 </main>
 </body>
</html>"#
}

fn request_target_contains_token(target: &str, expected_token: &str) -> bool {
 let query = target.split_once('?').map(|(_, query)| query);
 query_contains_token(query, expected_token)
}

fn query_contains_token(query: Option<&str>, expected_token: &str) -> bool {
 query
 .map(|query| {
 form_urlencoded::parse(query.as_bytes())
 .any(|(key, value)| key == "token" && value == expected_token)
 })
 .unwrap_or(false)
}

fn find_mapping(area_id: &str, business_type: &str) -> Result<WebsiteUrlMapping, String> {
 let area_id = area_id.trim();
 let business_type = business_type.trim();

 if area_id.is_empty() {
 return Err("area_id 为空，无法匹配网站地址".to_string());
 }

 if business_type.is_empty() {
 return Err("办理类型为空，无法匹配网站地址".to_string());
 }

 let mappings = load_website_url_mappings()?;
 mappings
 .into_iter()
 .find(|mapping| {
 mapping.area_id.trim() == area_id && mapping.business_type.trim() == business_type
 })
 .ok_or_else(|| format!("未配置网站地址映射: area_id={area_id}, 办理类型={business_type}"))
}

/// 按存储类型和键名用本机配置覆盖智能体返回的存储项，新键追加到末尾。
fn overlay_storage_items(base: Vec<StorageItem>, overrides: Vec<StorageItem>) -> Vec<StorageItem> {
 let mut result = base;
 for item in overrides {
  if let Some(existing) = result
   .iter_mut()
   .find(|current| current.storage == item.storage && current.key == item.key)
  {
   *existing = item;
  } else {
   result.push(item);
  }
 }
 result
}

/// assistant_cert.cert_info 已改为 cert_info_enc 加密存储时，查询返回的是 Base64 密文而非 JSON，
/// 下游解析会报“不是合法 JSON”。这里给出一句可操作的提示，避免用户误以为是数据缺失。
fn cert_info_enc_hint(cert_info: &str) -> String {
 let trimmed = cert_info.trim();
 if trimmed.starts_with('{') {
  return String::new();
 }
 if trimmed.len() >= 64 && trimmed.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '=') {
  return "（当前内容为 cert_info_enc 加密密文，需解密后才能提取 Cookie/存储值）".to_string();
 }
 String::new()
}

fn extract_cookies(cert_info: &str) -> Result<Vec<BridgeCookie>, String> {
 if cert_info.trim().is_empty() {
 return Ok(Vec::new());
 }

 let value: Value = serde_json::from_str(cert_info).map_err(|error| {
  format!("cert_info 不是合法 JSON: {error}{}", cert_info_enc_hint(cert_info))
 })?;
 let Some(cookies_value) = value.get("cookies").or_else(|| value.get("cookie")) else {
 return Ok(Vec::new());
 };

 let cookies: Vec<BridgeCookie> = match cookies_value {
 Value::String(text) => serde_json::from_str(text)
 .map_err(|error| format!("cookies 字段不是合法 JSON 数组字符串: {error}"))?,
 Value::Array(_) => serde_json::from_value(cookies_value.clone())
 .map_err(|error| format!("cookies 字段不是合法 JSON 数组: {error}"))?,
 _ => return Err("cookies 字段类型不支持".to_string()),
 };

 let cookies: Vec<BridgeCookie> = cookies
 .into_iter()
 .map(normalize_cookie)
 .collect::<Result<Vec<_>, _>>()?;

 Ok(cookies)
}

/// 将完整 Cookie 请求头拆成 name/value。
/// `token_inner` 写入 `https://gateway.yunsheng.cn/`（Domain=gateway.yunsheng.cn）；其余跟目标站。
fn cookies_from_header(cookie_header: &str, target_url: &str) -> Result<Vec<BridgeCookie>, String> {
 let cookie_header = cookie_header.trim().trim_end_matches(';').trim();
 if cookie_header.is_empty() {
 return Ok(Vec::new());
 }

 let fallback_domain = Url::parse(target_url)
 .ok()
 .and_then(|url| url.host_str().map(|host| host.trim().to_string()))
 .filter(|host| !host.is_empty());

 let mut cookies = Vec::new();
 for part in cookie_header.split(';') {
 let part = part.trim();
 if part.is_empty() {
 continue;
 }
 let Some((name, value)) = part.split_once('=') else {
 continue;
 };
 let name = name.trim();
 if name.is_empty() {
 continue;
 }
 let (domain, url) = if name == "token_inner" {
 (
 Some("gateway.yunsheng.cn".to_string()),
 Some("https://gateway.yunsheng.cn/".to_string()),
 )
 } else {
 (fallback_domain.clone(), None)
 };
 let cookie = normalize_cookie(BridgeCookie {
 domain,
 url,
 expiration_date: None,
 http_only: false,
 name: name.to_string(),
 path: "/".to_string(),
 secure: true,
 same_site: Some("lax".to_string()),
 value: value.trim().to_string(),
 })?;
 cookies.push(cookie);
 }

 Ok(cookies)
}

fn normalize_cookie(mut cookie: BridgeCookie) -> Result<BridgeCookie, String> {
 cookie.name = cookie.name.trim().to_string();
 cookie.path = if cookie.path.trim().is_empty() {
 "/".to_string()
 } else {
 cookie.path.trim().to_string()
 };

 if cookie.name.is_empty() {
 return Err("Cookie name 不能为空".to_string());
 }

 if !cookie.path.starts_with('/') {
 cookie.path = format!("/{}", cookie.path);
 }

 if let Some(domain) = cookie.domain {
 let domain = domain.trim().trim_start_matches('.').to_string();
 cookie.domain = if domain.is_empty() {
 None
 } else {
 Some(domain)
 };
 }

 Ok(cookie)
}

fn validate_extension_id(extension_id: &str) -> Result<(), String> {
 let extension_id = extension_id.trim();

 if extension_id.is_empty() {
 return Err("请先配置浏览器插件 ID".to_string());
 }

 let is_valid =
 extension_id.len() == 32 && extension_id.bytes().all(|byte| matches!(byte, b'a'..=b'p'));

 if !is_valid {
 return Err("浏览器插件 ID 格式不正确".to_string());
 }

 Ok(())
}

fn validate_url_mappings(mappings: &[WebsiteUrlMapping]) -> Result<(), String> {
 for mapping in mappings {
 if mapping.area_id.trim().is_empty() {
 return Err("网站地址映射 areaId 不能为空".to_string());
 }

 if mapping.business_type.trim().is_empty() {
 return Err("网站地址映射 businessType 不能为空".to_string());
 }

 let parsed = Url::parse(&mapping.url)
 .map_err(|error| format!("网站地址映射 URL 不合法 {}: {error}", mapping.url))?;
 if !matches!(parsed.scheme(), "http" | "https") {
 return Err(format!(
 "网站地址映射 URL 只支持 http/https: {}",
 mapping.url
 ));
 }
 }

 Ok(())
}

fn default_url_mappings() -> Vec<WebsiteUrlMapping> {
 vec![WebsiteUrlMapping {
 area_id: "289".to_string(),
 business_type: "社保".to_string(),
 url: "https://sbwx.rst.shanxi.gov.cn:8007/ylwxsb/index.shtml".to_string(),
 storage_rules: None,
 }]
}

fn random_token(length: usize) -> String {
 rand::thread_rng()
 .sample_iter(&Alphanumeric)
 .take(length)
 .map(char::from)
 .collect()
}

fn write_json_file<T: Serialize>(path: &PathBuf, value: &T) -> Result<(), String> {
 let parent = path
 .parent()
 .ok_or_else(|| format!("配置路径不合法: {}", path.display()))?;

 fs::create_dir_all(parent)
 .map_err(|error| format!("创建配置目录失败 {}: {error}", parent.display()))?;
 let content =
 serde_json::to_string_pretty(value).map_err(|error| format!("序列化配置失败: {error}"))?;

 fs::write(path, content).map_err(|error| format!("写入配置失败 {}: {error}", path.display()))
}

fn browser_bridge_config_path() -> Result<PathBuf, String> {
 Ok(app_config_dir()?.join(PLUGIN_CONFIG_FILE_NAME))
}

fn website_url_mappings_path() -> Result<PathBuf, String> {
 Ok(app_config_dir()?.join(URL_MAPPINGS_FILE_NAME))
}

fn app_config_dir() -> Result<PathBuf, String> {
 let dirs = ProjectDirs::from(
 CONFIG_DIR_QUALIFIER,
 CONFIG_DIR_ORGANIZATION,
 CONFIG_DIR_APPLICATION,
 )
 .ok_or_else(|| "无法定位应用配置目录".to_string())?;

 Ok(dirs.config_dir().to_path_buf())
}

fn default_cookie_path() -> String {
 "/".to_string()
}

fn extract_storage_value(cert_info: &str, source: &StorageSource) -> Result<String, String> {
 if let Some(path) = source.path.as_deref() {
 let path = path.trim();
 if path.is_empty() {
 return Err("source.path 不能为空".to_string());
 }

 let value: Value = serde_json::from_str(cert_info).map_err(|error| {
  format!("cert_info 不是合法 JSON: {error}{}", cert_info_enc_hint(cert_info))
 })?;

 let parts: Vec<&str> = path.split('.').collect();
 let mut current = &value;

 for part in &parts {
 current = current
 .get(part)
 .ok_or_else(|| format!("cert_info 中未找到字段: {path}"))?;
 }

 match current {
 Value::String(s) => Ok(s.clone()),
 other => Ok(other.to_string()),
 }
 } else if let Some(value) = source.value.as_deref() {
 Ok(value.to_string())
 } else {
 Err("source 必须指定 path 或 value".to_string())
 }
}

fn resolve_storage_items(
 cert_info: &str,
 rules: Option<&[StorageRule]>,
) -> Result<Vec<StorageItem>, String> {
 let Some(rules) = rules else {
 return Ok(Vec::new());
 };

 if rules.is_empty() {
 return Ok(Vec::new());
 }

 let mut items = Vec::with_capacity(rules.len());

 for rule in rules {
 let storage = rule.storage.trim();
 if storage != "sessionStorage" && storage != "localStorage" {
 return Err(format!(
 "不支持的存储类型: {storage}，仅支持 sessionStorage 或 localStorage"
 ));
 }

 let key = rule.key.trim();
 if key.is_empty() {
 return Err("存储规则的 key 不能为空".to_string());
 }

 let value = extract_storage_value(cert_info, &rule.source)?;

 items.push(StorageItem {
 storage: storage.to_string(),
 key: key.to_string(),
 value,
 });
 }

 Ok(items)
}

#[cfg(test)]
mod tests {
    use super::{cookies_from_header, encode_agent_id, extract_cookies, validate_extension_id};

    #[test]
    fn fixed_extension_id_is_valid() {
        assert!(validate_extension_id(super::FIXED_BROWSER_EXTENSION_ID).is_ok());
    }

    #[test]
    fn encodes_agent_id_with_framework_blowfish() {
        assert_eq!(encode_agent_id(1).unwrap(), "u14XVG3HFaU");
        assert_eq!(encode_agent_id(12345).unwrap(), "toW_ygI7fmg");
    }

 #[test]
 fn cookies_from_header_splits_pairs() {
 let cookies = cookies_from_header(
 "foo=1; token_inner=abc; bar=xyz",
 "https://work.yunsheng.cn/shebaorobot/",
 )
 .unwrap();
 assert_eq!(cookies.len(), 3);
 assert_eq!(cookies[0].name, "foo");
 assert_eq!(cookies[0].value, "1");
 assert_eq!(cookies[1].name, "token_inner");
 assert_eq!(cookies[1].value, "abc");
 assert_eq!(cookies[1].domain.as_deref(), Some("gateway.yunsheng.cn"));
 assert_eq!(
 cookies[1].url.as_deref(),
 Some("https://gateway.yunsheng.cn/")
 );
 assert_eq!(cookies[0].domain.as_deref(), Some("work.yunsheng.cn"));
 assert_eq!(cookies[0].path, "/");
 }

 #[test]
 fn cookies_from_header_empty() {
 let cookies = cookies_from_header("   ", "https://work.yunsheng.cn/").unwrap();
 assert!(cookies.is_empty());
 }

 #[test]
 fn validate_extension_id_empty_is_chinese_error() {
 let err = validate_extension_id("").expect_err("empty id");
 assert!(err.contains("请先配置浏览器插件 ID"));
 }

 #[test]
 fn extracts_cookies_string_field() {
 let cert_info = r#"{"cookies":"[{\"name\":\"SESSION\",\"value\":\"abc\",\"path\":\"app\",\"secure\":true}]"}"#;
 let cookies = extract_cookies(cert_info).unwrap();

 assert_eq!(cookies.len(), 1);
 assert_eq!(cookies[0].name, "SESSION");
 assert_eq!(cookies[0].path, "/app");
 assert!(cookies[0].secure);
 }

 #[test]
 fn extracts_cookie_array_field() {
 let cert_info = r#"{"cookie":[{"name":"JSESSIONID","value":"abc"}]}"#;
 let cookies = extract_cookies(cert_info).unwrap();

 assert_eq!(cookies.len(), 1);
 assert_eq!(cookies[0].name, "JSESSIONID");
 assert_eq!(cookies[0].path, "/");
 }

 #[test]
 fn extension_id_must_be_chrome_format() {
 assert!(validate_extension_id("abcdefghijklmnopabcdefghijklmnop").is_ok());
 assert!(validate_extension_id("abc").is_err());
 assert!(validate_extension_id("abcdefghijklmnopabcdefghijklmnox").is_err());
 }

 #[test]
 fn extracts_storage_value_from_top_level_field() {
 let cert_info = r#"{"token":"eyJhbGciOiJIUzI1NiJ9","secretKey":"ABC123"}"#;
 let source = super::StorageSource {
 path: Some("token".to_string()),
 value: None,
 };
 let value = super::extract_storage_value(cert_info, &source).unwrap();
 assert_eq!(value, "eyJhbGciOiJIUzI1NiJ9");
 }

 #[test]
 fn extracts_storage_value_from_nested_field() {
 let cert_info = r#"{"data":{"user":{"token":"nested_value"}}}"#;
 let source = super::StorageSource {
 path: Some("data.user.token".to_string()),
 value: None,
 };
 let value = super::extract_storage_value(cert_info, &source).unwrap();
 assert_eq!(value, "nested_value");
 }

 #[test]
 fn extracts_storage_fixed_value() {
 let cert_info = r#"{"token":"abc"}"#;
 let source = super::StorageSource {
 path: None,
 value: Some("{}".to_string()),
 };
 let value = super::extract_storage_value(cert_info, &source).unwrap();
 assert_eq!(value, "{}");
 }

 #[test]
 fn extracts_storage_value_fails_for_missing_field() {
 let cert_info = r#"{"token":"abc"}"#;
 let source = super::StorageSource {
 path: Some("missing".to_string()),
 value: None,
 };
 assert!(super::extract_storage_value(cert_info, &source).is_err());
 }

 #[test]
 fn resolves_storage_items_with_mixed_rules() {
 let cert_info = r#"{"token":"jwt_value","secret":"key123"}"#;
 let rules = vec![
 super::StorageRule {
 storage: "sessionStorage".to_string(),
 key: "token".to_string(),
 source: super::StorageSource {
 path: Some("token".to_string()),
 value: None,
 },
 },
 super::StorageRule {
 storage: "localStorage".to_string(),
 key: "redux".to_string(),
 source: super::StorageSource {
 path: None,
 value: Some("{}".to_string()),
 },
 },
 ];

 let items = super::resolve_storage_items(cert_info, Some(&rules)).unwrap();
 assert_eq!(items.len(), 2);
 assert_eq!(items[0].storage, "sessionStorage");
 assert_eq!(items[0].key, "token");
 assert_eq!(items[0].value, "jwt_value");
 assert_eq!(items[1].storage, "localStorage");
 assert_eq!(items[1].key, "redux");
 assert_eq!(items[1].value, "{}");
 }
}
