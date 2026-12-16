# 在线凭证查询与默认浏览器打开计划

## 背景

项目当前新增的是一个“工具”类查库入口，不作为项目业务配置存储能力：

1. 用户配置 MySQL 数据源。
2. 输入主体名，选择办理类型。
3. 先查询 `robot_website_account` / `robot_account` / `robot_website`，拿到 `login_key`、`area_id` 等信息。
4. 再用 `login_key` 查询 `assistant_cert.valid = 1` 的最新在线凭证。
5. 页面展示并使用 `cert_info`。

默认浏览器打开能力在此基础上继续工作：

1. 根据 `area_id + 办理类型` 从本地 JSON 映射中找到目标网站地址。
2. 从 `cert_info.cookies` 或 `cert_info.cookie` 解析 Cookie。
3. 桌面程序启动一次性的 `127.0.0.1` 本地桥接服务。
4. 默认浏览器打开本地桥接页。
5. 浏览器插件在本地桥接页注入 content script，连接 WebSocket。
6. 插件 background 调用 `chrome.cookies.set()` 写 Cookie。
7. 插件跳转到目标网站。

## 当前约束

- 新功能只走 Rust/Tauri 本地命令。
- 不新增 后端能力。
- 不新增业务 HTTP API。
- 不把旧 HTTP 服务作为运行时 fallback。
- 浏览器 Cookie 写入必须由本地安装的浏览器插件完成。
- 插件不走插件商店，通过本地解压目录或 zip 解压后安装。
- 插件目录固定放在仓库根目录 `browser-extension/`。
- 插件 ID 由 `browser-extension/manifest.json` 的 `key` 固定为 `kiimpmmmlfdnlemajkknpbmhiaaijdjm`；桌面应用、网页端和插件后台都使用这个 ID，不再要求用户手工配置。
- 第一版只支持 Chromium 系浏览器，按 Chrome / Edge 使用。
- URL 映射第一版只用本地 JSON 文件手工维护，不做编辑 UI。

## 关键配置文件

应用配置目录由 `directories::ProjectDirs` 生成，Windows 下通常位于：

```text
%APPDATA%\coter\CoterEncrypt\config\
```

当前配置文件：

```text
mysql-datasource.json # MySQL 数据源
browser-bridge.json # 浏览器插件 ID
website-url-mappings.json # area_id + 办理类型 -> 网站地址
```

网站地址映射示例：

```json
[
 {
 "areaId": "289",
 "businessType": "社保",
 "url": "https://sbwx.rst.shanxi.gov.cn:8007/ylwxsb/index.shtml"
 }
]
```

## 已确认决策

1. 浏览器范围：Chrome + Edge。
2. 插件 ID：通过 manifest `key` 固定，桌面应用读取时统一覆盖为该 ID，不需要用户复制。
3. 插件 ID 数量：全链路只使用一个固定 ID。
4. URL 映射：本地 JSON 文件，第一版手工维护。
5. 插件 host permissions：第一版使用 `<all_urls>`。
6. WebSocket：`127.0.0.1` + 随机端口 + 30 秒超时。
7. Cookie domain：第一版不做桌面端校验，交给浏览器。
8. `cert_info` 字段：先找 `cookies`，再找 `cookie`。
9. 多条查询结果：每条结果各自显示“默认浏览器打开”按钮。
10. 插件打包：维护根目录插件文件夹，并提供脚本生成 zip。

## 当前问题

旧实现由桌面程序调用系统默认打开器打开：

```text
chrome-extension://<插件ID>/bridge.html?port=...&token=...
```

在 Windows 上这会失败，提示没有可打开 `chrome-extension` 链接的应用。原因是 `chrome-extension://` 是浏览器内部协议，操作系统默认打开器不能可靠地把它路由到 Chrome / Edge。

## 修复方案

保留“默认浏览器 + 一个插件 ID”的使用方式，但不再让桌面程序直接打开 `chrome-extension://`。

新的打开流程：

