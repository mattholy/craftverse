# Craftverse 多人服务端

在仓库根目录运行 `pnpm dev:server` 启动临时创造世界。默认种子 42，仅绑定 127.0.0.1，端口 0 由系统分配。按 Ctrl+C 结束，世界随进程销毁。另一个终端运行 `pnpm dev`，打开 http://localhost:5173 并选择角色，在「多人游戏」中粘贴开发服打印的完整地址，点击「检测连接」。每次启动都会更换临时证书，地址末尾的 SHA-256 指纹也会改变。仅使用自己启动的进程打印的地址。

默认只接受来源 `http://localhost:5173`。客户端只允许本机顶层页面连接。允许多个入口时，启动服务前用逗号列出每个可信来源，例如 `CV_ORIGIN=http://localhost:5173,http://127.0.0.1:5173 pnpm dev:server`。每项都须明确指定 HTTP 或 HTTPS、`localhost` 或 `127.0.0.1` 以及端口，不能包含路径或通配符。任一项无效都会拒绝启动。

不同入口的浏览器存储彼此隔离。先从原入口的「角色管理」导出加密的 `.cvidentity` 文件，再在可信的新入口本地导入。切勿把文件或口令发给服主。连接同一世界时，宿主验证角色的完整游戏公钥和签名，恢复背包和位置。改名不改变进度，同名的其他角色也无法继承。原连接尚未退出时，需显式选择换端。好友房间还要求两处入口共用同一信令服务并由房主放行。

测试命令 `pnpm test:multiplayer` 需要 OpenSSL、Playwright 的完整 Chrome for Testing 及本机 Edge。它从临时 HTTPS 页面检测错误指纹、可靠流和不可靠数据报，并验证未授权的来源无法接入、两个授权入口可通过同一角色续玩。

使用 `CV_GAME_CONFIG=tests/fixtures/games.json pnpm dev:server coast 0 42` 运行独立根包，换成 `bay` 可加载官方游戏和附加包。配置格式见[根包草案](../mod_sdk/game.md)。启动器与客户端共用受信目录读取和摘要计算，Rust 进程通过 `--serve [端口] [种子]` 从标准输入读取一份由本地操作者提供的配置或配置库（单套最多 16 MiB，整个库最多 64 MiB）。无效依赖或不支持创造模式时拒绝启动。

## 服主管理面板

游戏服和面板随同一个 Rust 进程启动。使用 `pnpm dev:server [配置名] [游戏端口] [种子]`，或在仓库根目录运行 [Docker Compose](../compose.yaml)。直接编译原生服务端前先运行 `pnpm build:panel`，再运行 `cargo build --locked --release -p craftverse-server`。面板由 [Vue、Naive UI 和独立语言包](panel/localization/) 构建，编译时嵌入二进制。运行时无需 Node、浏览器或 GPU。

1. 打开控制台打印的面板地址，默认是 `http://127.0.0.1:8081/`。使用首次启动生成的随机临时密码登录。完成改密前仅能查看登录状态、退出和设置密码。临时会话有效期 15 分钟，若改密前进程退出，下次启动会生成新的临时密码。
2. 设置与原密码不同的 12 至 128 位新密码。正式会话有效期 8 小时，改密会注销旧会话并撤销 MCP 令牌。密码仅保存 Argon2id 散列。限制日志与数据卷访问，不要发送含临时密码的日志。
3. 概览显示世界、在线人数、TPS、运行时间和近期管理记录。可立即保存、导出 `.cvworld` 分享副本或重启游戏。重启保存并重新载入当前世界，断开所有玩家，保留管理会话和游戏监听地址。临时世界只在进程中保留，退出前请导出。分享副本可在拥有配套玩法包的客户端导入，不含玩家记录、凭据、管理文件或模组本体。完整备份需停服后保留整个数据卷。
4. 成员按已验证的完整公钥区分，同名和改名不改变权限。踢出允许再加入，拉黑立即断开并在解封前拒绝加入。可在线修改 `server:permission:chat` 和 `server:permission:build`。成员、封禁和权限对同一管理目录下的所有玩法配置生效。
5. 「聊天与命令」保留本次游戏进程最近 100 条消息。公告以服务器消息广播。支持 `/list`、`/save`、`/say 消息`、`/kick 完整ID`、`/ban 完整ID` 和 `/unban 完整ID`。请从成员页复制完整 ID。仅接受这些管理命令，未接入通用玩法命令或系统 Shell。

