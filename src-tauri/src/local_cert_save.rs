use std::{
 fs,
 path::{Path, PathBuf},
};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

const WORK_TARGETS: [&str; 3] = ["work", "work1", "work2"];

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalCertTargetRequest {
 pub target: String,
 pub area_code: String,
 pub business_type: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveLocalCertRequest {
 pub target: String,
 pub area_code: String,
 pub business_type: String,
 pub cert_info: String,
 #[serde(default)]
 pub overwrite: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalCertFileStatus {
 pub target: String,
 pub directory: String,
 pub file_name: String,
 pub file_path: String,
 pub exists: bool,
 pub modified_at: Option<String>,
}

/// 查询目标目录下凭证文件是否存在，并返回最后修改时间。
pub fn inspect_local_cert_file(
 request: LocalCertTargetRequest,
) -> Result<LocalCertFileStatus, String> {
 let file_name = build_cert_file_name(&request.area_code, &request.business_type)?;
 let directory = resolve_work_root(&request.target)?;
 let file_path = directory.join(&file_name);
 let modified_at = if file_path.is_file() {
 file_path
 .metadata()
 .ok()
 .and_then(|metadata| metadata.modified().ok())
 .map(format_modified_time)
 } else {
 None
 };

 Ok(LocalCertFileStatus {
 target: request.target,
 directory: directory.display().to_string(),
 file_name,
 file_path: file_path.display().to_string(),
 exists: modified_at.is_some(),
 modified_at,
 })
}

/// 将 cert_info 写入目标工作目录下的本地凭证文件。
pub fn save_local_cert_file(request: SaveLocalCertRequest) -> Result<LocalCertFileStatus, String> {
 let content = request.cert_info.trim();
 if content.is_empty() {
 return Err("凭证内容为空，无法保存".to_string());
 }

 let file_name = build_cert_file_name(&request.area_code, &request.business_type)?;
 let directory = resolve_work_root(&request.target)?;
 let file_path = directory.join(&file_name);

 if file_path.exists() && !request.overwrite {
 return Err("目标文件已存在，未确认覆盖".to_string());
 }

 fs::write(&file_path, content.as_bytes()).map_err(|error| {
 format!("写入本地凭证文件失败 {}: {error}", file_path.display())
 })?;

 let modified_at = file_path
 .metadata()
 .ok()
 .and_then(|metadata| metadata.modified().ok())
 .map(format_modified_time);

 Ok(LocalCertFileStatus {
 target: request.target,
 directory: directory.display().to_string(),
 file_name,
 file_path: file_path.display().to_string(),
 exists: true,
 modified_at,
 })
}

/// 生成「地区_办理类型_CERT.json」格式的文件名。
fn build_cert_file_name(area_code: &str, business_type: &str) -> Result<String, String> {
 let area = normalize_file_part(area_code);
 if area.is_empty() {
 return Err("地区编码为空，无法生成凭证文件名".to_string());
 }

 let business_type = business_type.trim();
 if business_type.is_empty() {
 return Err("办理类型为空，无法生成凭证文件名".to_string());
 }

 let business = business_type_abbreviation(business_type);
 Ok(format!("{area}_{business}_CERT.json"))
}

/// 办理类型转大写缩写；未配置的类型按原文大写兜底。
fn business_type_abbreviation(business_type: &str) -> String {
 let abbreviation = match business_type {
 "公积金" => "GJJ",
 "社保" => "SHEBAO",
 "医保" => "YIBAO",
 "医疗" => "YILIAO",
 "养老" => "YANGLAO",
 "工伤" => "GONGSHANG",
 "失业" => "SHIYE",
 "三口合一" => "SANKOUHEYI",
 "公积金缴费" => "GJJJIAOFEI",
 "公积金补缴" => "GJJBUJIAO",
 "养老工伤" => "YANGLAOGONGSHANG",
 "劳动关系" => "LDGX",
 "工伤失业" => "GONGSHANGSHIYE",
 "市公积金" => "SHIGJJ",
 "市养老" => "SHIYANGLAO",
 "招退工" => "ZHAOTUIGONG",
 "省公积金" => "SHENGGJJ",
 "省养老" => "SHENGYANGLAO",
 "社保凭证" => "SHEBAOPINGZHENG",
 "社保调基" => "SHEBAODIAOJI",
 "社保费客户端" => "SHEBAOFEIKEHUDUAN",
 "社保费管理客户端" => "SHEBAOFEIGUANLIKEHUDUAN",
 "税务" => "SHUIWU",
 "采暖费" => "CAINUANFEI",
 _ => "",
 };

 if !abbreviation.is_empty() {
 return abbreviation.to_string();
 }

 normalize_file_part(business_type)
}

/// 将片段规范化为大写且只含字母、数字、下划线的文件名片段。
fn normalize_file_part(value: &str) -> String {
 let mut normalized = String::new();
 for character in value.trim().chars() {
 if character.is_alphanumeric() {
 if character.is_ascii() {
 normalized.push(character.to_ascii_uppercase());
 } else {
 normalized.push(character);
 }
 } else if character.is_whitespace() || character == '-' {
 normalized.push('_');
 }
 }
 normalized
}

/// 解析 work/work1/work2 对应的实际目录。
fn resolve_work_root(target: &str) -> Result<PathBuf, String> {
 let target = target.trim();
 if !WORK_TARGETS.contains(&target) {
 return Err(format!("不支持的保存目录: {target}"));
 }

 for workspace_dir in candidate_workspace_dirs() {
 let root = workspace_dir.join(target);
 if root.is_dir() {
 return Ok(root);
 }
 }

 Err(format!(
  "未找到 {target} 目录，请确认当前项目所在目录下存在 {target}"
 ))
}

/// 依次从编译期项目路径、可执行文件路径、当前工作目录推导工作区根目录。
fn candidate_workspace_dirs() -> Vec<PathBuf> {
 let mut directories: Vec<PathBuf> = Vec::new();

 let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
 if let Some(workspace_dir) = manifest_dir.parent().and_then(Path::parent) {
 push_unique(&mut directories, workspace_dir.to_path_buf());
 }

 if let Ok(current_exe) = std::env::current_exe() {
 for ancestor in current_exe.ancestors() {
 if ancestor.file_name().and_then(|name| name.to_str()) == Some("coter-encrypt") {
 if let Some(workspace_dir) = ancestor.parent() {
 push_unique(&mut directories, workspace_dir.to_path_buf());
 }
 break;
 }
 }
 }

 if let Ok(current_dir) = std::env::current_dir() {
 for ancestor in current_dir.ancestors() {
 if WORK_TARGETS.iter().any(|target| ancestor.join(target).is_dir()) {
 push_unique(&mut directories, ancestor.to_path_buf());
 break;
 }
 }
 }

 directories
}

fn push_unique(directories: &mut Vec<PathBuf>, candidate: PathBuf) {
 if !directories.contains(&candidate) {
 directories.push(candidate);
 }
}

fn format_modified_time(time: std::time::SystemTime) -> String {
 let datetime: DateTime<Local> = time.into();
 datetime.format("%Y-%m-%d %H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
 use super::build_cert_file_name;

 #[test]
 fn build_cert_file_name_uses_area_code_and_business_abbreviation() {
 assert_eq!(
 build_cert_file_name("zhuhai", "公积金").unwrap(),
 "ZHUHAI_GJJ_CERT.json"
 );
 assert_eq!(
 build_cert_file_name("anyang", "社保").unwrap(),
 "ANYANG_SHEBAO_CERT.json"
 );
 }

 #[test]
 fn build_cert_file_name_requires_area_code_and_business_type() {
 assert!(build_cert_file_name("", "公积金").is_err());
 assert!(build_cert_file_name("zhuhai", "").is_err());
 }
}