```text
用户点击“默认浏览器打开”
 -> 桌面程序生成 token，启动 127.0.0.1:<随机端口>
 -> 桌面程序打开 http://127.0.0.1:<端口>/bridge?token=...&extensionId=...
 -> 默认浏览器正常打开本地 HTTP 页面
 -> 插件 content script 匹配 http://127.0.0.1/* 并注入本地页面
 -> content script 校验插件 ID，连接 ws://127.0.0.1:<端口>/ws?token=...
 -> 桌面程序发送 targetUrl + cookies
 -> content script 转发给 background
 -> background 写入 Cookie 并跳转当前标签页到 targetUrl
 -> 插件通过 WebSocket 回传执行结果
 -> 桌面程序关闭本地桥接服务
```

这个方案不再依赖操作系统识别 `chrome-extension://` 协议，默认浏览器只需要能打开普通的 `http://127.0.0.1` 页面。

## 开发任务

1. [已完成] 新增在线凭证查询工具入口。
2. [已完成] MySQL 数据源配置保存到本地配置文件。
3. [已完成] 办理类型改为下拉选择，并将“公积金 / 社保 / 医保 / 养老 / 工伤 / 失业”放在前面。
4. [已完成] 查询 `login_key` 后继续查询 `assistant_cert.cert_info`。
5. [已完成] 新增浏览器插件 ID 配置。
6. [已完成] 新增 URL 映射本地配置。
7. [已完成] 新增浏览器插件目录与打包脚本。
8. [已完成] 修复默认浏览器打开方式：改为 localhost bridge + content script + background。
9. [已完成] 更新 README 插件安装和 bridge 说明。
10. [已完成] 重新打包插件 zip。
11. [已完成] 运行前端构建、Rust 测试/检查验证。

## 验证记录

旧实现验证记录：

- `powershell -ExecutionPolicy Bypass -File tools/package-browser-extension.ps1`：通过，生成 `dist/coter-cookie-bridge.zip`。
- `npm --prefix frontend run build`：通过。
- `cargo test -p coter-encrypt-desktop browser_bridge -- --nocapture`：通过。
- `cargo check -p coter-encrypt-desktop`：通过。
- `npm run tauri:build`：通过。

本次修复验证记录：

- `powershell -ExecutionPolicy Bypass -File tools\package-browser-extension.ps1`：通过，重新生成 `dist/coter-cookie-bridge.zip`。
- `npm --prefix frontend run build`：通过。
- `cargo test -p coter-encrypt-desktop browser_bridge -- --nocapture`：通过，3 个相关测试通过。
- `cargo check -p coter-encrypt-desktop`：通过。
- `npm run tauri:build`：通过，生成 `target/release/CoterEncrypt.exe` 和 `target/release/bundle/nsis/CoterEncrypt_0.1.0_x64-setup.exe`。

## 小窗口滚动修复

### 开发任务

1. [已完成] 修复 Tauri 主窗口较小时二级页面内容无法滚动导致按钮/输入框不可达的问题。
2. [已完成] 返工在线凭证查询页滚动结构，改为页面内容区独立滚动。

## 在线凭证查询表单调整

### 开发任务

1. [已完成] 去掉查询条件中主体名输入框的示例占位文本，并将办理类型默认值改为“公积金”。

## 项目配置目录调整

### 开发任务

1. [已完成] 将项目 JSON 默认读写目录从用户文档目录 `encryt/projects` 改为应用配置目录下的 `projects/`。
2. [已完成] 按要求不迁移、不复制、不自动读取旧目录中的现有文件。
3. [已完成] 更新 README 中的默认项目目录说明。

## 在线凭证查询布局与版本调整

### 开发任务

1. [已完成] 将“查询条件”面板移动到在线凭证查询左侧配置区第一个位置。
2. [已完成] 将“数据源”和“浏览器插件”配置面板后移，保留为低频配置。
3. [已完成] 将项目版本号统一调整为 `0.1.1`。

## 浏览器插件 Cookie 写入调整

### 开发任务

