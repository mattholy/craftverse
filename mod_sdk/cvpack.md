# 外部包制作 · Manifest V1

安装文件必须使用 `.cvpack` 扩展名，内部采用 ZIP 容器。直接打开归档就应看到 `manifest.cv.json`。文件名供人识别，包身份由清单中的 `id` 决定。请用独立项目 [craftverse-mod-backpack](https://github.com/mattholy/craftverse-mod-backpack) 参考完整目录、图标和中英文面板。

## 打包与验证

使用 Python 3.9+ 与 `jsonschema` 4.18+。缺少依赖时可在虚拟环境中运行 `python3 -m pip install 'jsonschema>=4.18,<5'`。假设游戏与背包项目位于同一目录下，在背包项目根目录运行以下命令。

```sh
python3 ../craftverse/mod_sdk/cvpack.py . dist
```

两个参数分别是源码目录和输出目录。独立复制 SDK 时只需改脚本路径。成功后产生 `dist/backpack-1.0.3.cvpack`，标准输出为含 `ok` 和 `path` 的 JSON。校验失败时退出码为 1，标准错误中给出 `code`，保留上次成功输出。打包器按路径排序，使用固定时间、权限和存储模式。相同源码字节多次打包得到相同归档。

在游戏的模组管理中本地安装，再到世界配置启用。每次进入主菜单，游戏会在后台检查已安装包中最新版清单指定的 GitHub 仓库。仅当最新正式 Release 版本更高，且从 [dist 分支](README.md#通过-github-发布)取得通过校验、来源和 ID 一致的归档时，「选项」才显示可更新的包数，包图标显示红点。安装新版后仍需在各世界手动切换。用背包的配置页选择每行格数和 HUD，保存，进入游戏并打开物品栏。更改列数不应增加物品格。重开检查设置，停用再核对物品。若其他包也申请替换背包，请先停用冲突项。静态通过无法保证宿主会授予绑定。

## 文件与清单

```text
manifest.cv.json
assets/backpack/icon.png
README.md
README.en-US.md
localization/zh-CN.json
localization/en-US.json
ui/panels.json
ui/config.json
```

以下是一个界面模组的清单。去掉 `config` 时一并移除 `ui/config.json`。

```json
{
  "format": 1,
  "id": "backpack",
  "version": [1, 0, 3],
  "default_locale": "zh-CN",
  "name": {
    "zh-CN": "随行背包",
    "en-US": "Trail Pack"
  },
  "author": "MattHoly",
  "short_desc": {
    "zh-CN": "调整每行背包格数，在游戏中随时查看已用容量。",
    "en-US": "Choose how many slots fit in each row and keep an eye on used space as you play."
  },
  "long_desc": {
    "zh-CN": "README.md",
    "en-US": "README.en-US.md"
  },
  "icon": "assets/backpack/icon.png",
  "repo": "https://github.com/mattholy/craftverse-mod-backpack",
  "type": ["mod"],
  "config": "ui/config.json"
}
```

字段以[清单 Schema](schemas/manifest.cv.schema.json)为准。所有字段名严格区分大小写，JSON 使用 UTF-8，省略未填的可选字段。拒绝重复键、未知字段和多个根清单。

| 字段 | 规则 |
| --- | --- |
| `format`、`id` | 必填。格式固定为 1。ID 为 1–64 个 ASCII 小写字母、数字、下划线或中划线，发布后保持不变。 |
| `version` | 必填。三个 0–999999999 的整数，依次为主、次、修订号。 |
| `default_locale` | 使用任一语言字典时必填。指定包的默认语言，如 `zh-CN`。全部为字符串时省略则用 `zh-CN`。 |
| `short_desc` | 必填。非空的单行简介或其语言字典。每条最多 160 字符。 |
| `icon` | 必填。指向 `assets/` 下的单帧 PNG，最多 128 KiB，宽高各 1–512 像素。 |
| `type` | 必填。不重复数组，取 `mod`、`resource` 或两者。含 `resource` 时必须列出非空的 `resources`。 |
| `name`、`author`、`license` | 可选。名称可以是单行纯文本或语言字典。客户端每条显示名最多 96 个 UTF-16 码元，缺省用 ID。作者和许可各限 128 个字符。 |
| `long_desc` | 可选。单个路径或路径字典，每条都指向包内实际存在的非空 UTF-8 Markdown。单份上限 128 KiB，按语言累计最多 512 KiB。客户端和面板用 AnyMD 解析标题、列表、表格和代码等。链接仅展示文字，图片仅展示替代文本，不加载外部内容或执行 HTML。 |
| `repo` | 可选。更新来源可填 `https://github.com/作者/仓库`。缺失、无效或不支持的地址只影响更新检查。 |
| `permission` | 仅模组可选。成员为不重复的本地权限名，字符范围和长度与包 ID 相同。 |
| `config` | 可选。提供设置时固定填 `ui/config.json`，声明和文件必须同时存在。 |

### 语言选择

`name`、`short_desc`、`long_desc` 可以混用字符串和字典。字符串供所有语言使用。**每一个字典都必须有 `default_locale` 指定的完整键**，包括只有一种语言的字典。比如默认语言为 `zh-CN` 时，只有 `zh` 的字典不能安装。语言键由两到三个小写字母、可选的四字母文字代码和可选的地区代码组成。可用 `en`、`zh-CN`、`zh-Hant-TW`、`es-419`，区分大小写。打包器和宿主会核对所有译文和说明文件，包括当前没有选中的语言。

宿主逐字段查找当前界面语言、主语言和包默认语言。例如英文界面先找 `en-US`，再找 `en`，最后使用 `default_locale`。面板的每个文字键也按此顺序回退。游戏中切换语言会刷新文案，保留原归档、世界选择和联机摘要。只翻译清单的资源包无需额外创建空的语言文件。

路径从包根开始，使用 `/`，不能越界或包含符号链接。打包器只收录声明及支持的载荷和可选的 `LICENSE`。Git 元数据、`.gitignore`、`.DS_Store`、未声明的根 `README.md` 和 `dist/`、指定的独立输出子目录不打入包。请将其他开发文件放在源码目录之外。

打包器按客户端存储表示检查总体 256 KiB 上限，包含图标转为 Base64 后的长度及 JSON 转义。清单和设置文件各限 65536 个 UTF-16 码元。打包器对面板源文件限制为 32 KiB，主题和辉光源文件各限 4 KiB。

## 界面和资源

- **界面模组**使用 `"type": ["mod"]`。提供 [UI 1](schemas/ui.schema.json) 的 `ui/panels.json` 以及 `localization/<default_locale>.json`。默认文件必须提供面板使用的全部键，最多 2048 项。其他语言文件可选，只能翻译默认文件已有的键。每项为不超过 256 个 UTF-16 码元的非空纯文本。指定 `default_locale` 后，包管理页使用清单的名称和简介，独立于面板的 `title`。
- **主题包**使用 `"type": ["resource"], "resources": ["theme"]`，提供 [主题 1](schemas/theme.schema.json) 的 `resources/ui/theme.json`。例如 `{"format":1,"tokens":{"accent":"#CCEEFF","radius":4}}`。
- **光影包**使用 `"type": ["resource"], "resources": ["shader"]`。在 `resources/effects.json` 写入 `{"passes":[{"op":"bloom","input":"color","output":"glow"}]}`。当前只支持这个受限辉光效果，不能装入任意着色器源码。
- **混合包**可在界面模组清单中改为 `"type": ["mod","resource"]`，添加 `"resources": ["theme"]` 并提供上面的主题文件。一份归档对应一条安装记录，两边分别启用。删除整个包会影响所有类型，先核对其世界引用。

### UI 全局 ID 与子面板

`ui/panels.json` 的顶层 `id` 标识整套界面，例如 `example:ui:backpack`。每个 `panels[]` 项仍有自己的 `panel` ID，前缀均须匹配清单。界面名和面板名以小写字母开头，后续只允许小写字母、数字和下划线。面板名最多 48 个字符。`ui` 是内容 ID 的类别，清单仍选 `mod`。新包建议写明顶层 ID。下面的文件需要在默认语言文件中提供 `title` 与 `usage`。

```json
{
  "format": 1,
  "id": "backpack:ui:backpack",
  "panels": [
    {
      "id": "backpack:panel:storage",
      "target": "inventory",
      "title": "title",
      "replace": "craftverse:panel:backpack",
      "children": [{ "type": "slots", "bind": "backpack", "columns": 6 }]
    },
    {
      "id": "backpack:panel:meter",
      "target": "hud",
      "title": "title",
      "children": [{ "type": "progress", "bind": "capacity", "label": "usage" }]
    }
  ]
}
```

[宿主绑定](README.md#声明式游戏界面-ui-1)控制可见数据与操作。物品格使用现有交易接口，布局替换不会改变库存上限。

### 世界选择与生命周期通知

各世界按包 ID 启用一个精确版本。混合包的模组和资源分别启用，共用版本。单机配置按世界和版本保存，切回旧版本时恢复其配置。游戏中的 Esc 菜单显示当前会话的只读值。

创建或编辑世界时，在「模组设置」或「资源包设置」页移动包、调整顺序和切换版本只影响草稿。客户端会在「资源包设置」之后追加已启用包的自定义设置页，配置也保存在草稿中。资源包列表上方优先，默认资源固定在底部。世界创建或保存成功后，宿主比较原选择和最终选择，按世界、包 ID、类型各发一次对应的通知。安装文件、切换标签页、取消、提交失败、原样保存、只改配置、调整资源顺序、退出和重开都不触发。单机从包库确认删除整个包时，宿主检查所有引用世界是否可写，成功后按原绑定发卸载通知。

| 最终变化 | 事件 | 版本字段 |
| --- | --- | --- |
| 新增 | `on_init` | `version` 为启用版本 |
| 移除 | `on_uninstall` | `version` 为移除前的版本 |
| 同一项换版 | `on_update` | `previous` 为原版本，`version` 为目标版本 |

单机宿主在 `window` 派发 `cv-pack-lifecycle`，其 `detail` 含 `event`、`world`、`id`、`kind`、`version` 和换版时的 `previous`。独立服在面板 `status.lifecycle` 中提供相同字段和递增的 `sequence`，进程内保留最近 256 条。类型为 `mod`、`resource` 或 `shader`。仅切换资源不会触发模组事件。通知供宿主观察已提交的变化，不能用于授权或执行第三方代码。

### 可选设置

```json
{
  "format": 1,
  "fields": [
    {
      "key": "columns",
      "label": { "zh-CN": "每行格数", "en-US": "Slots per row" },
      "type": "integer",
      "target": "backpack.columns",
      "min": 5,
      "max": 9,
      "default": 6
    },
    {
      "key": "meter",
      "label": { "zh-CN": "显示容量", "en-US": "Show capacity" },
      "type": "boolean",
      "target": "hud.visible",
      "default": true
    }
  ]
}
```

`fields` 最多 16 个，不能为空。`key` 和 `target` 各自唯一。键以小写字母开头，只含小写字母、数字和下划线，最多 48 字符。`label` 提供中英文非空文本，每种语言最多 96 个 UTF-16 码元。整数字段须有整数上下限和范围内的默认值，布尔字段只填布尔默认值。`backpack.columns` 适用于绑定背包格的界面，允许 1–9。`hud.visible` 只控制本包 HUD。只声明本包实际提供的目标，每个世界分别保存设置。

纯光影包也能提供设置。在清单中添加 `"config": "ui/config.json"`，将上例的 `fields` 换成仅包含以下一项的数组。范围为 0–100，取值属于客户端偏好。同一世界只能同时启用一个辉光效果。

```json
{
  "key": "glow",
  "label": { "zh-CN": "辉光强度", "en-US": "Bloom intensity" },
  "type": "integer",
  "target": "bloom.intensity",
  "min": 0,
  "max": 100,
  "default": 35
}
```

## 权限与现阶段限制

清单 `"permission": ["open"]` 在 `example` 包中声明 `example:permission:open`。玩家授权属于权威宿主。声明、安装、启用或绘制按钮都不会授予该权限。`script.capabilities` 另行约束脚本能调用的接口。

原生宿主为每个世界维护独立的 `Active`。加载玩法包后使用 `permission_ids()` 列出当前声明。宿主用经认证的完整公钥 `user` 和当前锁记录 `owner` 调用 `grant_permission(user, &owner, "open")`、`has_permission(Some(user), &owner, "open")` 和 `revoke_permission(user, &owner, "open")`。未知身份、未声明的权限、旧锁和未授权的用户一律拒绝。卸载、切版本或来源、释放世界实例后不保留授权，加载失败不改变原授权。

上述调用只在原生宿主内可用。外部 UI 的权限声明可在包详情查看。脚本查询、持久化授权、第三方脚本生命周期和私有状态迁移仍未对外开放。

[打包器](cvpack.py)适用于上述客户端界面、主题、辉光及组合。客户端界面入口拒绝脚本、玩法数据、`engine`、`dependencies` 与 `conflicts`。清单 Schema 预留更多资源类别和脚本字段，打包器不会替它们生成无法在该入口使用的包。独立服面板另有[受限的安装范围](game.md#独立服安装包)，包括部分声明式数据模组、方块配色与辉光。请分别测试目标宿主，勿把客户端界面包直接作为独立服玩法包。
