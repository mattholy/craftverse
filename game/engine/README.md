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