1. [已完成] 浏览器插件写入新 Cookie 前，先清理目标网站当前域名及父域相关 Cookie，避免旧登录态冲突。
2. [已完成] 浏览器插件版本同步调整为 `0.1.1`。
3. [已完成] 重新生成 `dist/coter-cookie-bridge.zip`。

## 网站地址映射配置入口

### 开发任务

1. [已完成] 在线凭证查询“默认浏览器打开”遇到缺少网站地址映射时，首次点击提示无配置并提示可再次点击配置首页地址。
2. [已完成] 2 秒内再次点击同一条结果时打开网站首页地址配置弹窗，保存 `areaId + businessType -> url` 映射。
3. [已完成] 工具台首页新增“打开本地配置目录”按钮。

### 验证记录

- `npm --prefix frontend run build`：通过。
- 返工后再次运行 `npm --prefix frontend run build`：通过。
- 表单调整后再次运行 `npm --prefix frontend run build`：通过。
- `cargo test -p coter-core project_store -- --nocapture`：通过，4 个项目存储相关测试通过。
- `cargo check -p coter-encrypt-desktop`：通过。
- 布局与版本调整后再次运行 `npm --prefix frontend run build`：通过。
- 布局与版本调整后再次运行 `cargo check -p coter-encrypt-desktop`：通过。
- `powershell -ExecutionPolicy Bypass -File tools/package-browser-extension.ps1`：通过，重新生成插件 zip。
- Cookie 写入调整后再次运行 `cargo check -p coter-encrypt-desktop`：通过。
- Cookie 写入调整后再次运行 `npm --prefix frontend run build`：通过。
- 网站地址映射配置入口调整后运行 `npm --prefix frontend run build`：通过。
- 网站地址映射配置入口调整后运行 `cargo check -p coter-encrypt-desktop`：通过。

## 加解密工具进制转换组件

### 开发任务

1. [已完成] 新增加解密工具“进制转换”组件，走 Rust/Tauri 本地执行链路，不新增 HTTP 兜底。

### 验证记录

- `cargo test -p coter-core radix -- --nocapture`：通过，2 个进制转换核心测试通过。
- `cargo test -p coter-encrypt-desktop execute_batch_runs_radix_algorithm -- --nocapture`：通过，桌面执行链路 RADIX 测试通过。
- `npm --prefix frontend run build`：通过。
- `cargo check -p coter-encrypt-desktop`：通过。

## 机器人任务手动反馈生成器

### 开发任务

1. [已完成] 新增工具台页面，用于根据 `task_id`、任务人员记录 ID 和险种订单 ID 生成查询 SQL、更新 SQL 与手动反馈 curl。
2. [已完成] 接入 Tauri/Rust 本地 MySQL 查询，根据 `task_id` 自动查询 `robot_task_user` 与 `robot_task_user_ins` 后生成更新 SQL 和 curl。
3. [已完成] 将 MySQL 数据源配置抽成首页共享弹窗，首页展示连接状态，在线凭证查询和任务反馈生成在查询前共用连接检测与配置入口。

### 验证记录

- `npm --prefix frontend run build`：通过。
- 接入查库后再次运行 `npm --prefix frontend run build`：通过。
- `cargo check -p coter-encrypt-desktop`：通过。
- `cargo test -p coter-encrypt-desktop robot_task_query_helpers_validate_input -- --nocapture`：通过。
- 共享数据库配置弹窗调整后再次运行 `npm --prefix frontend run build`：通过。
- 共享数据库配置弹窗调整后再次运行 `cargo check -p coter-encrypt-desktop`：通过。
- README 同步后再次运行 `npm --prefix frontend run build`：通过。
- README 同步后再次运行 `cargo check -p coter-encrypt-desktop`：通过。

## 在线凭证查询账号有效性约束

### 开发任务

1. [已完成] 修复在线凭证查询账号 SQL，增加 `robot_website_account.valid = 1`、`robot_account.status = 1`、`robot_website.valid = 1` 过滤。

### 验证记录