| 变量                                       | 默认值和用途                                                                                                                            |
| ------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------- |
| `CV_BIND`（游戏）、`CV_PANEL_BIND`（面板） | 各自独立设置，原生默认为 `127.0.0.1`。容器内为 `0.0.0.0`，Compose 只向宿主机回环地址发布端口。                                          |
| `CV_PANEL_PORT`                            | HTTP 监听端口为 `8081`，填 `0` 自动分配。与游戏 UDP 端口独立。                                                                          |
| `CV_PANEL_URL`                             | 服主浏览器看到的外部地址。默认直接访问本机，反向代理场景见下文。                                                                        |
| `CV_ORIGIN`                                | 允许加入游戏的本机网页来源，多个来源以逗号分隔，默认 `http://localhost:5173`。与面板地址分开设置。                                      |
| `CV_WORLD_DIR`                             | 不设置时使用临时世界。容器内为 `/data`。                                                                                                |
| `CV_ADMIN_DIR`                             | 默认在世界目录的 `.cv-admin` 内，使用临时世界时在进程工作目录下。自定义目录应置于网站目录和版本控制之外，在 Unix 下仅允许服务账号访问。 |

独立服首次启动时生成自己的 OpenPGP 密钥对，内部管理员不加入游戏、不占用玩家名额，也不出现在成员和聊天列表。私钥 `admin.asc` 供无人值守运行，未加口令，须保护数据卷和备份。管理目录还保存公钥、凭据、成员、配置和最近 200 条管理记录。重启时校验记录签名，验证失败时拒绝启动。不要只删除或替换其中一部分文件。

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
    client_max_body_size 16k;
}
```

`proxy_pass` 后不要加斜杠，以保留完整路径。若代理也在 Compose 网络里，可改用 `http://server:8081`。请勿将后端 HTTP 端口直接发布到公网。程序按配置校验 Host 与浏览器 Origin，忽略客户端提供的 Forwarded 和 X-Forwarded-\*。外部 HTTPS 地址启用 Secure、HttpOnly、SameSite=Strict 会话 Cookie，作用域限定到该前缀的 API。网页、静态资源、API 和 MCP 共用前缀。出现 403 时核对协议、外部主机名和端口，出现 404 时核对路径前缀。游戏 WebTransport 仍单独使用 UDP。

### Agent 与 MCP

在「安全与接入」生成令牌，复制面板显示的完整 MCP 地址和只显示一次的令牌。客户端选择 [Streamable HTTP](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)，以 `Authorization: Bearer <令牌>` 请求 `/mcp`，上述代理示例对应 `https://admin.example.org/ops/cv/mcp`。使用客户端的秘密存储功能。令牌授予管理权限，请仅交给可信 Agent，将玩家昵称和聊天内容视为不可信输入。重新生成、撤销或改密会使旧令牌失效。

支持无状态 JSON-RPC 初始化和工具发现。工具包括 `status`、`member`、`chat`、`command`、`save`、`restart`、`export`、`profile` 和 `resource`。导出以嵌入资源返回世界包。MCP 不能修改登录密码、签发令牌或读取服务器密钥。

### 模组与资源包

面板列出服主预先提供的受信配置、包版本和摘要。使用 `CV_GAME_CONFIG=tests/fixtures/games.json pnpm dev:server` 验证 `bay` 附加包和 `coast` 独立根包。切换时校验配置、保存原世界并断开玩家，各配置各用一份世界。持久世界的初始配置保存在世界目录，其他配置保存在其 `profiles/` 子目录。未指定启动配置名时沿用上次选择。切换回原配置即可继续原世界，客户端也需使用匹配的配置。

启动器默认读取 [resources.json](resources.json)，可通过 `CV_RESOURCE_CONFIG` 指定本地 JSON 文件。每项用唯一的 `命名空间:resource:名称`、版本和方块 ID 到 RGB 字节数组的映射定义。仅显示适用于当前玩法的资源包。可在线开关，按文件顺序叠加，后者覆盖前者。当前影响联机视图的方块配色，未开放任意文件上传、执行外部代码或向玩家安装材质。

容器默认内置基础玩法和示例配色。要向容器提供其他受信配置，在源码根目录生成配置快照，再给 `server` 服务的 `volumes` 追加 `./library.json:/opt/craftverse/library.json:ro`，重建容器。只挂载服主审核过的文件。

```bash
CV_GAME_CONFIG=tests/fixtures/games.json node --input-type=module -e \
  "import {serverLibrary} from './scripts/server-library.mjs'; process.stdout.write(serverLibrary())" > library.json
```

可用 `pnpm test:panel` 在临时目录复验首次改密、包切换、导出、重启、MCP 和 HTTPS 子路径。该测试需要 OpenSSL 和 Playwright Chromium。双浏览器成员与权限测试见 `pnpm test:multiplayer`。

## 角色和存档

在两个浏览器分别选择角色，填写各自的本地口令并加入开发服。浏览器用当前角色签署绑定本次服务器证书、世界、连接和随机数的加入请求。验证身份时服务端接收公钥、昵称与签名。其他客户端收到昵称和本次连接编号。同名的两个角色可同时在线，同一个角色再次登录需要显式确认换端。签名验证成功后，新会话替代旧会话，旧端无法继续提交操作。

