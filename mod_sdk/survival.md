# 生存数据草案 1

受信目录沿用 [根包契约](game.md) 和 [工坊](workshop.md)。以下都是 data/workshop.json 格式 1 的可选数组。新定义归本包，引用仅限本包和直接依赖。宿主加载时整批校验，拒绝重复、越权、失效引用、未知字段和越界数值。独立校验器只检查清单与方块。用 pnpm test:packages 运行宿主校验及交互回放。

## 采集

以下数组放在 gathering 对象内。工具类别的 ID 类型为 `tool_kind`，掉落表使用 `loot_table`。采集目标使用 `block`，工具和掉落物使用 `item`。例如 `craftverse:block:stone` 的掉落表 `craftverse:loot_table:stone` 可产出 `craftverse:item:stone`。

- toolKinds 声明稳定 ID，tools 每项给本包耐久物品 item 指定 kind 和 level（1–255）。其他包可以制作同类工具。
- tables 每项含 id 和 1–16 条 drops。每条提供合法 stack，可选 min 为 1 到 stack.count，宿主按坐标确定闭区间内的数量。每条都结算。固定产量省略 min。
- harvest 每项指定本包 block、ticks（硬度，以空手步数计，1–65535）、table。可选 kind 指定匹配的工具类别。level 缺省 0 允许徒手，正值要求匹配且等级足够。匹配工具耗时为 ticks 除以等级加一，向上取整，消耗 wear 点耐久（缺省 1）。无规则不可采集。可选 natural 指向另一张表，只对未编辑的原生方块生效，避免放回刷取副产物。
- 创造仍用物品 ID 即时编辑。生存 request_edit 传背包前九格的零基十进制格号。宿主把持有栈和格号绑定到一次请求。每步至多推进一次，返回 working 或 ok。换目标、换格、停挖、暂停或背包交易中断进度。背包无法完整容纳时拒绝整笔交易。放置只消耗实际持有的可放置物品，碰撞失败不扣料。数据包不能调用宿主命令。

独立根包 [shoal](examples/shoal/data/workshop.json) 复制自 salt-coast，种子 42 选生存。空格无法开采盐壳，等级 2 的潮凿连续 4 步采得 3 份盐晶，耐久从 8 降至 7，放入同一合成格得到砖和包纸。脚本 scripts/session.mjs 对照原生和 WASM，并故意删除掉落引用验证拒绝。

## 生命与环境

在 workshop 的 attributes 数组声明 {id,max,initial}，上限和初值为 1–65535，初值不超过上限，最低为 0。属性使用 `attribute` 类型，持续效果使用 `effect` 类型。starts 的可选 life 选择 health，可选 stamina、hunger、air，各绑定不同的属性 ID。创造模式和省略 life 的角色不运行结算。

- stamina 选择 {id,interval}。每 interval 步持续移动消耗一点，静止恢复一点，耗尽减速。
- hunger 和 air 选择 {id,interval,damage,period}。分别按全程、眼睛浸入根包液体的连续步数消耗。离水立即回满氧气。耗尽后每 period 步扣 damage 点生命。
- fall 可选 {safe,damage}。落地时每超过 safe 格一整格扣 damage 点生命。进入液体清除累计落距。safe 是非负整数，interval、period 和 damage 是 1–65535 的整数，60 步为一秒。
- foods 每项指定本包 item 和 restore（属性 ID 到正整数）。选中背包格后请求 eat，属性未启用或全满时不扣食物。存档按角色保存各属性、连续计数和落距，暂停或离线不推进。

## 装备与效果

- equipment 数组指定本包不可堆叠的 item、attribute 和可选的 bonus（正整数）。省略 bonus 时装备只参与战斗防护，不改变属性上限。可选的 slot 为 head、chest、legs 或 feet，省略时使用 chest。每个部位只能放一件对应的装备。equip 传背包格号，与对应部位交换。unequip 卸下首件装备，需要空格。非装备物品和错误部位会被拒绝。生存角色还有独立的副手格，可放置一个合法物品栈。副手和装备都随角色保存，并遵循 keepItems。无对应属性时拒绝。
- effects 数组的每条定义含 id、attribute、bonus、ticks（1–65535）、layers（1–16）。foods 可以附带 effect，此时 restore 允许空表。再次进食增加一层并刷新整组倒计时，满层只刷新，完全相同时不消耗。dispel 传完整效果 ID 移除整组。包不能伪造持续时间或叠层。
- 加成只影响属性上限。每次从基础值、装备和各层计算，按 65535 截顶，卸下、到期或驱散时当前值同步限幅。单角色最多 16 种效果。保存装备原栈、效果 ID、层数和剩余步数。载入核验来源和上限，拒绝失效的状态。

附加包 [mist](examples/mist/data/workshop.json) 用 `craftverse:tag:earth` 标签中的物品制作雾盐片，进食获得浮沫。mistReverse 反转目录顺序，回放比对两次叠加、驱散、重复驱散和仅剩一步时的状态。shoal 可穿戴潮凿增加氧气上限，食用盐晶获得潜潮。包内 effect_ 加效果短名提供显示名称。

## 重生和成长

life 可声明 respawn，含 offset（相对于原出生点的水平两轴偏移，各 -4 至 4）、keepItems 和 keepXp。缺省为原点且保留两者。生命归零暂停角色操作，只接受无参数 respawn。由宿主先检查原地面，再查相邻位置（半径 4、上下 4 格），要求完整支撑、无液体、全身无遮挡。全部失败时保持死亡与原存档。成功时恢复初始属性，清除效果。keepItems 为 false 时背包和装备掉在死亡位置，掉落列表容纳不下的栈保留。工坊和个人箱不变。

可选 growth 含 threshold（1–65535）和 reward（一个合法物品栈）。每成功采集一个从未编辑的方块得 1 点经验。首次达到门槛时同一交易发奖，奖励无空间时整次采集失败。死亡重置经验也保留已领奖标志。重放、挖回放置物和重载不会再发奖。

## 生存初始物品

starts 可选 survivalItems，与 items 共用容量和物品栈校验，仅生存新角色使用，空数组代表空手。省略时沿用 items。