- `cargo check -p coter-encrypt-desktop`：通过。

## 项目版本号调整至 0.1.3

### 开发任务

1. [已完成] 将桌面应用、前端包、Rust workspace crate、Tauri 配置、浏览器插件和 README 当前产物路径版本号统一调整为 `0.1.3`。

### 验证记录

- `powershell -ExecutionPolicy Bypass -File tools\package-browser-extension.ps1`：通过，重新生成 `dist/coter-cookie-bridge.zip`。
- `npm --prefix frontend run build`：通过。
- `cargo check -p coter-encrypt-desktop`：通过。

## 项目版本号调整至 0.1.4

### 开发任务

1. [已完成] 将桌面应用、前端包、Rust workspace crate、Tauri 配置、浏览器插件和 README 当前产物路径版本号统一调整为 `0.1.4`。

### 验证记录

- `npm --prefix frontend run build`：通过。
- `cargo check -p coter-encrypt-desktop`：通过。
- `powershell -ExecutionPolicy Bypass -File tools\package-browser-extension.ps1`：通过，重新生成 `dist/coter-cookie-bridge.zip`。

## 2026-07-09 exe 打包

### 开发任务

1. [已完成] 基于当前 Tauri 桌面主线执行生产构建，生成 Windows 可运行 `exe` 产物。

### 验证记录

- `npm run tauri:build`：通过，生成 `target/release/CoterEncrypt.exe` 和 `target/release/bundle/nsis/CoterEncrypt_0.1.7_x64-setup.exe`。

## 2026-07-09 安装包补齐 WebView2Loader.dll

### 开发任务

1. [已完成] 通过 Tauri NSIS `installerHooks` 将 `WebView2Loader.dll` 一并安装到应用目录，修复安装版启动时报缺 DLL 的问题。

### 验证记录

- `npm run tauri:build`：通过，重新生成 `target/release/bundle/nsis/CoterEncrypt_0.1.7_x64-setup.exe`。
- `7z l target\release\bundle\nsis\CoterEncrypt_0.1.7_x64-setup.exe`：通过，安装包内已包含 `WebView2Loader.dll` 和 `CoterEncrypt.exe`。


## 插件双调用模式与固定 ID

### 开发任务

1. [已完成] 保留桌面程序现有 `127.0.0.1` WebSocket + content script 调用链路。
2. [已完成] 新增网页端 `chrome.runtime.sendMessage(扩展ID, ...)` 直接调用链路，由 background 的 `onMessageExternal` 处理。
3. [已完成] 新增扩展选项页，配置允许直接调用的网页来源与可选调用令牌；`localhost` / `127.0.0.1` 默认允许。
4. [已完成] 在 `manifest.json` 中写入固定 `key`，扩展 ID 固定为 `kiimpmmmlfdnlemajkknpbmhiaaijdjm`。
5. [已完成] 桌面端 `browser-bridge.json` 读取时统一覆盖为固定 ID，设置页改为只读展示。
6. [已完成] 新增 `browser-extension/web-client.js` 网页端调用封装。
7. [已完成] 新增 `tools/extension-test/` 本地测试页，验证网页直调、Cookie、sessionStorage、localStorage。
8. [已完成] 修复 `waitForTabLoad` 在目标页快速加载时可能错过 complete 事件的竞态。

### 安全边界

- 网页端调用只接受选项页允许的来源；默认仅本机开发地址。
- 网页端可写任意目标站 Cookie，因此允许来源必须按部署域名严格配置；可选 `webBridgeToken` 作为额外门槛。
- 私钥保存在 `.keys/coter-cookie-bridge.pem`，不进入插件 zip，也不提交到仓库。

### 验证记录

