# Craftverse 多人服务端

在仓库根目录运行 `pnpm dev:server` 启动临时创造世界。默认种子 42，仅绑定 127.0.0.1，端口 0 由系统分配。按 Ctrl+C 结束，世界随进程销毁。另一个终端运行 `pnpm dev`，打开 http://localhost:5173 并选择角色，在「多人游戏」中粘贴开发服打印的完整地址，点击「检测连接」。每次启动都会更换临时证书，地址末尾的 SHA-256 指纹也会改变。仅使用自己启动的进程打印的地址。

默认只接受来源 `http://localhost:5173`。页面使用其他端口、127.0.0.1 或 HTTPS 时，启动服务前设置 `CV_ORIGIN` 为准确来源（含端口，不带路径）。客户端只允许本机顶层页面连接。测试命令 `pnpm test:multiplayer` 需要 OpenSSL、Playwright 的完整 Chrome for Testing 及本机 Edge。它从临时 HTTPS 页面检测错误指纹、可靠流和不可靠数据报。

使用 `CV_GAME_CONFIG=tests/fixtures/games.json pnpm dev:server coast 0 42` 运行独立根包，换成 `bay` 可加载官方游戏和附加包。配置格式见[根包草案](../mod_sdk/game.md)。启动器与客户端共用受信目录读取和摘要计算，Rust 进程通过 `--serve [端口] [种子]` 从标准输入读取一份由本地操作者提供的配置（最多 16 MiB）。无效依赖或不支持创造模式时拒绝启动。

- **联机原型**　先提供仅供开发与测试的最小权威进程，让两台浏览器通过 WebTransport 进入同一世界、协作建造和断线重连。
- **独立发布**　再完善世界持久化、身份与权限、扩展运行、运维、备份、升级和发行包。

独立服将按世界锁定的包和配置运行。官方与第三方内容共用注册、授权、执行和存档路径。服主可以选择不同的玩法组合，服务端不按官方包名放宽权限。见[架构分工](../docs/architecture.md)。

服务端与[游戏客户端](../game/README.md)共享[引擎](../game/engine/README.md)的模拟规则和网络契约。客户端提交意图，服务端校验并广播结果。服务端必须能在没有浏览器、图形设备或 Vue 的环境中运行。

客户端静态网站和多人服务端分别部署，单机和玩家开房均无需启动独立游戏服。玩家开房时由房主浏览器承担权威模拟与存档，信令和中继只辅助连接。独立服使用原生 Rust 进程，存档写入服主配置的持久化目录，所有玩家退出后仍可运行。

## 计划中的网络接口

独立服采用 WebTransport over HTTP/3（QUIC over UDP）。方块编辑、背包交易等操作走可靠流，区块数据使用独立可靠流，位置与朝向快照使用不可靠数据报。好友房间使用 WebRTC DataChannel。

公网部署需要受信任的 HTTPS 证书、可达的 UDP 端口和允许的网页来源。若使用代理，需透传 UDP 或完整支持 WebTransport 流与数据报。连接失败时允许重试，不回退到 WSS。

## 命令行语言

[简体中文](localization/zh-CN.json)和[美式英语](localization/en-US.json)随二进制文件一起编译。进程按 `CV_LANG`、`LC_ALL`、`LC_MESSAGES`、`LANG` 的顺序读取第一个非空值，未设置或不支持时使用简体中文。例如 `CV_LANG=en-US cargo run -p craftverse-server -- --version` 使用英文提示。打包检查使用的 `--probe` 在最后一行保留固定的 `created` 或 `restored` 标记。

## 加入前的兼容性检查

开发服和浏览器各自通过共享会话解析本地受信配置。可靠流先比对协议版本、根包与已解析包锁的摘要，再比对完整方块状态和运行时编号的有序映射摘要。包锁相同但状态槽编号不同也会拒绝。握手不传递目录、可执行代码、存档或种子。检测成功仅表示双方声明的配置兼容，不能授予角色权限。

验证独立包时，客户端用 `CV_GAME_CONFIG=tests/fixtures/games.json pnpm dev` 启动并访问 `/?profile=coast`。与开发服选择相同配置即可通过。改用默认客户端测试缺包，或将 `?profile=reverse` 连到 `bay` 测试映射不一致。
