# Craftverse 多人服务端

在仓库根目录运行 `pnpm dev:server`，打开[服主管理面板](http://127.0.0.1:8081/)。**每次启动进程时都没有活跃世界**，已有世界保留在磁盘上。在「世界管理」创建或导入后，点击「启动」。默认只绑定 `127.0.0.1`，游戏端口 0 表示由系统分配。

另一个终端运行 `pnpm dev`，打开 http://localhost:5173 并选择角色。在「多人游戏」中粘贴开发服打印的完整地址，检测连接并加入。未启动世界时可留在等待界面或返回主菜单。进程重启后临时证书会更换，需重新复制带 SHA-256 指纹的地址。仅使用自己启动的进程打印的地址。

默认只接受来源 `http://localhost:5173`。客户端只允许本机顶层页面连接。允许多个入口时，启动服务前用逗号列出每个可信来源，例如 `CV_ORIGIN=http://localhost:5173,http://127.0.0.1:5173 pnpm dev:server`。每项都须明确指定 HTTP 或 HTTPS、`localhost` 或 `127.0.0.1` 以及端口，不能包含路径或通配符。任一项无效都会拒绝启动。

不同入口的浏览器存储彼此隔离。先从原入口的「角色管理」导出加密的 `.cvidentity` 文件，再在可信的新入口本地导入。切勿把文件或口令发给服主。连接同一世界时，宿主验证角色的完整游戏公钥和签名，恢复背包和位置。改名不改变进度，同名的其他角色也无法继承。原连接尚未退出时，需显式选择换端。好友房间还要求两处入口共用同一信令服务并由房主放行。

测试命令 `pnpm test:multiplayer` 需要 OpenSSL、Playwright 的完整 Chrome for Testing 及本机 Edge。它从临时 HTTPS 页面检测错误指纹、可靠流和不可靠数据报，并验证未授权的来源无法接入、两个授权入口可通过同一角色续玩。

使用 `CV_GAME_CONFIG=tests/fixtures/games.json pnpm dev:server coast 0 42` 将建档表单的默认配置设为独立玩法 `coast`，默认种子设为 42。换成 `bay` 可测试官方玩法加附加包。配置格式见[根包草案](../mod_sdk/game.md)。启动器与客户端共用受信目录读取和摘要计算。Rust 进程通过 `--serve [端口] [种子]` 从标准输入读取配置或配置库，单套最多 16 MiB，整个库最多 64 MiB。

## 服主管理面板

游戏服和面板随同一个 Rust 进程启动。使用 `pnpm dev:server [配置名] [游戏端口] [种子]`，或在仓库根目录运行 [Docker Compose](../compose.yaml)。直接编译原生服务端前先运行 `pnpm build:panel`，再运行 `cargo build --locked --release -p craftverse-server`。面板由 [Vue、Naive UI 和独立语言包](panel/localization/) 构建，编译时嵌入二进制。运行时无需 Node、浏览器或 GPU。

1. 打开控制台打印的面板地址，默认是 `http://127.0.0.1:8081/`。使用首次启动生成的随机临时密码登录。完成改密前仅能查看登录状态、退出和设置密码。临时会话有效期 15 分钟，若改密前进程退出，下次启动会生成新的临时密码。
2. 设置与原密码不同的 8 至 128 位新密码。正式会话有效期 8 小时，改密会注销旧会话并撤销 MCP 令牌。密码仅保存 Argon2id 散列。限制日志与数据卷访问，不要发送含临时密码的日志。
3. 在「世界管理」创建或导入世界。名称不能重复，最多 48 个字符。新建时填入 0 至 18446744073709551615 的整数种子或随机生成，选择创造或生存、玩法配置、附加模组和材质包。每个世界占用一个固定槽位，最多 5 个。创建和导入均不会改变当前运行状态。
4. 点击「启动」或「切换」。服务器先检查目标世界及其依赖，成功后保存并停止旧世界，同一时间只运行一个世界。切换或重启当前世界时，在线玩家进入等待界面，随后自动验证身份、校验包并进入目标世界。若只点击「停止」，玩家会收到暂时没有世界的提示，可等待或返回主菜单。服务器概览可查看在线人数、TPS、世界运行时间和近期管理记录。
5. 各世界独立保存进度、位置、背包、成员、封禁、权限、聊天和配色。成员按完整游戏公钥区分。踢出后允许再加入，拉黑后立即断开并在解封前拒绝加入。可在线修改 `server:permission:chat` 和 `server:permission:build`。
6. 「聊天与命令」打开时加载当前世界最近 100 条聊天及公告、服务器最近 300 条控制台事件。两类记录都能跨进程重启保留，支持合并查看或分别筛选。控制台收录启动、加入、离开、切换、保存、安装、命令和失败等事件，排除临时密码、令牌和请求正文。可以发送公告或执行 `/list`、`/save`、`/say 消息`、`/kick 完整ID`、`/ban 完整ID`、`/unban 完整ID`。从成员页复制完整 ID。没有系统 Shell 权限。

### 世界导入、导出和删除

- 运行中和已停止的世界都能导出为 `.cvworld` 分享副本，保留公开世界内容，排除玩家记录、管理数据、凭据和模组本体。
- 导入接受当前格式的 `CVWORLD/1` 文件，文件上限 64 MiB，单条记录上限 16 MiB。先安装匹配的玩法包，再按存档依赖选择配置和附加模组。服务端读取种子和游戏模式，校验包锁、生成配置、摘要和区域数据。分享包和迁移包均以新世界导入，不继承原玩家身份、背包和权限。依赖不符或文件损坏时导入失败，不占用槽位。
- 删除前先停止该世界并确认。删除会移除该槽位的存档、成员和聊天，其他世界与服务器包库保留。需要保留玩家进度时，请先完整备份。

### 数据目录与恢复

| 变量                                       | 默认值和用途                                                                                       |
| ------------------------------------------ | -------------------------------------------------------------------------------------------------- |
| `CV_BIND`（游戏）、`CV_PANEL_BIND`（面板） | 各自独立设置，原生默认为 `127.0.0.1`。容器内为 `0.0.0.0`，Compose 只向宿主机回环地址发布端口。     |
| `CV_PANEL_PORT`                            | HTTP 监听端口为 `8081`，填 `0` 自动分配。与游戏 UDP 端口独立。                                     |
| `CV_PANEL_URL`                             | 服主浏览器看到的外部地址。默认直接访问本机，反向代理场景见下文。                                   |
| `CV_ORIGIN`                                | 允许加入游戏的本机网页来源，多个来源以逗号分隔，默认 `http://localhost:5173`。与面板地址分开设置。 |
| `CV_WORLD_DIR`                             | 服务器数据根目录。原生默认 `~/.local/share/craftverse/server`，容器内为 `/data`。                  |
| `CV_ADMIN_DIR`                             | 默认使用数据目录下的 `.cv-admin`。自定义目录应位于网站和版本控制之外，Unix 下仅允许服务账号访问。  |

服务端直接读写文件，不需要 SQLite 或独立数据库。一个进程独占一个数据目录。[Compose 示例](../compose.yaml) 只需挂载命名卷 `worlds:/data`，无需为每个世界再挂卷。

```text
/data/
  .cv-admin/             管理密钥、密码散列、MCP 令牌记录和签名审计
  console.json           最近 300 条服务器事件
  packs/                 面板安装的包，按内容摘要存放
  server.lock            进程锁
  worlds/<世界 ID>/
    slot.json            槽位、名称、种子、模式和选用的包
    world.json           包锁、生成配置、区域、模拟和角色进度
    members.json         该世界的成员、权限和封禁
    chat.json            该世界最近 100 条聊天和公告
    session.lock         世界写入锁
```

可靠操作在写入检查点后答复。服务器每 60 秒自动保存活跃世界，也会在玩家离开、切换、停止和正常退出时保存。按 Ctrl+C 或使用 `docker compose stop server` 正常停服。异常终止可能使尚未保存的位置回退。

**完整备份**时先停服，复制整个数据目录，包含隐藏目录和文件权限。另设 `CV_ADMIN_DIR` 时也要复制该目录。若使用自定义启动配置，另存对应的配置快照和程序版本。恢复时停服，将完整备份还原到空目录或空卷，确保服务账号有读写权限（容器 UID/GID 为 10001），保持相同的启动配置，再启动进程并从面板选择世界。不要在保留存档时运行 `docker compose down -v`。旧开发版的单世界和 `profiles/` 目录不会自动转换成槽位，升级前请备份原目录并从原版本导出可兼容的分享副本。

独立服首次启动时生成自己的 OpenPGP 密钥对，内部管理员不加入游戏、不占用玩家名额。私钥 `admin.asc` 供无人值守运行，未加口令，须保护数据卷和备份。最近 200 条管理记录带有签名，重启时校验失败会拒绝启动。不要只删除或替换其中一部分文件。

### 面板实时更新

登录并完成首次改密后，每个面板标签页用同源 EventSource 连接 `GET ./api/events`。首次连接、断线重连及成员、聊天或管理状态变化时，服务器通过 `status` 事件发送当前快照。空闲时每秒发送一次仅含 TPS 和运行时间的 `metrics` 事件。慢连接会合并中间变化，重连时以最新快照为准。管理操作仍通过 HTTP POST 提交。

每次推送前重新检查管理会话。退出、改密或会话过期后，旧连接收到 `expired` 事件并关闭。连接中断时面板会提示并自动重连，也可以点击「重新连接」。反向代理需要支持流式响应并保留 Origin 和 Sec-Fetch-Site 请求头。

### 反向代理

例如由宿主机的 Nginx 终止 TLS，在 Compose 同级的 `.env` 中写入 `CV_PANEL_URL=https://admin.example.org/ops/cv/`，再运行 `docker compose up -d server`。在该域名已配置证书的 HTTPS 虚拟主机中增加以下配置。若对外使用非标准端口，请在 URL 中写明端口。建议使用专属管理域名并限制来源网络。

```nginx
location = /ops/cv {
    return 308 /ops/cv/;
}
location /ops/cv/ {
    proxy_pass http://127.0.0.1:8081;
    proxy_set_header Host $http_host;
    proxy_set_header Origin $http_origin;
    proxy_set_header Authorization $http_authorization;
    proxy_set_header Cookie $http_cookie;
    proxy_buffering off;
    proxy_read_timeout 120s;
    proxy_cache off;
    # 64 MiB 世界文件经 Base64 编码后还需容纳 JSON 请求头部
    client_max_body_size 86m;
}
```

`proxy_pass` 后不要加斜杠，以保留完整路径。若代理也在 Compose 网络里，可改用 `http://server:8081`。请勿将后端 HTTP 端口直接发布到公网。程序按配置校验 Host 与浏览器 Origin，忽略客户端提供的 Forwarded 和 X-Forwarded-\*。外部 HTTPS 地址启用 Secure、HttpOnly、SameSite=Strict 会话 Cookie，作用域限定到该前缀的 API。网页、静态资源、API 和 MCP 共用前缀。出现 403 时核对协议、外部主机名和端口，出现 404 时核对路径前缀。游戏 WebTransport 仍单独使用 UDP。

### Agent 与 MCP

在「安全与接入」生成令牌，复制面板显示的完整 MCP 地址和只显示一次的令牌。客户端选择 [Streamable HTTP](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)，以 `Authorization: Bearer <令牌>` 请求 `/mcp`，上述代理示例对应 `https://admin.example.org/ops/cv/mcp`。使用客户端的秘密存储功能。令牌授予管理权限，请仅交给可信 Agent，将玩家昵称和聊天内容视为不可信输入。重新生成、撤销或改密会使旧令牌失效。

支持无状态 JSON-RPC 初始化和工具发现。工具包括 `status`、`member`、`chat`、`command`、`save`、`restart`、`export`、`profile` 和 `resource`。`profile` 接收 `status.worlds` 中的世界 ID，用于启动或切换到已有世界。导出以嵌入资源返回世界包。MCP 不能修改登录密码、签发令牌或读取服务器密钥。

### 模组与资源包

进入「模组与资源包」安装经过审核、允许向玩家分发的包。安装后在「世界管理」创建或导入时选择。已有世界仍使用建档时的玩法组合，材质包可在线开关。来源与目录结构见[SDK 包格式](../mod_sdk/game.md)。

- **本地安装**可选择含 `manifest.json` 的包目录或单个 JSON 文件。可试用 [bay 附加包](../mod_sdk/examples/bay/manifest.json) 搭配 `default`，也可安装 [salt-coast 独立根包](../mod_sdk/examples/salt-coast/manifest.json) 并选择 `mod-coast`。
- **GitHub 安装**支持公开仓库、子目录、单个 JSON 文件和 Release 的 JSON 附件。由服主浏览器读取，遇到跨域、限流或私有仓库时可下载到本地安装。不解压 ZIP，不执行外部脚本。每包最多 2048 个文件、8 MiB，已安装包库最多 64 个包、64 MiB，同一 ID 只保留一份。
- **联机材质包**目前支持方块 RGB 配色，可参考 [resources.json](resources.json) 的单个对象。启动器还可通过 `CV_RESOURCE_CONFIG` 指定配色列表文件。资源 ID 使用唯一的 `命名空间:resource:名称`。按选用顺序叠加，后者覆盖前者。仅使用当前玩法已注册的方块 ID。暂不支持 PNG 贴图包。

容器默认内置基础玩法和示例配色。要向容器提供其他受信配置，在源码根目录生成配置快照，再给 `server` 服务的 `volumes` 追加 `./library.json:/opt/craftverse/library.json:ro`，重建容器。只挂载服主审核过的文件。

```bash
CV_GAME_CONFIG=tests/fixtures/games.json node --input-type=module -e \
  "import {serverLibrary} from './scripts/server-library.mjs'; process.stdout.write(serverLibrary())" > library.json
```

可用 `pnpm test:panel` 在临时目录复验首次改密、包切换、导出、重启、MCP 和 HTTPS 子路径。该测试需要 OpenSSL 和 Playwright Chromium。双浏览器成员与权限测试见 `pnpm test:multiplayer`。

## 角色和存档

在两个浏览器分别选择角色，填写各自的本地口令并加入开发服。浏览器用当前角色签署绑定本次服务器证书、世界、连接和随机数的加入请求。验证身份时服务端接收公钥、昵称与签名。其他客户端收到昵称和本次连接编号。同名的两个角色可同时在线，同一个角色再次登录需要显式确认换端。签名验证成功后，新会话替代旧会话，旧端无法继续提交操作。

受理上限为 16 条并发连接，含握手中和等待世界的连接。离开服务器、返回菜单或断开连接会移除对应的在线记录。默认允许移动、查看和聊天。仅在本机受信测试时使用 `CV_ROLE=builder pnpm dev:server` 为新加入的玩家默认授予建造、转交物品和旅行权限。已记录的权限优先。多人命令由共享 Rust 会话校验。每个世界目前最多保留 64 个联机角色。

更换存储位置时可使用 `CV_WORLD_DIR=/path/to/server-data pnpm dev:server`。请选择专用目录，不要指向浏览器存档或网站发布目录。参见[数据目录与恢复](#数据目录与恢复)。

近景只下发与视点连通的空气周围的方块颜色。可以用 `CV_MASK` 指定以逗号分隔的已注册方块 ID，将其颜色替换为统一灰色，瞄准可触及的表面后再显示。默认关闭附加遮蔽。远景仅发送粗略的地表高度和颜色。该开发版适合本机验证，不能用来承诺公网反作弊强度。

## 后续计划

- **独立发布**　继续完善运维、备份、升级和发行包。

独立服按世界锁定的包和配置运行。官方与第三方内容共用注册、授权、执行和存档路径。服主可以选择不同的玩法组合，服务端不按官方包名放宽权限。见[架构分工](../docs/architecture.md)。

服务端与[游戏客户端](../game/README.md)共享[引擎](../game/engine/README.md)的模拟规则和网络契约。客户端提交意图，服务端校验并广播结果。服务端必须能在没有浏览器或图形设备的环境中运行。

客户端静态网站和多人服务端分别部署，单机和玩家开房均无需启动独立游戏服。玩家开房时由房主浏览器承担权威模拟与存档，信令和中继只辅助连接。独立服使用原生 Rust 进程，存档写入服主配置的持久化目录，所有玩家退出后仍可运行。

## 网络接口

独立服采用 WebTransport over HTTP/3（QUIC over UDP）。方块编辑、背包交易等操作走可靠流，区块数据使用独立可靠流，位置与朝向快照使用不可靠数据报。好友房间使用 WebRTC DataChannel。控制通道可靠有序，区块通道独立分片并限制排队，快照通道无序且不重传。每个参与者只有一份最新移动输入。宿主按 20 Hz 发布状态，按 60 Hz 步长模拟，迟到的快照不会覆盖新状态。攻击仅接受宿主在最近四个发布间隔内实际命中的实体，重新检查实例、距离和冷却。

本机好友房间依赖 Vite 开发或预览进程提供的临时信令。五分钟邀请码、房主管理凭证与单次请求凭证分开。页面只交换会话描述，角色验证与游戏数据走 WebRTC。需要验证中继时，在启动开发站点或执行 `pnpm test:multiplayer` 前，提供 `CV_TURN_URL`、`CV_TURN_USER` 和 `CV_TURN_PASSWORD`，再设 `CV_RELAY=1`。仅使用临时测试凭据，同源浏览器可以读取这些值。勿在静态产物中写入凭据。没有中继时，强制中继会失败。

公网部署需要受信任的 HTTPS 证书、可达的 UDP 端口和允许的网页来源。若使用代理，需透传 UDP 或完整支持 WebTransport 流与数据报。连接失败时允许重试，不回退到 WSS。

## 命令行语言

[简体中文](localization/zh-CN.json)和[美式英语](localization/en-US.json)随二进制文件一起编译。进程按 `CV_LANG`、`LC_ALL`、`LC_MESSAGES`、`LANG` 的顺序读取第一个非空值，未设置或不支持时使用简体中文。例如 `CV_LANG=en-US cargo run -p craftverse-server -- --version` 使用英文提示。打包检查使用的 `--probe` 在最后一行保留固定的 `created` 或 `restored` 标记。

## 加入前的兼容性检查

开发服和浏览器各自通过共享会话解析本地受信配置。可靠流先比对协议版本、根包与已解析包锁的摘要，再比对完整方块状态和运行时编号的有序映射摘要。包锁相同但状态槽编号不同也会拒绝。如果缺少由服主在面板安装的公开数据模组，客户端可为本次会话获取其 JSON，在本地复核摘要并用同一引擎重算映射。不会安装到本地包库或运行远端脚本。服务端不会分发启动器的私有配置包。检测成功仅表示双方声明的配置兼容，不能授予角色权限。

验证独立包时，客户端用 `CV_GAME_CONFIG=tests/fixtures/games.json pnpm dev` 启动并访问 `/?profile=coast`。与开发服选择相同配置即可通过。改用默认客户端测试缺包，或将 `?profile=reverse` 连到 `bay` 测试映射不一致。