- `node --check browser-extension/background.js`：通过。
- `node --check browser-extension/content-script.js`：通过。
- `node --check browser-extension/options.js`：通过。
- `node --check browser-extension/web-client.js`：通过。
- manifest `key` 重新计算扩展 ID：`kiimpmmmlfdnlemajkknpbmhiaaijdjm`，与常量一致。
- `cargo test -p coter-encrypt-desktop browser_bridge -- --nocapture`：12 个测试通过。
- `npm --prefix frontend run build`：通过。
- `bash tools/package-browser-extension.sh`：通过，zip 内 6 个文件，未包含 `.keys/`。
- `npm run tauri:build`：通过，生成 `target/release/CoterEncrypt`、deb 和 AppImage。

## 地区列表恢复加载（已完成）

设置关闭后刷新，空列表展开时重试。npm --prefix frontend run build 通过。

地区首次失败后重新展开及重复请求合并的模拟测试通过。

## 独立启动本地浏览器（已完成）

设置页单独启动 Chrome，不传递凭证。npm --prefix frontend run build 通过，cargo test -p coter-encrypt-desktop local_browser 通过（1 项，覆盖端口占用、释放和非法端口）。未做桌面实机联调。

## 0.2.14 本地生产构建与安装（已完成）

npm run tauri:build -- --bundles deb 通过。提取 deb 正式程序安装到 ~/.local/bin，cmp 一致，用户会话 PATH 验证通过。系统包仍为 0.2.13。

## 查询结果选择浏览器打开（已完成）

多配置管理、旧配置迁移及上次选择记忆，按映射打开网址。配置模拟测试、Rust local_browser 两项测试、前端构建和正式 deb 构建通过。用户级安装与 deb 内容一致，未做真实网厅联调。

## 查询结果标题独占一行（已完成）

单位名称与状态独占首行，操作按钮在下方换行。git diff --check、正式 deb 构建及用户级安装文件比对通过。

## 多浏览器选择打开（已完成）

### 需求

在线凭证查询「选择浏览器打开」与设置 → 云生「选择浏览器打开」「登录成功后打开浏览器」统一支持多浏览器配置选择，保留系统默认浏览器与现有 Bridge Cookie / Storage 链路。

### 开发任务

1. [已完成] 扩展 Rust 本地浏览器配置：多套配置持久化到 `local-browsers.json`、新增/修改/删除/保存、端口占用检测与明确错误提示。
2. [已完成] Bridge / 云生登录支持按目标浏览器打开桥接页，保持 Cookie / Storage 写入逻辑不变。
3. [已完成] 新增前端共享浏览器选择组件 `BrowserPickerModal.vue` 与配置 composable `localBrowsers.js`，两个业务页面共用配置和选择弹窗。
4. [已完成] 在线凭证查询将「默认浏览器打开」改为「选择浏览器打开」，移除仅打开普通网址的临时按钮，选择本地浏览器同样走 Bridge 写入 Cookie / Storage。
5. [已完成] 设置 → 云生「选择浏览器打开」走共享选择弹窗；「登录成功后打开浏览器」支持选择并持久化目标浏览器。
6. [已完成] 更新 README 与计划验证记录。

### 验证记录

- `cargo test -p coter-encrypt-desktop local_browser -- --nocapture`：通过，5 项测试（端口占用、配置规范化、非法/重复配置、占用端口打开提示等）。
- `cargo test -p coter-encrypt-desktop yunsheng_auth -- --nocapture`：通过，27 项测试（登录副作用与目标浏览器规范化）。
- `cargo test -p coter-encrypt-desktop browser_bridge -- --nocapture`：通过，12 项测试。
- `cargo check -p coter-encrypt-desktop`：通过。
- `npm --prefix frontend run build`：通过。
- `npm run tauri:build -- --bundles deb`：通过，生成 `target/release/CoterEncrypt` 与 `target/release/bundle/deb/CoterEncrypt_0.2.14_amd64.deb`。
- 本地安装：提取 deb 内 `/usr/bin/CoterEncrypt` 原子替换 `~/.local/bin/CoterEncrypt`，与 deb 内容 `cmp` 一致；运行中的旧版本进程需重启应用后生效。
- 未做真实网厅与多浏览器实机联调；需在对应浏览器用户数据目录中安装并启用 Cookie Bridge 插件。
