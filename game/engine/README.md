# Craftverse Engine

`craftverse-engine` 通过 `SceneStore` 加载场景，通过 `Renderer` 传递只读快照，由 `Host` 管理运行期间的回调与任务。浏览器 ABI 位于 `src/browser.rs`。独立的 `craftverse-simulation` 使用 `no_std`，当前只实现用于回放测试的环形轨道场景。

后续按以下边界扩展。

- **模拟核心**管理区块、实体、碰撞和固定时间步。支持无窗口、无 GPU 的服务器与测试环境。
- **渲染器**使用 wgpu，消费世界变化记录，管理网格、材质和光影。渲染设置不影响模拟结果。
- **宿主接口**校验扩展声明，注册内容并控制 WASM 权限。具体方块和配方由游戏内容提供。
- **平台适配**通过接口接入存档和任务调度，让模拟核心独立于浏览器文件 API 和 Vue。

引擎负责加载与执行，仓库根目录的 [mod_sdk](../../mod_sdk/README.md) 提供公开契约与示例。验证双方兼容性时，优先用同一份示例作为加载测试输入。

## 无窗口回放

在仓库根目录运行 `cargo run --locked -q -p craftverse-headless -- --ticks 100`，标准输出为一行 JSON。

```json
{ "scene": "track-v1", "tick": 100, "position": 7, "track_length": 16 }
```

默认加载内嵌的 [track.scene](headless/track.scene)。也可以在 tick 数后追加场景文件路径。文件依次填写 `track-v1`、轨道长度和起点，用空白分隔。位置从 0 开始，每 tick 前进一步，到末端后回到 0。传入 0 tick 可查看初始状态。该测试宿主手动推进模拟，不启动窗口、GPU 或后台调度。

## 失败与恢复

`Engine::open` 只读取已有场景。加载失败时引擎保持未初始化，宿主不启动任务。命令行返回非零退出码，错误和建议恢复动作写入标准错误。

- 缺少资源时按 `SupplyResource` 补齐文件再打开。
- 设备不可用时按 `ReinitializeDevice` 重建渲染设备，保留当前模拟状态重试渲染。
- 场景损坏时按 `RestoreBackup` 保留原件，由用户选择备份恢复。
- 存储访问失败时按 `RetryStorage` 检查权限和介质后重试。

恢复动作由调用方决定。引擎不会自动创建世界或覆盖文件。

## 固定步长与追帧

宿主每帧向 `Engine::advance` 传入实际经过的活动时间。默认每秒 20 tick，每帧最多推进 5 tick，可通过 `FixedClock::new` 和 `with_budget` 调整。超预算的整 tick 立即丢弃，只保留不足一步的余量。`FrameReport` 返回执行步数、超预算积压步数和丢弃时长（向下取整到纳秒）。显式暂停期间不推进，恢复时宿主应重设计时基准。离线回放仍可逐次调用 `step`。

## 动作回放

`Engine::enqueue(tick, sequence, input)` 以目标 tick 和序号为唯一键。按序累计视角增量，移动和挖放按键取该 tick 最后一份状态。没有输入时动作归零。暂停时清空队列，断连时宿主可调用 `clear_inputs` 取消预排动作。

[浏览器输入适配器](../client/src/controls.ts) 在玩法获取焦点时绑定键鼠，每个模拟 tick 调用 `poll(navigator)` 采样标准手柄。WASD 与左摇杆控制移动，鼠标与右摇杆控制视角，鼠标左、右键与手柄 RT、LT 分别对应挖、放。摇杆死区为 0.15，满幅值为 100。切回键鼠后，原先按住的手柄动作须释放才能再次接管。离开玩法时调用绑定返回的清理函数。

轨道样例仅记录玩家平面位置、视角和工具按键，尚未实现方块编辑。当前实验室首页不捕获玩法输入。