受理上限为 16 条并发连接，含握手中的请求。离开服务器、返回菜单或断开连接会移除对应的在线记录。默认允许移动、查看和聊天。仅在本机受信测试时使用 `CV_ROLE=builder pnpm dev:server` 为新加入的玩家默认授予建造、转交物品和旅行权限。已记录的权限优先。多人命令由共享 Rust 会话校验。每个世界目前最多保留 64 个联机角色。

使用 `CV_WORLD_DIR=./dist/local-world pnpm dev:server` 可将临时运行改为持久运行。选择空的专用目录，不要指向浏览器存档或网站发布目录。进程持有独占锁。存档包含包锁、生成配置、区域、模拟和玩家记录。可靠操作在写入同一份检查点后答复，离开时再保存当前位置。异常终止后尚未保存的位置可能回退。重启时使用相同的配置和种子，再复制新的连接地址。已有存档与配置不匹配时启动失败。

近景只下发与视点连通的空气周围的方块颜色。可以用 `CV_MASK` 指定以逗号分隔的已注册方块 ID，将其颜色替换为统一灰色，瞄准可触及的表面后再显示。默认关闭附加遮蔽。远景仅发送粗略的地表高度和颜色。该开发版适合本机验证，不能用来承诺公网反作弊强度。

## 后续计划

- **独立发布**　再完善世界持久化、身份与权限、扩展运行、运维、备份、升级和发行包。

独立服将按世界锁定的包和配置运行。官方与第三方内容共用注册、授权、执行和存档路径。服主可以选择不同的玩法组合，服务端不按官方包名放宽权限。见[架构分工](../docs/architecture.md)。

服务端与[游戏客户端](../game/README.md)共享[引擎](../game/engine/README.md)的模拟规则和网络契约。客户端提交意图，服务端校验并广播结果。服务端必须能在没有浏览器或图形设备的环境中运行。

客户端静态网站和多人服务端分别部署，单机和玩家开房均无需启动独立游戏服。玩家开房时由房主浏览器承担权威模拟与存档，信令和中继只辅助连接。独立服使用原生 Rust 进程，存档写入服主配置的持久化目录，所有玩家退出后仍可运行。

## 网络接口

独立服采用 WebTransport over HTTP/3（QUIC over UDP）。方块编辑、背包交易等操作走可靠流，区块数据使用独立可靠流，位置与朝向快照使用不可靠数据报。好友房间使用 WebRTC DataChannel。控制通道可靠有序，区块通道独立分片并限制排队，快照通道无序且不重传。每个参与者只有一份最新移动输入。宿主按 20 Hz 发布状态，按 60 Hz 步长模拟，迟到的快照不会覆盖新状态。攻击仅接受宿主在最近四个发布间隔内实际命中的实体，重新检查实例、距离和冷却。

本机好友房间依赖 Vite 开发或预览进程提供的临时信令。五分钟邀请码、房主管理凭证与单次请求凭证分开。页面只交换会话描述，角色验证与游戏数据走 WebRTC。需要验证中继时，在启动开发站点或执行 `pnpm test:multiplayer` 前，提供 `CV_TURN_URL`、`CV_TURN_USER` 和 `CV_TURN_PASSWORD`，再设 `CV_RELAY=1`。仅使用临时测试凭据，同源浏览器可以读取这些值。勿在静态产物中写入凭据。没有中继时，强制中继会失败。

公网部署需要受信任的 HTTPS 证书、可达的 UDP 端口和允许的网页来源。若使用代理，需透传 UDP 或完整支持 WebTransport 流与数据报。连接失败时允许重试，不回退到 WSS。

## 命令行语言

[简体中文](localization/zh-CN.json)和[美式英语](localization/en-US.json)随二进制文件一起编译。进程按 `CV_LANG`、`LC_ALL`、`LC_MESSAGES`、`LANG` 的顺序读取第一个非空值，未设置或不支持时使用简体中文。例如 `CV_LANG=en-US cargo run -p craftverse-server -- --version` 使用英文提示。打包检查使用的 `--probe` 在最后一行保留固定的 `created` 或 `restored` 标记。

## 加入前的兼容性检查

开发服和浏览器各自通过共享会话解析本地受信配置。可靠流先比对协议版本、根包与已解析包锁的摘要，再比对完整方块状态和运行时编号的有序映射摘要。包锁相同但状态槽编号不同也会拒绝。握手不传递目录、可执行代码、存档或种子。检测成功仅表示双方声明的配置兼容，不能授予角色权限。

验证独立包时，客户端用 `CV_GAME_CONFIG=tests/fixtures/games.json pnpm dev` 启动并访问 `/?profile=coast`。与开发服选择相同配置即可通过。改用默认客户端测试缺包，或将 `?profile=reverse` 连到 `bay` 测试映射不一致。
