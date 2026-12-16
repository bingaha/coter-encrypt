# 打开网厅浏览器插件

这个目录是社保机器人前端「打开网厅」用的浏览器插件源码。插件不参与 Vue 构建，也不要放进 `public`。开发时浏览器直接加载本目录，不用打包。

## 安装

1. 用 Chrome 或 Edge 打开扩展管理页：`chrome://extensions/` 或 `edge://extensions/`。
2. 打开右上角「开发者模式」。
3. 点「加载已解压的扩展程序」，选择本目录（目录里要有 `manifest.json`）。
4. 确认扩展 ID 是 `kiimpmmmlfdnlemajkknpbmhiaaijdjm`。账号详情页按这个 ID 调用插件，不要改 `manifest.json` 里的 `key`，否则 ID 会变，页面就连不上。

改完本目录里的文件后，回到扩展管理页点「重新加载」，再刷新网页。

## 允许的网页来源

插件默认允许这两个页面直接调用：

- `https://work.yunsheng.cn`
- `https://webdaily.yunsheng.cn`

这份默认值只在本机从未保存过来源列表时生效。如果以前在插件设置里保存过，旧列表会一直用下去，daily 地址不会自动补上。打开扩展详情里的「扩展程序选项」，确认列表里有上面两个地址；没有就点「恢复默认」，然后刷新网页。

`localhost` 不在默认列表里。本地页面要调用时，在选项页单独加一行来源再保存。

## 页面怎么调用

账号详情页点击「打开网厅」后，页面用 `chrome.runtime.sendMessage` 把登录地址、Cookie 和存储项发给本插件。插件写入浏览器后打开登录地址。

页面已经在 `src/views/robot/waccount-detail/component/base-info.vue` 里直接发消息，不需要再把 `web-client.js` 引进 Vue 工程。

## 文件

| 文件 | 作用 |
| --- | --- |
| `manifest.json` | 扩展清单。`key` 用来固定扩展 ID |
| `background.js` | 校验网页来源，写入 Cookie 和存储值，并打开登录地址 |
| `options.html`、`options.js` | 扩展选项页，维护允许调用的网页来源 |
| `web-client.js` | 可选的网页调用封装。当前账号详情页没有引用它 |
| `content-script.js` | 只注入 `http://127.0.0.1/bridge`。账号详情页打开网厅不使用这个脚本 |
