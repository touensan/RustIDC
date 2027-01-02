# 用宝塔搭建 RustIDC

**会用宝塔面板安装 WordPress，就能跟着下面的步骤搭好 RustIDC。** 用一台全新的服务器就可以开始。

已有 RustIDC 站点？直接看[备份和升级](#已有站点和开发者)，保留原站和数据库。下方安装截图沿用早期版本示例，下载时认准 **v0.3.2**。

还没决定要不要装，先看[在线演示](https://touensan.github.io/RustIDC/)，登录页已填好测试账号。

## 先准备一台服务器

**已有服务器？** 装好宝塔面板后，直接[检查现有环境](#先看服务器能不能装)。

**第一次买服务器，我们首推 [雨云](https://www.rainyun.com/awa_?s=rustidc)。** 选云服务器时可以一并检查是否支持预装宝塔，省去自己连终端安装面板的步骤。注册时填邀请码 **`awa`**。

[![在雨云注册，邀请码 awa](assets/rainyun-offer.png)](https://www.rainyun.com/awa_?s=rustidc)

### 从选配置到打开面板

1. 登录雨云，在「云产品」里选 **云服务器（RCS）**。第一次搭访问量不大的站点，建议从 **2 核、4 GB 内存、60 GB SSD** 起步。已有机器只要满足下面的环境和空间要求，可以先试装成品包。
2. 系统选 **Linux x86_64**，例如 Debian 12。建公开网站选 **普通独立公网 IPv4**，记下这个 IP，稍后解析域名会用到。共享 NAT 无法直接使用本教程需要的 80 和 443 端口。[查看雨云的 IP 说明](https://www.rainyun.com/docs/products/rcs/manual/ip)
3. 在预装软件里找到 **宝塔面板** 就勾选它。确认系统盘大小、IP、带宽、备份、首期和续费金额后再购买。[查看新人优惠的领取条件](https://www.rainyun.com/docs/platform/reward/agent)。上方为推广入口，我们可能获得返佣，实际优惠以结算页为准。
4. 等服务器显示「运行中」。预装过宝塔的，点管理页的 **管理面板**，用主账号登录。[雨云官方操作图解](https://www.rainyun.com/docs/products/rcs/buy/start)
5. 如果新机器没有预装宝塔，按[宝塔官方安装图解](https://docs.bt.cn/getting-started/quick-installation-of-bt-panel)在全新 Linux 系统上安装。已有网站的服务器不要重装系统或重复安装面板。

**能打开宝塔首页后就可以往下看。** 普通站长使用 RustIDC 成品包即可，服务器只需负责运行网站。开发者如果想自己修改源码，可以[在电脑或现有服务器上编译后上传](../README.md#从源码构建)。

## 先看服务器能不能装

- **服务器**选 Linux x86_64（AMD64），使用 systemd。宝塔 Linux 面板 **13.x** 主账号，菜单按 13.0.0 编写。当前安装包不支持 ARM 或 Windows 服务器。
- **软件商店**启动 Nginx（验证版本 1.24.0）和同机 MySQL。新站建议 **MySQL 8.4**，也支持 8.0 和 5.7.43 及之后的 5.7 版本。使用默认端口 3306、InnoDB，插件自动创建 utf8mb4 数据库。不要对公网开放 3306。
- **网站**准备一个已解析到本机、尚未建站的域名，放行网站的 80 和 443 端口。网站文件和数据库所在磁盘各建议留 21 GiB 以上可用空间，并保留超过 10% 的空间和 inode。
- **运行发布包**不需要安装 Rust、Cargo、Node.js、PHP 或 Redis。只有从源码构建才用到 Rust 1.98.1 和 Node.js 22.23.3（参考版本）。

打开「宝塔 → 软件商店 → 已安装」。没有 Nginx 或 MySQL，就先在软件商店搜索并安装。**看到两个服务都在运行就够了，先不要点「添加站点」或「添加数据库」。**

![在宝塔软件商店检查 Nginx 和 MySQL](screenshots/guide-environment.png)

已用 RustIDC v0.1.0 在 **MySQL 5.7.43、8.0.46、8.4.13** 的独立空库验证建表、创建管理员和去掉初始密码配置后重启。其他小版本没有逐一验证。一键安装不支持 MySQL 5.6、5.7.42 及更早版本、9.x、MariaDB、PostgreSQL、SQLite 或远程数据库。如果现有 MySQL 版本不兼容，请另选服务器，避免影响其他网站。

在域名服务商的解析页添加 **A 记录**。例如，想用 `idc.example.com` 建站，就在 `example.com` 的解析页把主机记录填成 `idc`，记录值填服务器的公网 IPv4。有 AAAA 记录时也要指向这台服务器。以下网址和邮箱都是例子，请换成自己的。

**选一种安装方法就行。** 你可以[让 Codex 或 Claude Code 全自动安装](#全自动安装)，也可以[在宝塔里手动安装](#手动安装)。已有兼容的管理器，直接复用。

## 全自动安装

[宝塔 API Skill](https://github.com/touensan/baota-api-skill)（3.x）会先看有没有 [Rust 站点管理器](https://github.com/touensan/baiyun-bt-rustsite)。没有时安装管理器最新正式版，已有兼容版本时直接复用。它会单独下载并核对 RustIDC 最新发布的快捷包，检查环境、创建独立数据库、初始化管理员、启动网站、申请免费证书并验证 HTTPS。无需 SSH 登录服务器。若不打算把面板管理权限交给助手，请选手动安装。

### 第一步　把这段话发给 Codex 或 Claude Code

在自己信任、能访问宝塔的电脑上操作。需要 Python 3.10 或更新版本。下面这一步只装本地工具并查出口 IP。

```text
请从 https://github.com/touensan/baota-api-skill
从 Releases 下载最新正式版，检查源码，按当前客户端安装一次。
Codex 用 python3 install.py codex
Claude Code 用 python3 install.py claude
已有同名 Skill 就保留它。进入本次下载的 baota-panel 目录读 SKILL.md，
运行 python3 bt_api.py public-ip，告诉我白名单该填的 IP。
只装本地 Skill，等我配置好宝塔再连。
```

### 第二步　开启接口，设置授权 IP

用主账号进入宝塔左侧 **设置 → 常用设置**，找到「API 接口」，打开开关，点 **API 接口配置**。有些版本显示为「面板 API」。如果本来就开着，直接进入配置，不要重置密钥。

![在设置里开启 API 接口并打开配置](screenshots/guide-api.png)

在「IP 白名单」末尾另起一行，填助手刚查到的 **执行机公网 IP**，点「保存」。在电脑上运行助手就填电脑的出口 IP，在远程开发机上运行就填开发机的出口 IP。图中的 `203.0.113.24` 仅为示例。保留原有授权，不填 `*` 或全网地址。

![配置面板 API，填写执行机 IP 并保存](screenshots/guide-ip.png)

把「接口密钥」复制到助手提供的**安全输入框**或你控制的私有文件。不要把它发进聊天、截图或 Issue。面板地址只保留 `https://域名:端口`，去掉登录入口路径。没有安全输入框时，按[本机隐藏输入说明](https://github.com/touensan/baota-api-skill#密钥怎么交给工具)操作。远程面板需有受信任的 HTTPS 证书。

### 第三步　替换示例后发送安装指令

```text
我授权在 https://panel.example.com:8888 上用宝塔 API
全自动安装 Rust 站点管理器和 RustIDC 新站。
域名 idc.example.com，管理员邮箱 admin@example.com。
我有权使用该域名，同意新建独立数据库、启动服务、
申请 Let's Encrypt 免费证书并强制 HTTPS。
密钥用安全输入或私有文件，不发到聊天中。
用本次下载的 baota-panel/deploy.py 先检查面板。
已有 3.3.0 或更高版本的管理器就直接复用，独立下载并校验最新 RustIDC 快捷包。
碰到已有站点或需要升级旧插件就停下，保留原数据。
完成后验证首页、后台入口和健康检查。
告诉我后台网址和密码文件位置，不要显示密码。
```

管理员密码保存在运行助手的设备上。本人打开提示中的文件，把密码存入密码管理器，确认登录成功后删除临时文件。若已装过旧版管理器，请先备份，核对升级范围。出现同名站点时不要删除旧站。

安装后移除本次临时加入的 IP。若只为这一次安装开启 API，且没有其他服务依赖它，可以关回去。请把接口密钥当作面板管理权限保管。[宝塔官方 API 说明](https://docs.bt.cn/user-guide/config/common/panel-api)

## 手动安装

这条路全程用浏览器，**无需开启宝塔 API**。

### 第一步　管理器只装一次

在「软件商店 → 已安装」搜索「Rust 站点管理」。**已有 3.3.0 或更高版本，直接去第二步。** 旧版 2.6.0 或 2.7.0 需要先备份配置、站点数据和数据库，保留旧版本，再单独升级。不要卸载原站。

还没有管理器，下载 **[rustsite.zip](https://github.com/touensan/baiyun-bt-rustsite/releases/latest/download/rustsite.zip)**，不要解压。打开宝塔 **软件商店 → 第三方应用 → 导入插件**，选中这个 ZIP。核对名称「Rust 站点管理」后确认。[管理器校验文件](https://github.com/touensan/baiyun-bt-rustsite/releases/latest/download/rustsite.zip.sha256)

![宝塔软件商店第三方应用导入 rustsite.zip](screenshots/guide-import.png)

### 第二步　导入独立网站包

下载 **[RustIDC 0.3.2 快捷安装包](https://github.com/touensan/RustIDC/releases/download/v0.3.2/rustidc-0.3.2-rustsite-linux-x86_64.zip)**。文件名里有 `rustsite`，请保留 ZIP 格式。网站包不含插件。[网站包校验文件](https://github.com/touensan/RustIDC/releases/download/v0.3.2/rustidc-0.3.2-rustsite-linux-x86_64.zip.sha256)

GitHub 下载不畅时可查看夸克备用入口（[管理器](https://pan.quark.cn/s/d9a378e2fe28)、[网站包](https://pan.quark.cn/s/4c81976edb90)）。离线文件可能滞后，请按对应发布页核对版本和 SHA-256。若只有旧版，请从 GitHub 获取新版，不要改名后上传。

进入「软件商店 → 已安装 → Rust 站点管理 → 设置」。点 **快捷安装**。

![管理器上方的快捷安装和应用市场入口](screenshots/plugin-start.png)

点「选择 ZIP 文件」，上传刚下载的 `rustidc-0.3.2-rustsite-linux-x86_64.zip`。这里不要选 `rustsite.zip`、普通网站包或 GitHub 自动生成的 Source code。

![在管理器里选择 RustIDC 应用 ZIP](screenshots/app-pick.png)

<details>
<summary>也可以从应用市场找到 RustIDC</summary>

打开「应用市场」，在 RustIDC 下点「下载应用包」。在发布页选择文件名包含 `rustsite` 的 Linux x86_64 ZIP。回到这一页，点「导入安装」选文件。两种入口选一种即可。

![应用市场提供项目与下载链接](screenshots/app-market.png)

</details>

### 第三步　填写域名和管理员信息

看到「安装 RustIDC」，核对应用版本和下载来源。保留 **自动创建数据库和账号**，只填下面三项。

- **网站域名**只填 `idc.example.com`，去掉 `https://` 和路径。
- **邮箱**用自己能收信的邮箱，今后用它登录后台。
- **登录密码**设置至少 12 个字符的独立密码，保存在密码管理器里。

已有独立空库的站长也可以选「使用本机已有的空库」，填写库名、专用账号和密码。不要使用 root 账号或其他网站正在使用的数据库。

核对域名，勾选授权，点 **安装并开启 HTTPS**。等待插件建库、建表、创建管理员、启动网站并申请证书。首次配置由插件自动清理，不用手动改运行参数。

![RustIDC 安装表单及自动检查结果](screenshots/form-desktop.png)

[在手机上查看同一张表单](screenshots/form-mobile.png)

## 登录网站

看到「RustIDC 安装完成」或助手返回 HTTPS 验证通过后，打开 **`https://你的域名/console/#/admin`**，使用刚才的邮箱、密码和页面验证码登录。登录后地址会变成 `/workspace/#/admin`。没登录时直接访问 `/workspace/` 会显示 404，这是正常的，请从上面的入口登录。若浏览器提示证书异常，先解决证书问题，不要输入密码。

![安装完成后的官网和后台入口](screenshots/plugin-done.png)

![登录页](screenshots/v030-signin.png)

在运营后台左侧「系统」分组打开「站点标识」，填写站名，点「选择图片」，核对日间和夜间预览，点「保存更改」。保存后刷新首页即可看到新名称和图标。

![站点设置与图标预览](screenshots/brand-desktop.png)

## 卡在哪一步

**证书没申请下来。** 网站和数据库已经保留。核对 A / AAAA 记录、云服务器安全组和系统防火墙是否放行 80、443，再点 **重试 HTTPS**。关掉窗口后可在插件站点列表点「继续 HTTPS」。使用助手时说「只为我的域名重试 HTTPS，保留现有站点和数据库」。若已有不匹配的证书，先在「SSL 证书」中检查。

![只重试证书，不重新安装](screenshots/plugin-retry.png)

**找不到快捷安装。** 确认打开的是「Rust 站点管理」插件设置，本版快捷包要求管理器至少为 3.3.0。刷新面板后再打开。若提示缺少快捷安装声明，确认网站包文件名含 `-rustsite-`，然后重新选择。

**提示域名已占用。** 如果这个域名已绑定其他网站，请保留原站，换一个空闲子域名。

**面板连接失败。** 核对面板根地址和端口、HTTPS 证书、API 开关、IP 白名单与时间。切换网络后授权 IP 可能变化。没有稳定出口时可以手动安装。

**启动失败或超时。** 先看网站列表、管理器运行概况和宝塔数据库列表。若提示已保留本次数据库，请记下库名并核查，避免重复创建。不要公开完整日志、密钥或数据库密码。若提示「恢复托管」，先修复 Nginx 配置并核对所指站点。

## 准备对外营业

- **雨云**　打开后台「供应商管理」，选中雨云，点「填写密钥」。密钥保存在数据目录，页面不会再次显示。完整步骤见[接入雨云自动开通](../README.md#接入雨云自动开通)，涉及的运行参数见下表。
- **魔方财务**　可在「供应商管理」里点「新增魔方站点」添加多个连接。沿用旧方式时使用 `RUSTIDC_MOFANG_ORIGIN`、`RUSTIDC_MOFANG_USER` 和 `RUSTIDC_MOFANG_KEY`，地址使用 HTTPS 根地址。

| 运行参数 | 填什么 | 作用 |
| --- | --- | --- |
| `RUSTIDC_CATALOG_MODE` | `rain-after` | 只展示支持试用的雨云云服务器和物理机，按收货期售后规则销售。不填则按普通商品目录展示，不自动开通 |
| `RUSTIDC_RAINYUN_PURCHASE` | `on` | 允许本站向雨云真实下单。还要在后台点「设置并开启」才会生效。**会扣除雨云账户余额** |
| `RUSTIDC_RAINYUN_KEY` | 接口密钥 | 可选。填了之后只能在这里更换，后台不再接收密钥 |
| `RUSTIDC_RAINYUN_KEY_TYPE` | `bearer` 或 `legacy` | 可选，与上一项配套。新版密钥填 `bearer`，不填按旧版处理 |

停止自动开通，在后台点「停止自动开通」，或删除 `RUSTIDC_RAINYUN_PURCHASE` 后重启。

- 后台「供应商管理」核对同步结果，再在「商品与定价」确认库存、价格和履约方式。安装成功不会自动开启采购、实际收款或下单。
- 在后台配置邮件服务，先测试收信。「API 管理 → 查看密钥」需要账户邮箱验证码。收款渠道需另行开通并配置，营业前核对支付回调、核款和退款流程。
- 个人实名需在下方配置目录的 `identity.json` 中启用 `enabled`，填写兼容服务的 `baseUrl` 和 `apikey`。企业认证由站方人工审核。QQ 登录另需在 `qq.json` 中启用 `enabled`，填写兼容网关的 `gateway`、`appid` 和 `appkey`。请使用可信的 HTTPS 接口，核对授权与回调地址。安装包不提供第三方账号、网关或凭据。

## 已有站点和开发者

### 升级到 v0.3.2

**从 v0.3.0 或 v0.3.1 升级**只更新网页和版本号，数据库、密钥文件和配置都不变。管理器会先启动新版，检查通过后再切换。手工部署的站点请把 `rustidc`、`public` 和 `management` 一起替换。

### 从 v0.2.1 或更早版本升级

数据库从 019 迁移到 024，只新增表和初始数据，不改动原有记录。管理器为 3.3.0 或更高版本，且从 v0.2.1 升级时，会先启动新版、检查通过后再切换。从更早的版本升级会短暂中断，请在低峰期操作。

- **新增密钥文件**　首次启动会在数据目录生成 `connections.key`，用来加密上游连接凭据。升级后请立即和 `developer.key` 一起备份
- **新增 `management` 目录**　运营后台的网页放在这里，由程序校验登录后提供。手工部署的站点更新时，请把压缩包里的 `rustidc`、`public` 和 `management` 一起替换，缺少任何一个都无法启动
- **后台地址**　登录入口不变，仍是 `/console/#/admin`，登录后进入 `/workspace/#/admin`。如果在 Nginx 里限制过后台路径，请把 `/workspace/` 也加进去
- **采购设置**　原先用 `procurement` 文件开启付费采购的站点，升级后还需要 `purchase_grant` 授权文件，否则采购保持关闭。新站请改用上面的运行参数

### 从 v0.1.0 升级

v0.1.0 的数据库版本为 010，使用管理器配置的 `RUSTIDC_DB_NAME` 等数据库环境变量时，新版首次启动会依次执行 [011 至 024 的迁移](../backend/migrations)。使用连接文件的手工站点请按[数据库迁移与启动](../README.md#数据库迁移与启动)单独执行迁移。从 0.2.0 或更早版本升级、回退时仍需重启，请预留维护时间。新旧版本都声明支持平滑更新时，两个进程会短时共用数据库和数据目录。

1. **先备份再更新。** 暂停业务写入，备份 MySQL 数据库、运行参数和站点持久目录，保留原程序包，确认备份可恢复。按原站类型选择下面一行，核对下载文件的 SHA-256。
2. **在原站更新。** 保留数据库、账号和域名，不重复快捷安装，不重新初始化管理员。不同 3.x 版本的入口位置可能不同。若原站没有「更新应用」，先核对管理器版本和站点类型，必要时备份后升级管理器。不要改用新站安装覆盖原站。
3. **恢复访问前检查。** 确认 `/health/ready` 正常，登录后台和用户控制台，抽查已有订单、实例、余额及原 API 调用。失败时先保持停写。回退程序不会撤销数据库变更，如需回到 v0.1.0，请一起恢复升级前的程序、010 数据库和对应配置，切勿直接让旧程序连接已经迁移过的库。

| 原站类型 | 在管理器中操作 | v0.3.2 文件 |
| --- | --- | --- |
| 快捷安装或管理器已识别的 RustIDC 应用 | 在原站选择「更新应用」 | [快捷包](https://github.com/touensan/RustIDC/releases/download/v0.3.2/rustidc-0.3.2-rustsite-linux-x86_64.zip) · [SHA-256](https://github.com/touensan/RustIDC/releases/download/v0.3.2/rustidc-0.3.2-rustsite-linux-x86_64.zip.sha256) |
| 手工创建的普通项目 | 发布新版 | [普通网站包](https://github.com/touensan/RustIDC/releases/download/v0.3.2/rustidc-linux-x86_64.zip) · [SHA256SUMS](https://github.com/touensan/RustIDC/releases/download/v0.3.2/SHA256SUMS) |

### 保管配置和密钥

管理器为两种站点自动设置持久目录 `DATA_DIR`（`/var/lib/<站点标识>`），无需额外设置。程序优先使用 `RUSTIDC_CONFIG`，其次使用 `DATA_DIR`，都未设置时使用 `/etc/rustidc`。自行部署时请为每个站点准备独立、受保护的目录，首次生成密钥时服务账号须能写入。不要放在网页目录或会被更新替换的程序目录里。

- **站长**需要保管两个主密钥文件，都在持久目录里，首次启动时自动生成，请立即备份到服务器以外的地方。
  - `developer.key` 保护客户的 API 密钥
  - `connections.key` 保护上游连接凭据，v0.3.0 起新增
- **迁移时**保留这两个原文件，使用服务账号可读的普通文件，权限设为 `0600`。不要放进网站包、代码库或工单。数据库已绑定主密钥后，文件丢失或不匹配会阻止服务启动。请恢复与数据库匹配的原文件再重启，不要自行生成替代文件。
- **调用方**可以继续使用旧密钥。旧版只存摘要，需要再次查看原文时，在「API 管理」主动轮换一次，并立即更新所有调用方。轮换使旧密钥立即失效。以后查看新密钥只需验证邮箱，无需再次轮换。
- **历史个人实名**未保存脱敏预览的记录无法补显姓名和证件号码。请按页面显示的认证状态判断结果。

### 开发者参考

可参考[本项目清单](../deploy/rustsite.json)和[快捷安装规范](https://github.com/touensan/baiyun-bt-rustsite/blob/main/QUICKSTART.md)。每个应用独立发布，管理器版本不随网站改变。

<details>
<summary>开发者手动配置参考。使用上面的安装向导或 Skill 可跳过</summary>

独立程序以自身目录为工作目录，页面和接口都由 Rust 提供。入口 `rustidc`，健康检查 `/health/ready`，端口由管理器分配。

- 压缩包里的 `public` 是公开网页，`management` 是运营后台。`management` 要和 `rustidc` 放在同一层，不要移到 Nginx 能直接访问的目录。
- `RUSTIDC_ORIGIN` 为网站 HTTPS 根地址，例如 `https://idc.example.com`。
- `RUSTIDC_DB_NAME`、`RUSTIDC_DB_USER`、`RUSTIDC_DB_PASSWORD` 使用同机专用空库、独立用户和密码。数据库名只用字母、数字和下划线，选 utf8mb4_general_ci。
- `RUSTIDC_ADMIN_EMAIL`、`RUSTIDC_ADMIN_PASSWORD` 仅用于空用户表首启。手工安装成功后移除这两项并重启，保留其他配置。它们不能重置老账号。

</details>

宝塔导航图是操作示意，插件截图使用 3.0.0 界面和示例数据。v0.1.0 已在隔离环境验证实际网站包、数据库、Nginx 与临时 HTTPS。宝塔写入和公网证书申请使用模拟接口，没有操作真实网站或交易。
