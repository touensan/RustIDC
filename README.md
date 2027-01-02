<p align="center"><img src="console/src/branding/logo.svg" width="72" alt="RustIDC"></p>

# RustIDC

搭建自己的云服务网站，包含官网、帮助中心、用户控制台、运营后台和 API。

**会用宝塔面板安装 WordPress，就能照着这份图文教程搭好 RustIDC。**

[在线演示](https://touensan.github.io/RustIDC/) · [下载 v0.3.2](https://github.com/touensan/RustIDC/releases/tag/v0.3.2) · [安装教程](#安装教程) · [旧站升级与备份](docs/baota.md#已有站点和开发者)

## 先在线看看

不用安装就能把前台和后台都点一遍。演示站用的是同一份前端代码，登录页已经填好测试账号，直接点「登录」。

| 看什么 | 打开这里 |
| --- | --- |
| 官网首页 | [touensan.github.io/RustIDC](https://touensan.github.io/RustIDC/) |
| 用户控制台 | [客户账号登录](https://touensan.github.io/RustIDC/console/#/login) |
| 运营后台 | [站长账号登录](https://touensan.github.io/RustIDC/console/?as=admin#/login) |
| 注册页 | [体验注册](https://touensan.github.io/RustIDC/console/#/register) |

[![演示站登录页，账号已填好](docs/screenshots/v030-demo-login.png)](https://touensan.github.io/RustIDC/console/#/login)

> 演示站没有后端，客户、订单和服务器都是虚构数据。下单、改价、审核等操作只保存在当前浏览器标签页，点顶部的「重置」恢复原样。不会产生扣款，也不会发送邮件。

## v0.3.2 更新

- **退款状态显示中文**　部分退款的订单不再显示英文。用户的「我的订单」和后台的订单、账单都改了，后台可以按「部分退款」「已退款」筛选
- **工具栏对齐**　电脑上订单、实例等页的搜索框、下拉框和日期框高度一致，筛选和按钮分两行排，不同屏幕宽度都不会错位
- **手机按钮不再贴边**　实例页的「查看登录信息」改为「登录信息」。其他语言的文字较长时会在按钮内换行，不再超出边框

从 v0.3.0 或 v0.3.1 升级只替换程序文件，数据库不变。[升级步骤](docs/baota.md#升级到-v032)

<details>
<summary>v0.3.1 和 v0.3.0 的主要更新</summary>

- **卡片和列表随意切换**　后台的订单、用户、商品、工单、退款、推广、交易市场等列表页，以及用户控制台的资源和工单，都加了切换按钮。选择会记在浏览器里，各页通用
- **手机排版重新整理**　工具栏、统计、按钮和表单重新对齐。列表可以左右滑动，第一列固定不动
- **充值核款更清楚**　付款方式改成开关卡片，凭证在弹窗里核对
- **刷新按钮统一**　页内重复的刷新并入页面右上角
- **雨云自动开通**　后台填入接口密钥，勾选商品，导入后自动同步库存和价格。客户付款后自动开通，收货期内可以退订。[接入步骤](#接入雨云自动开通)
- **选购页重做**　同配置可切换 CPU 型号，流量和线路随型号变化。显示实际库存，支持选择 IP 类型、扩容硬盘和加购流量
- **后台独立成包**　管理界面从公开网页中分离，未登录访问 `/workspace/` 返回 404。登录入口仍是 `/console/#/admin`
- **多个魔方上游**　可在后台添加多个魔方财务连接，凭据加密保存
- **网站主机（预览）**　加入静态主机的商品、域名绑定和节点管理界面。节点安装包还没有公开，暂时不要对外销售

从 v0.2.1 或更早版本升级时，数据库会从 019 迁移到 024，只新增表和初始数据，不改动原有记录。首次启动会多生成一个 `connections.key`，请和 `developer.key` 一起备份。[注意事项](docs/baota.md#从-v021-或更早版本升级)

</details>

**升级前请备份数据库和站点数据目录。** 更早的更新见[历史版本](https://github.com/touensan/RustIDC/releases)。

## 安装教程

按下面六步操作，全程使用浏览器。想让 Codex 或 Claude Code 代劳，看[全自动安装](docs/baota.md#全自动安装)。

### 第一步　准备服务器

**已有服务器？** 确认是 Linux x86_64，装好宝塔面板后看第二步。

**没有服务器，或者手上的不合适，我们极力推荐[雨云](https://www.rainyun.com/awa_?s=rustidc)。**

[![雨云新人优惠，RustIDC 专属邀请码 awa](docs/assets/rainyun-offer.png)](https://www.rainyun.com/awa_?s=rustidc)

[前往雨云注册](https://www.rainyun.com/awa_?s=rustidc)，邀请码 **`awa`**。这是推广链接，通过它注册我们可能获得返佣。注册未满 3 个月并绑定微信的用户可按[活动规则](https://www.rainyun.com/docs/platform/reward/agent)领取首月五折券，适用产品和实际折扣以结算页为准。

- **配置**　访问量不大的站点从 **2 核、4 GB 内存、60 GB SSD** 起步
- **系统**　选 Linux x86_64，例如 Debian 12。当前安装包不支持 ARM 和 Windows
- **IP**　选普通独立公网 IPv4。共享 NAT 没有 80 和 443 端口，不能用
- **宝塔**　能选预装宝塔就勾上。没有预装的，按[宝塔官方图解](https://docs.bt.cn/getting-started/quick-installation-of-bt-panel)安装

[跟着图文选服务器、进宝塔](docs/baota.md#先准备一台服务器)

### 第二步　检查宝塔环境，解析域名

打开「宝塔 → 软件商店 → 已安装」，确认 **Nginx** 和 **MySQL** 都在运行。没有就先搜索安装。

![在宝塔软件商店检查 Nginx 和 MySQL](docs/screenshots/guide-environment.png)

- **宝塔**用 Linux 面板 **13.x** 主账号。菜单按 13.0.0 编写
- **MySQL** 新站建议 **8.4**，也支持 8.0 和 5.7.43 及之后的 5.7 版本。使用默认端口 3306，不要对公网开放。不支持 MariaDB、PostgreSQL、SQLite 和远程数据库
- **域名**在服务商那里添加 A 记录，指向这台服务器的公网 IP。例如想用 `idc.example.com`，主机记录填 `idc`
- **端口**放行 80 和 443，云服务器安全组和系统防火墙都要看
- **磁盘**留出 21 GiB 以上可用空间，并保持 10% 以上空闲

先不要点「添加站点」或「添加数据库」，后面会自动创建。也不需要安装 Rust、Node.js、PHP 或 Redis。

### 第三步　安装 Rust 站点管理器

下载 **[rustsite.zip](https://github.com/touensan/baiyun-bt-rustsite/releases/latest/download/rustsite.zip)**，不要解压。打开「软件商店 → 第三方应用 → 导入插件」，选中它，核对名称「Rust 站点管理」后确认。

![在宝塔软件商店导入 rustsite.zip](docs/screenshots/guide-import.png)

管理器只装一次。已有 **3.3.0 或更高版本**就跳过，旧版请先升级。

### 第四步　导入 RustIDC 安装包

下载 **[RustIDC 0.3.2 快捷安装包](https://github.com/touensan/RustIDC/releases/download/v0.3.2/rustidc-0.3.2-rustsite-linux-x86_64.zip)**，文件名里有 `rustsite`，同样不要解压。

打开「软件商店 → 已安装 → Rust 站点管理 → 设置」，点 **快捷安装**。

![管理器上方的快捷安装入口](docs/screenshots/plugin-start.png)

点「选择 ZIP 文件」，上传刚下载的安装包。这里不要选 `rustsite.zip`，也不要选 GitHub 自动生成的 Source code。

![在管理器里选择 RustIDC 安装包](docs/screenshots/app-pick.png)

<details>
<summary>GitHub 下载慢或连不上</summary>

可以在电脑上从夸克网盘下载[管理器](https://pan.quark.cn/s/d9a378e2fe28)和[文件名含 rustsite 的安装包](https://pan.quark.cn/s/4c81976edb90)。网盘可能仍是旧版，上传前请核对版本和 [v0.3.2 快捷包 SHA-256](https://github.com/touensan/RustIDC/releases/download/v0.3.2/rustidc-0.3.2-rustsite-linux-x86_64.zip.sha256)，不一致就不要用。

</details>

### 第五步　填写域名、邮箱和密码

保留「自动创建数据库和账号」，只填三项。

- **网站域名**只填 `idc.example.com`，不带 `https://` 和路径
- **管理员邮箱**填自己能收信的邮箱，以后用它登录后台
- **登录密码**至少 12 个字符，存进密码管理器

勾选授权，点 **安装并开启 HTTPS**。管理器会建库、建表、创建管理员、启动网站并申请免费证书。

![安装表单，只填域名、邮箱和密码](docs/screenshots/form-desktop.png)

截图沿用早期版本，右上角的版本号以你下载的安装包为准。[手机上的安装表单](docs/screenshots/form-mobile.png)

### 第六步　登录后台

看到「安装完成」后，点「打开运营后台」，或访问 **`https://你的域名/console/#/admin`**。

![安装完成，打开官网和运营后台](docs/screenshots/plugin-done.png)

用刚才填写的邮箱和密码登录，输入图形验证码。

![RustIDC 登录页](docs/screenshots/v030-signin.png)

登录后自动进入运营后台，在左侧「系统」分组打开「站点标识」，换成自己的站名和图标。官网、登录页和控制台会一起更新。

![在站点标识里更换站名和图标](docs/screenshots/brand-desktop.png)

**到这里网站已经搭好。** 接着把数据目录里的 `developer.key` 和 `connections.key` 备份到服务器以外的地方，丢失后网站可能无法启动。[备份方法](docs/baota.md#保管配置和密钥)

证书没申请下来、找不到快捷安装、启动失败，见[卡在哪一步](docs/baota.md#卡在哪一步)。

## 接入雨云自动开通

网站装好后不会自动卖东西。下面的步骤把雨云商品放到你的网站上，客户付款后由程序向雨云下单。

1. 在「Rust 站点管理 → RustIDC → 运行参数」里添加 `RUSTIDC_CATALOG_MODE`，值填 `rain-after`，保存并重启。
2. 打开后台「供应商管理」，选中雨云，点「填写密钥」，粘贴雨云后台的 API 密钥。密钥先验证再保存，页面不会再次显示。
3. 点「读取商品」，按分类、地区筛选，勾选要卖的商品，点「导入」。填写加价比例，可以选择导入后立即上架。

![填写密钥、读取商品、勾选导入三步完成](docs/screenshots/v030-import.png)

4. 准备好真实下单后，再添加运行参数 `RUSTIDC_RAINYUN_PURCHASE`，值填 `on`，重启。回到「自动开通与同步」，点「设置并开启」，按提示设定限额和观察时间。

![自动开通与同步，可查看待充值金额和最晚充值时间](docs/screenshots/v030-auto.png)

> **开启第 4 步后会真实扣除雨云账户余额。** 先充少量余额，自己下一单走完付款、开通和退订，再对外销售。同一个雨云账号只在一个站点开启采购。

设为 `rain-after` 后，网站只展示支持试用的雨云云服务器和物理机，其他上游的商品会隐藏。想同时卖魔方等商品，请先不要设置它。

商品页会写明退订期限、折旧费和退款去向，客户确认收货或超过期限后订单完成。对接魔方财务、配置收款和邮件，见[准备对外营业](docs/baota.md#准备对外营业)。

## 客户怎么买、怎么管

选好地域、线路和配置，右侧实时显示价格和售后规则。

![选购页，可切换 CPU 型号、查看库存和售后规则](docs/screenshots/v030-buy.png)

开通后在「我的产品」找到服务器，点「管理」。可以查看登录信息、开关机、重启、重装系统、续费和提交工单，实际可用操作取决于上游接口和站长开放的权限。

![实例详情，收货期内可确认收货或申请退订](docs/screenshots/v030-server.png)

| 手机选购 | 手机管理实例 |
| --- | --- |
| ![手机选购页](docs/screenshots/v030-buy-mobile.png) | ![手机实例详情](docs/screenshots/v030-server-mobile.png) |

## 界面预览

截图来自演示站，使用虚构数据。点击图片查看原图。

| 官网 | 用户控制台 | 运营后台 |
| --- | --- | --- |
| [![桌面官网](docs/screenshots/home-desktop.png)](docs/screenshots/home-desktop.png) | [![桌面控制台](docs/screenshots/console-desktop.png)](docs/screenshots/console-desktop.png) | [![桌面后台](docs/screenshots/admin-desktop.png)](docs/screenshots/admin-desktop.png) |
| [![手机官网](docs/screenshots/home-mobile.png)](docs/screenshots/home-mobile.png) | [![手机控制台](docs/screenshots/console-mobile.png)](docs/screenshots/console-mobile.png) | [![手机后台](docs/screenshots/admin-mobile.png)](docs/screenshots/admin-mobile.png) |

后台和控制台的列表都可以在**卡片**和**列表**之间切换，浏览器会记住你的选择。没选过时，手机显示卡片，电脑上多数页面显示列表。

| 卡片 | 列表 |
| --- | --- |
| [![后台订单，卡片排列](docs/screenshots/orders-card.png)](docs/screenshots/orders-card.png) | [![后台订单，列表排列](docs/screenshots/orders-list.png)](docs/screenshots/orders-list.png) |
| [![手机上的卡片](docs/screenshots/orders-mobile-card.png)](docs/screenshots/orders-mobile-card.png) | [![手机上的列表，可左右滑动](docs/screenshots/orders-mobile-list.png)](docs/screenshots/orders-mobile-list.png) |

## 功能与边界

- **官网与控制台**　产品介绍、选购、购物车、订单、钱包、工单、实例管理和交易市场
- **运营后台**　管理客户、商品定价与上架、实例操作、收款、邮件服务、验证码及操作审计
- **多语言**　控制台提供简体中文、繁体中文、英语、日语、韩语、法语、德语、意大利语、俄语、越南语十套语言入口。公开站点和教程以中文为主，部分内容仍可能显示原文
- **雨云**　读取云服务器、物理机、游戏云、对象存储目录与报价。自动开通只用于支持试用的云服务器和物理机，默认关闭，游戏云和对象存储暂不支持
- **魔方财务**　可连接多个兼容的魔方上游。另附下游 PHP 模块，支持已绑定实例的查询、同步、开关机和重启。未覆盖自动采购和全版本兼容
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

## 从源码构建

**仅修改源码的开发者需要这一步。** 站长直接下载[成品 ZIP](#第四步导入-rustidc-安装包)。RustIDC 同时包含前端和后端，开发者要先构建网页和服务，再打成一个应用包。不要把整个 GitHub 源码压缩包交给管理器编译。

- **在哪编译**　自己的电脑、现有服务器、其他开发环境都可以。电脑上可以使用匹配服务器的 Linux x86_64 环境。成品包可以从电脑直接上传，宝塔无需连接开发电脑。
- **需要多少资源**　首次编译可按 **4 核、8 GB 内存、30 GiB 可用磁盘**规划，建议先用 2 个并行任务。这是开发时的估算，实际峰值取决于依赖和并行数。若服务器还在运行 MySQL 或其他网站，先看剩余内存和空间，吃紧时在电脑上编译，或把 `-j 2` 改成 `-j 1`。[如何判断机器是否合适](https://github.com/touensan/baiyun-bt-rustsite/blob/main/BUILD.md#怎样判断机器够不够用)
- **用哪些工具**　示例使用 Rust 1.98.1、Node.js 22.23.3、Python 3 和 C 工具链。即使只运行后端的 `cargo build` 或 `cargo test`，也要保留与 `backend` 同级的 `console` 目录中的 [默认标识文件](console/src/branding/logo.svg)。后端在编译时直接嵌入 `console/src/branding/logo.svg`。下面在与服务器兼容的 Linux x86_64 环境中，从仓库根目录执行。

```sh
(cd console && npm ci && npm run build)
(cd backend && cargo test --locked --release -j 2 && cargo build --locked --release -j 2)
python3 deploy/package.py backend/target/release/rustidc console/dist console/dist-management rustidc-0.3.2-rustsite-linux-x86_64.zip
```

前端会生成两份产物。`console/dist` 是公开网页，`console/dist-management` 是运营后台，打包后分别放进 `public` 和 `management`。程序启动时会检查 `management`，缺少它无法启动。

本命令使用[安装清单](deploy/rustsite.json)生成独立网站包，不含管理器。升级时同步清单和发布文件名中的应用版本。[快捷安装规范](https://github.com/touensan/baiyun-bt-rustsite/blob/main/QUICKSTART.md)

以上示例使用本机默认 Rust 目标。官方成品包采用 x86_64 Linux musl。自己编译时请核对 CPU 架构、系统库和启动结果，Windows 的 `.exe` 或 macOS 原生程序无法直接运行在 Linux 服务器上。

回到宝塔「Rust 站点管理 → 快捷安装」上传生成的 ZIP，已有快捷安装站点按[升级指南](docs/baota.md#已有站点和开发者)备份并更新应用。程序从工作目录读取 `public`，从可执行文件同级读取 `management`，监听本机回环地址，端口由管理器提供。[手动配置参考](docs/baota.md#已有站点和开发者)。不要启用内部测试特性或提交实际配置。

### 更新在线演示

演示站由同一份前端加上浏览器里的假接口生成，放在 `gh-pages` 分支。**以后每次改前端，都在同一次更新里补齐演示数据并重新发布演示站。** 接口没补齐时构建会直接失败。[操作步骤](console/demo/README.md)

### 数据库迁移与启动

- **使用数据库环境变量**（含宝塔快捷安装）时，设置 `RUSTIDC_DB_NAME`、`RUSTIDC_DB_USER`、`RUSTIDC_DB_PASSWORD` 和 `RUSTIDC_ORIGIN`。`./rustidc serve`（等同于 `./rustidc`）会先执行待处理的数据库迁移，仅在用户表为空时使用初始管理员配置创建账号。无需另跑迁移。
- **使用连接文件**时，不设置 `RUSTIDC_DB_NAME`。先运行 `./rustidc migrate`，再运行 `./rustidc serve`。两个命令分别读取[配置目录](docs/baota.md#保管配置和密钥)中的 `migrate.url` 和 `db.url`，应指向同一数据库。此时 `serve` 不自动迁移或创建管理员，新站空库迁移后需先配置初始管理员并运行 `./rustidc init-admin`。

两种方式下，单独运行 `./rustidc migrate` 都只执行数据库迁移，完成后退出。它不会启动网站、创建管理员或生成密钥文件。

## 许可

[MIT](LICENSE) 允许商用和闭源修改，分发时保留版权与许可声明。第三方资源见 [NOTICE](NOTICE.md)。

## 反馈

遇到问题或有建议，发邮件到 [wsygxb@qq.com](mailto:wsygxb@qq.com)，也可以加微信。

<details>
<summary>微信</summary>

<img src="docs/contact/wechat-feedback.jpg" width="240" alt="微信二维码">

</details>
