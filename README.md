<p align="center"><img src="console/src/branding/logo.svg" width="72" alt="RustIDC"></p>

# RustIDC

搭建自己的云服务网站，包含官网、帮助中心、用户控制台、运营后台和 API。

**会用宝塔面板安装 WordPress，就能照着这份图文教程搭好 RustIDC。**

[下载 v0.2.1](https://github.com/touensan/RustIDC/releases/tag/v0.2.1) · [新站安装](#第一次搭建) · [旧站升级与备份](docs/baota.md#已有站点和开发者)

## v0.2.1 更新

快捷包需要 Rust 站点管理器 3.3.0 或更高版本。从 0.2.0 升级仍会重启，请在低峰期操作。此后两个版本都声明支持平滑更新时，管理器会先检查新版，再切换流量，最多等待旧连接 60 秒。新版通过共享数据目录保存短期验证码和限流记录，停机时等待已开始的邮件发送。后续数据库变更应先加后删，至少间隔一个版本并确认旧代码已不依赖原字段后再删除。

## v0.2.0 更新

以下五张截图均来自 RustIDC 实际界面，账户与资源使用演示数据。

**从商品分类找到自己的服务器。** 控制台「订购产品」和「我的产品」沿用同一套分类。商品下架后，名下还有实例的用户仍能从原分类进入，也可以打开「全部资源」查找。

![我的产品按商品分类显示已有资源](docs/screenshots/v020-resources.png)

**按需要开放 API 权限。** 打开「API 管理」，只查询订单和实例时保留默认只读权限。需要远程重启或余额消费时，再单独授权。新签发的密钥可用邮箱验证码再次查看。

![在 API 管理中点击「查看密钥」后弹出的邮箱验证窗口](docs/screenshots/v020-api.png)

> 旧密钥仍可调用，原文无法恢复。如需回显，请主动轮换一次。每个账户同时只有一枚有效密钥，轮换后旧密钥立即失效，请同步更新所有调用方。

**查看实名认证结果。** 个人认证通过后可查看脱敏资料。历史记录未保存的预览无法补显。企业资料由站方人工审核。

![实名认证页面](docs/screenshots/v020-identity.png)

**检查登录设备。** 打开「账户设置」查看在线设备，发现陌生会话时可将对应设备下线。这里也可以更换头像、修改密码。

![账户设置页面](docs/screenshots/v020-account.png)

**续费前先看图解。** 在帮助中心打开「查看到期时间与续费订单」，点击「查看全部资源」直达「我的产品 → 全部资源」（`/console/#/all`），按名称、IP 或 ID 找到实例，核对续费前后的到期时间。

开发者可直接访问站点的公开 API 文档 `/docs/api/`，对照 cURL 调用示例和 JSON 返回示例调试接口。

![帮助中心的图文续费教程](docs/screenshots/v020-guides.png)

**旧站升级前**请备份数据库和站点配置。使用管理器注入的数据库环境变量启动时，程序会将数据库从 010 迁移至 019。首次生成的 `developer.key` 也要安全备份，丢失会导致服务无法重启。[查看备份与恢复步骤](docs/baota.md#已有站点和开发者)

运营后台增加了企业实名审核、退款管理、支付异常处理和营收报表。站长还可以在推广中心管理优惠券，按岗位分配后台权限。[营业前检查第三方配置](docs/baota.md#准备对外营业)

## 先准备一台服务器

**已有服务器？** 装好宝塔面板后，直接[检查宝塔环境](#先准备好宝塔环境)。

**如果还没买服务器，我们极力推荐[雨云](https://www.rainyun.com/awa_?s=rustidc)。**

[![雨云新人优惠，邀请码 awa](docs/assets/rainyun-offer.png)](https://www.rainyun.com/awa_?s=rustidc)

[前往雨云注册](https://www.rainyun.com/awa_?s=rustidc)（推广链接），邀请码 **`awa`**。注册未满 3 个月并绑定微信的用户可按[活动规则](https://www.rainyun.com/docs/platform/reward/agent)领取首月五折券，适用产品和实际折扣以结算页为准。 通过推广链接注册，我们可能获得返佣。

购买时如果能选预装宝塔，开机后直接进面板，接着就能按图安装。

第一次搭小型网站，可以从 **2 核、4 GB 内存、60 GB SSD** 起步，选 Linux x86_64 和普通独立公网 IPv4。直接用成品包，不必为编译另买机器。[跟着图文选服务器、进宝塔](docs/baota.md#先准备一台服务器)

## 先准备好宝塔环境

- **服务器**选 Linux x86_64（AMD64），使用 systemd。宝塔 Linux 面板 **13.x** 主账号，菜单按 13.0.0 编写。当前安装包不支持 ARM 或 Windows 服务器。
- **软件商店**启动 Nginx（验证版本 1.24.0）和同机 MySQL。新站建议 **MySQL 8.4**，也支持 8.0 和 5.7.43 及之后的 5.7 版本。使用默认端口 3306、InnoDB，插件自动创建 utf8mb4 数据库。不要对公网开放 3306。
- **网站**准备一个已解析到本机、尚未建站的域名，放行网站的 80 和 443 端口。网站文件和数据库所在磁盘各建议留 21 GiB 以上可用空间，并保留超过 10% 的空间和 inode。
- **运行发布包**不需要安装 Rust、Cargo、Node.js、PHP 或 Redis。只有从源码构建才用到 Rust 1.98.1 和 Node.js 22.23.3（参考版本）。

v0.1.0 实测空库首启和重启通过的版本是 **MySQL 8.4.13、8.0.46 和 5.7.43**。一键安装不支持 MariaDB、PostgreSQL、SQLite、远程库及其他 MySQL 系列。[查看环境、版本和域名配置图解](docs/baota.md#先看服务器能不能装)

## 第一次搭建

**方法一　让 Codex 或 Claude Code 全自动安装。** 助手所在的电脑需要 Python 3.10+，面板需要可信的 HTTPS 地址。 [按图复制安装提示词](docs/baota.md#全自动安装)，在宝塔开启 API，把助手的出口 IP 加到白名单。通过安全输入提供密钥后，[宝塔 API Skill](https://github.com/touensan/baota-api-skill)（3.x）会复用兼容的 [Rust 站点管理器](https://github.com/touensan/baiyun-bt-rustsite)，首次使用时自动安装。网站包独立下载，建库、创建管理员和配置 HTTPS 全程自动完成。

**方法二　自己在宝塔里点几下。** 无需开 API，也不用预先建站、建库或填写运行变量。

1. **管理器只装一次。** 已有 3.3.0 或更高版本就跳过，旧版请先升级管理器。首次使用时下载 [rustsite.zip](https://github.com/touensan/baiyun-bt-rustsite/releases/latest/download/rustsite.zip)，在「软件商店 → 第三方应用 → 导入插件」上传它。
2. 下载 **[RustIDC 0.2.1 快捷安装包](https://github.com/touensan/RustIDC/releases/download/v0.2.1/rustidc-0.2.1-rustsite-linux-x86_64.zip)**。打开「Rust 站点管理 → 设置 → 快捷安装」，直接选择这个网站 ZIP。
3. 保留「自动创建数据库和账号」，只填 **域名、邮箱、登录密码**。勾选授权，点「安装并开启 HTTPS」。
4. 点「打开运营后台」，登录后打开「系统 → 站点标识」，换成自己的站名和图标。

如果中国大陆的服务器从 GitHub 下载缓慢或连接不稳定，可在电脑上通过夸克网盘下载[管理器](https://pan.quark.cn/s/d9a378e2fe28)和[文件名含 rustsite 的应用包](https://pan.quark.cn/s/4c81976edb90)。网盘文件可能仍是旧版。请先核对版本和 [v0.2.1 快捷包 SHA-256](https://github.com/touensan/RustIDC/releases/download/v0.2.1/rustidc-0.2.1-rustsite-linux-x86_64.zip.sha256)，确认一致后再上传，无需解压。

[一步一步看图安装](docs/baota.md#手动安装) · [手机安装表单](docs/screenshots/form-mobile.png) · [证书失败怎么重试](docs/baota.md#卡在哪一步) · [查看界面](#界面预览)

![安装表单，只填域名、邮箱和密码](docs/screenshots/form-desktop.png)

<details>
<summary>查看登录后的站名和图标设置</summary>

![站点设置](docs/screenshots/brand-desktop.png)

</details>

## 雨云服务器从选配到管理

以下沿用早期版本截图，展示的是**搭好 RustIDC 后，客户在你的网站里买服务器**的流程。为自己搭站请看前面的[准备服务器](#先准备一台服务器)。

以雨云香港二区的 **2 核 4 GB** 云服务器为例，客户选择 Debian 12、40 GB 云 SSD 和独立 IPv4，给服务器取名 `web-hk-01`。加入购物车后，仍可修改配置、调整数量，再确认金额。

<details>
<summary>展开查看电脑端完整选配长图，含地域、线路、套餐、系统镜像和账单预览</summary>

![雨云云服务器选配和账单预览](docs/screenshots/rain-config-desktop.png)

</details>

| 购物车核对配置和价格 | 开通后查看服务器列表 |
| --- | --- |
| ![购物车中的香港二区云服务器](docs/screenshots/rain-cart-desktop.png) | ![用户的云服务器列表](docs/screenshots/rain-list-desktop.png) |

**开通后，客户在哪里管理？** 登录用户控制台，打开「我的产品 → 全部资源」，在[服务器列表](docs/screenshots/rain-list-desktop.png)找到 `web-hk-01`，点击「管理」。

![用户管理已开通的云服务器，查看公网 IP、系统镜像、到期时间和电源控制](docs/screenshots/rain-server-desktop.png)

客户可以查看运行状态、公网 IP、系统镜像和到期时间，也可按权限查看连接信息、开关机、重启、同步状态、续费或提交工单。具体操作取决于上游接口和站长开放的权限。

### 手机端操作

| [选择套餐](docs/screenshots/rain-config-mobile.png) | 确认购物车 | 我的云服务器 | 管理实例 |
| --- | --- | --- | --- |
| [![手机选配，点击查看完整长图](docs/screenshots/rain-plans-mobile.png)](docs/screenshots/rain-config-mobile.png) | ![手机购物车](docs/screenshots/rain-cart-mobile.png) | ![手机实例列表](docs/screenshots/rain-list-mobile.png) | ![手机实例管理](docs/screenshots/rain-server-mobile.png) |

> 选配页面使用已同步的雨云商品和配置选项。价格仅作示例，购物车、购买结果和服务器均为模拟数据，未发生实际交易。

## 功能与边界

- **官网与控制台**　产品介绍、选购、购物车、订单、钱包、工单、实例管理和交易市场
- **运营后台**　管理客户、商品定价与上架、实例操作、收款、邮件服务、验证码及操作审计
- **多语言**　控制台提供简体中文、繁体中文、英语、日语、韩语、法语、德语、意大利语、俄语、越南语十套语言入口。公开站点和教程以中文为主，部分内容仍可能显示原文
- **雨云**　云服务器、物理机、游戏云、对象存储目录与报价。履约需按产品和授权核对，不默认开通付费采购
- **魔方财务**　可连接兼容的魔方上游。另附下游 PHP 模块，支持已绑定实例的查询、同步、开关机和重启。未覆盖自动采购和全版本兼容
- **自定义插件**　在后台管理内置插件。开发者可按 [SupplyPlugin 接口](backend/src/plugins/mod.rs) 扩展供应商并重新编译，参考[雨云实现](backend/src/plugins/rainyun)
- **开放 API**　部署后访问 `/docs/api/`，按账户授权使用钱包、实例和控制接口。勿将密钥放在浏览器前端

### 魔方下游接入

将 [rustidc 模块](integrations/mofang/rustidc) 安装至兼容的魔方服务器模块目录。使用 PHP 8.1+ 和 cURL。为对应的 RustIDC 账户创建最小权限 API 密钥。把配置放在下游服务器的网站目录之外，默认位置为 `/etc/rustidc-mofang.json`，仅允许运行模块的服务用户读取。

```json
{
  "origin": "https://idc.example.com",
  "token": "替换为该账户的 API 密钥",
  "bindings": {
    "11": { "user": 42, "instance": "替换为 RustIDC 实例编号" }
  }
}
```

示例中 11 是下游主机编号，42 是对应的下游客户编号。先验证归属和状态，再按需开放电源操作。模块通过了[接口契约测试](tests/mofang.php)，接入实际魔方版本前请先在测试环境验证。

## 界面预览

以下为早期版本截图，使用示例数据，不包含生产账户。点击图片查看原图。

| 官网 | 用户控制台 | 运营后台 |
| --- | --- | --- |
| [![桌面官网](docs/screenshots/home-desktop.png)](docs/screenshots/home-desktop.png) | [![桌面控制台](docs/screenshots/console-desktop.png)](docs/screenshots/console-desktop.png) | [![桌面后台](docs/screenshots/admin-desktop.png)](docs/screenshots/admin-desktop.png) |
| [![手机官网](docs/screenshots/home-mobile.png)](docs/screenshots/home-mobile.png) | [![手机控制台](docs/screenshots/console-mobile.png)](docs/screenshots/console-mobile.png) | [![手机后台](docs/screenshots/admin-mobile.png)](docs/screenshots/admin-mobile.png) |

## 从源码构建

**仅修改源码的开发者需要这一步。** 站长直接下载[成品 ZIP](docs/baota.md#手动安装)。RustIDC 同时包含前端和后端，开发者要先构建网页和服务，再打成一个应用包。不要把整个 GitHub 源码压缩包交给管理器编译。

- **在哪编译**　自己的电脑、现有服务器、其他开发环境都可以。电脑上可以使用匹配服务器的 Linux x86_64 环境。成品包可以从电脑直接上传，宝塔无需连接开发电脑。
- **需要多少资源**　首次编译可按 **4 核、8 GB 内存、30 GiB 可用磁盘**规划，建议先用 2 个并行任务。这是开发时的估算，实际峰值取决于依赖和并行数。若服务器还在运行 MySQL 或其他网站，先看剩余内存和空间，吃紧时在电脑上编译，或把 `-j 2` 改成 `-j 1`。[如何判断机器是否合适](https://github.com/touensan/baiyun-bt-rustsite/blob/main/BUILD.md#怎样判断机器够不够用)
- **用哪些工具**　示例使用 Rust 1.98.1、Node.js 22.23.3、Python 3 和 C 工具链。即使只运行后端的 `cargo build` 或 `cargo test`，也要保留与 `backend` 同级的 `console` 目录中的 [默认标识文件](console/src/branding/logo.svg)。后端在编译时直接嵌入 `console/src/branding/logo.svg`。下面在与服务器兼容的 Linux x86_64 环境中，从仓库根目录执行。

```sh
(cd console && npm ci && npm run build)
(cd backend && cargo test --locked --release -j 2 && cargo build --locked --release -j 2)
python3 deploy/package.py backend/target/release/rustidc console/dist rustidc-0.2.1-rustsite-linux-x86_64.zip
```

本命令使用[安装清单](deploy/rustsite.json)生成独立网站包，不含管理器。升级时同步清单和发布文件名中的应用版本。[快捷安装规范](https://github.com/touensan/baiyun-bt-rustsite/blob/main/QUICKSTART.md)

以上示例使用本机默认 Rust 目标。官方成品包采用 x86_64 Linux musl。自己编译时请核对 CPU 架构、系统库和启动结果，Windows 的 `.exe` 或 macOS 原生程序无法直接运行在 Linux 服务器上。

回到宝塔「Rust 站点管理 → 快捷安装」上传生成的 ZIP，已有快捷安装站点按[升级指南](docs/baota.md#已有站点和开发者)备份并更新应用。程序从工作目录读取 `public`，监听本机回环地址，端口由管理器提供。[手动配置参考](docs/baota.md#已有站点和开发者)。不要启用内部测试特性或提交实际配置。

### 数据库迁移与启动

- **使用数据库环境变量**（含宝塔快捷安装）时，设置 `RUSTIDC_DB_NAME`、`RUSTIDC_DB_USER`、`RUSTIDC_DB_PASSWORD` 和 `RUSTIDC_ORIGIN`。`./rustidc serve`（等同于 `./rustidc`）会先执行待处理的数据库迁移，仅在用户表为空时使用初始管理员配置创建账号。无需另跑迁移。
- **使用连接文件**时，不设置 `RUSTIDC_DB_NAME`。先运行 `./rustidc migrate`，再运行 `./rustidc serve`。两个命令分别读取[配置目录](docs/baota.md#保管配置和密钥)中的 `migrate.url` 和 `db.url`，应指向同一数据库。此时 `serve` 不自动迁移或创建管理员，新站空库迁移后需先配置初始管理员并运行 `./rustidc init-admin`。

两种方式下，单独运行 `./rustidc migrate` 都只执行数据库迁移，完成后退出。它不会启动网站、创建管理员或生成 `developer.key`。

## 许可

[MIT](LICENSE) 允许商用和闭源修改，分发时保留版权与许可声明。第三方资源见 [NOTICE](NOTICE.md)。

问题反馈：[wsygxb@qq.com](mailto:wsygxb@qq.com)

<details>
<summary>微信</summary>

<img src="docs/contact/wechat-feedback.jpg" width="240" alt="微信二维码">

</details>
