# 演示站

地址 https://touensan.github.io/RustIDC/ ，放在仓库的 `gh-pages` 分支。

把真实前端编译成纯静态页面，接口由浏览器里的假数据回答，不需要服务器。官网、注册登录、用户控制台和运营后台都在里面。正式构建不受影响。

## 怎么进去

登录页已经填好账号、密码和验证码，点「登录」就能进。注册页同样填好了。

| 身份 | 地址 | 账号 |
| --- | --- | --- |
| 客户 | `console/#/login` | `demo@example.com` |
| 站长 | `console/?as=admin#/login` | `admin@example.com` |

密码都是 `demo123456`，图形验证码是 `2357`。未登录直接打开 `workspace/` 会先跳到站长登录页。操作结果保存在当前标签页，底部「重置」恢复初始数据。

## 改前端时必须同时做

**演示站和最新前端保持一致，是每次前端更新的一部分，不留到下次。**

1. 新增或改了接口，在 `api.js` 的 `routes` 里加上对应的一条。需要新数据就写进 `data.js`。
2. 运行 `node demo/check.mjs`。有漏掉的接口会逐条列出。`npm run build:demo` 也会先做这项检查，漏了就编不过。
3. 运行 `RUSTIDC_ORIGIN=https://touensan.github.io npm run build:demo`，用电脑和手机宽度打开改过的页面看一遍。
4. 提交源码后运行 `console/demo/publish.sh <dist-demo 目录>`，整体替换 `gh-pages` 分支。等一两分钟，打开线上地址核对改动。

数据只用虚构内容。邮箱用 `example.com`，IP 用 `192.0.2.x`、`198.51.100.x`、`203.0.113.x`，不要复制正式站的客户、订单、价格来源和密钥。

## 文件

- `install.js`　拦截接口请求、预填登录表单、显示底部切换条
- `api.js`　每个接口怎样回答
- `data.js`　虚构的客户、商品、订单和实例
- `check.mjs`　核对前端用到的接口是否都有回答
- `plugin.js`　构建时写入路径前缀和版本
- `publish.sh`　把编译结果推到 `gh-pages`

默认部署在 `/RustIDC/` 子目录。换地址时设置 `DEMO_BASE`，例如 `DEMO_BASE=/`。
