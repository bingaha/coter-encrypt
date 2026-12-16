# 插件网页直调本地测试

这个目录用来验证“浏览器页面直接调用插件”这条链路：

```text
网页 -> chrome.runtime.sendMessage(固定扩展ID, ...)
     -> background.js onMessageExternal
     -> chrome.cookies.set / chrome.tabs.create
     -> 返回结果
```

不依赖桌面程序、MySQL 或本地 WebSocket。

## 1. 加载扩展

1. 打开 `chrome://extensions/` 或 `edge://extensions/`
2. 开启右上角「开发者模式」
3. 点击「加载已解压的扩展程序」，选择仓库里的 `browser-extension/` 目录
4. 确认扩展 ID 是：

```text
kiimpmmmlfdnlemajkknpbmhiaaijdjm
```

> 如果之前加载过旧版，先移除旧扩展，再重新加载，避免浏览器沿用旧 ID。

## 2. 启动本地测试页

在 `tools/extension-test/` 目录执行：

```bash
cd tools/extension-test
python3 -m http.server 8765 --bind 127.0.0.1
```

然后打开：

```text
http://127.0.0.1:8765/
```

注意：终端里显示的 `Serving HTTP on 0.0.0.0 port 8765` 是“监听地址”，不是浏览器地址。不要打开 `http://0.0.0.0:8765/`，请用 `127.0.0.1` 或 `localhost`。

不要直接双击 `index.html` 用 `file://` 打开——`file://` 页面没有可用的扩展消息通道。

`localhost` 和 `127.0.0.1` 默认在插件允许来源里，不需要额外配置。

## 3. 测试

### 测试 1：扩展连接

点击「1. 测试扩展连接」。

正常情况下页面会显示：

```json
{
  "ok": true,
  "extensionId": "kiimpmmmlfdnlemajkknpbmhiaaijdjm",
  "version": "0.3.2",
  "origin": "http://127.0.0.1:8765"
}
```

如果显示 `没有 chrome.runtime`，检查：

- 扩展是否已安装并启用
- 是否通过 `http://127.0.0.1:8765/` 打开，而不是 `file://`
- 扩展选项页里是否允许了当前来源
- 修改扩展代码后，是否在扩展管理页点了「重新加载」

### 测试 2：写 Cookie / 存储并打开目标页

点击「2. 写 Cookie / 存储并打开目标页」。

扩展会：

1. 清理目标域旧 Cookie
2. 写入 `COTER_TEST` Cookie
3. 在 `http://127.0.0.1:8765/target.html` 写入 `sessionStorage` 和 `localStorage`
4. 新标签页打开目标页

目标页应显示：

```text
Cookie COTER_TEST: hello-...
sessionStorage COTER_TEST_SESSION: session-ok
localStorage COTER_TEST_LOCAL: local-ok
测试通过：Cookie、sessionStorage、localStorage 都已写入。
```

如果目标页缺某一项：

- 回到测试页看扩展返回的 `errors`
- 打开 `chrome://extensions` → 本扩展 →「Service Worker」→「检查」，看后台日志
- 确认测试页是 `http://`，不是 `https://` 或 `file://`

## 4. 如果配置了调用令牌

如果扩展选项页里设置了「调用令牌」，在测试页顶部的输入框填入相同值，再点击测试。留空只适用于扩展没有配置令牌的情况。

## 5. 测试桌面 WebSocket 链路（可选）

网页直调通过后，桌面链路可以这样验证：

1. 运行 `npm run tauri:dev`
2. 进入「在线凭证查询」，查询出一条带 `cert_info` 的结果
3. 点击「默认浏览器打开」

这条链路仍然是：

```text
桌面程序 -> 127.0.0.1 WebSocket -> content-script.js -> background.js
```

与网页直调共用同一个 background 写入逻辑，只是入口不同。

## 6. 修改代码后

- 改了 `browser-extension/` 下的文件：到扩展管理页点「重新加载」，并刷新测试页
- 改了扩展选项页配置：刷新测试页
- 改了前端：重新构建或重启 `npm run tauri:dev`
