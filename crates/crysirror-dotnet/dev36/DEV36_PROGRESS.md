# dev36 日期、时区与日历实现及验收

本轮在完整 dev35 工程基线上推进日期解析、Unix 系统时区、本地时间与 JSON、四种太阳历。工程仍为单一 std-only Rust crate、零外部 Cargo 依赖，来宾 IL 由 Rust 解释器执行。独立参考固定为 CoreCLR 8.0.22、Roslyn 4.11 和 net8 引用程序集。

## 本轮实现与边界

| 方向 | 本轮落地行为 | 保持开放的范围 |
| --- | --- | --- |
| DateTime/DateTimeOffset 解析 | String/UTF-16 span、Parse/TryParse/Exact、格式数组、styles、文化和 provider、两位年份、缺省日期、偏移/Kind、静态解析接口；保留回调异常与 GC 根 | 完整自由格式语法、全部文化和非公历组合、历史纪元文本与其他参考运行时版本 |
| Unix 系统时区 | 有界 TZif 读取、历史转换与 POSIX 未来规则、本地/UTC 缓存与查找、固定自定义时区、偏移/DST、歧义/无效时间和类型转换；无效本地 TZ 的已观察回退 | Windows 注册表和 ID 映射、完整系统枚举、本地化名称、带调整规则自定义时区及历史 AdjustmentRule 对象重建 |
| 本地时间、格式化与 JSON | 保留重复本地时刻的内部身份，接通本地/UTC、Now/Today、文件/二进制时间、偏移构造、K/z/U 和 TryFormat，以及 JSON 日期标量时区组合 | 全平台时间来源、全部 JSON converter/选项/流式组合及未列入语料的格式行为 |
| 四种太阳历 | ThaiBuddhist、Korean、Taiwan、Japanese 的所选范围/纪元/日期部件/算术/闰年/周规则、两位年份、Clone/ReadOnly 和子类回调 | 其他日历、所有默认/可选文化日历、日本历史纪元名称与未来系统纪元更新 |

提供器返回全新 DateTimeFormatInfo 时的惰性日历分配、不同 time-value 接收者、空构造器参数形状、boxed Local 返回类型、纯时间 z 的当前偏移规则，以及 U 对 Gregorian 日期部分的选择均纳入本轮修正。预算测试覆盖日期输入/模式暂存、重入恢复、时区描述符与历法数组失败；这些检查仅证明所列路径，原始全运行时资源和根审计条款继续开放。

## 固定独立语料

| 语料 | 托管测试方法 | 参考行（含构建/时区组合） | 固定参考 |
| --- | ---: | ---: | --- |
| dev36_calendars | 43 | 86 | `validation/dev36/calendars/reference-03/reference.json` |
| dev36_localtime | 29 | 232 | `validation/dev36/localtime/reference-03/reference.json` |
| dev36_datetime | 46 | 92 | `validation/dev36/datetime/reference-08/reference.json` |
| dev36_timezones | 34 | 134 | `validation/dev36/timezones/reference-05/reference.json` |

每个方法含 Debug/Release C# DLL。native 和 portable 的 Rust harness 分别在普通与逐指令 GC 压力模式下遍历完整新语料；CLI 又按每条固定行分别执行两种 GC 模式。多时区语料使用保留的 TZif 字节和逐行 TZ，包含 `Not/AZone` 回退行。参考预期值来自独立 CLR，不能由解释器结果生成。

## 最终实际结果

最终冻结输入共 **4102 个文件**，前后 SHA 相同。全部命令均来自本次 attempt，历史测试结果复用数为 0。

| 配置 | 编译发现的 lib 函数 | lib 通过 | lib 精确排除 | 全部所选 Rust 函数通过 | 新语料 Rust 托管行重复执行 | CLI 托管行执行 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| native | 742 | 742 | 0 | 791 | 1088 | 1088 |
| portable | 730 | 717 | 13 | 766 | 1088 | 1088 |

两配置合计 **1557 次 Rust 测试函数执行**、**2176 次新语料 Rust 托管行重复执行**、**2176 次 CLI 托管行执行**。这些是三种不同计量，不能相加当作独立测试数。Rust 托管行次数由通过的完整冻结 harness 循环推导；其他回归函数内部的托管调用没有纳入该次数。每条 CLI 都有实际命令、退出码、完整 stdout/stderr 和 SHA。

每个 Rust 二进制先执行 `--list`，再逐项核对完整执行名称、状态及计数；没有 ignored 或未审查过滤。portable 仅按完整名称排除历史已审查的 13 个需要原生托管工作线程的 lib 测试；native 保留其完整执行。编译期 cfg 导致的集合差异与这 13 个运行时排除分别记录。

最终 gate 选择完整 lib 单元集合、四组新语料及十二组受影响回归：`time_runtime`、`dev33_calendar`、`dev35_timespan`、`globalization`、`json_graph`、`json`、`dev35_integration`、`dev35_encoding_spans`、`dev35_bcl_binding`、`dev35_activation`、`dev35_bitarray`、`dev34_runtime_integration`。这不是仓库全部 integration tests 的全跑。

`globalization` 在 native 继续运行原聚合测试；portable 使用 `dev36_portable_globalization` 的两个完整循环。本轮为 dev36 gate 补入保留于 `dev31_globalization_profile.rs` 的既有宿主能力合同，并增加逐行可核对日志。原 306 个方法、C#、DLL、CoreCLR gold 全部保持原值：普通与 GC 各执行 303 条 CoreCLR equality 和 3 条精确 `Unsupported` 检查，合计 **612 条逐行观察**，其中 **606 条相等、6 条能力拒绝**，跳过方法数为 0。这些旧语料观察单独计数，不混入上表的新语料或 CLI 数量。

三个能力拒绝限定于 `CurrentTaskFlow`、`CurrentThreadFlow`、`CurrentSuppressedFlow`，逐项检查原有缺少 native managed threads 后端的完整错误和目标平台；其 CoreCLR gold 仍分别为 3、3、1。适用性文件 `validation/dev36/portable-globalization-applicability.json` 绑定旧合同、原输入、平台后端源码、attempt-02 原生成功和 portable 实际失败证据。失败 attempt-02 继续保留；最终通过结论取自本次全部重跑，13 项 lib 精确排除不变。

## 已测产物与运行 profile

本轮 Rust test/CLI 的优化级别是 **1**，debug assertions 与 overflow checks 开启，调试信息关闭；这些是验收快照，**不是 Release 构建**。C# 语料的 Debug/Release 与 Rust 构建 profile 分别记录。

| 配置 | 已测 CLI 快照 | SHA-256 |
| --- | --- | --- |
| native | `validation/dev36/final/attempt-03/native-unity-clr` | `b4eb84b378dfe0a6a6ae7be11ce68bbcbcbe0dc77df87e322c82a6aa7c4a5ead` |
| portable | `validation/dev36/final/attempt-03/portable-unity-clr` | `090fe79443e9d70a0c749298ae40cef86d49d1ecaef7442efe6c19e325aa89c5` |

portable 是同一 Linux x86_64 主机上启用 `single-threaded,portable-atomic-fallback` 的配置；它不代表其他 OS/CPU、WebGL 或真机执行。本轮没有真实 Unity、其他平台、QEMU 或新增 native JIT 的完成结论，也没有新增 Release/C ABI 验收或 A/B 字节级可重现构建结论。

## 精确 API 证据

官方 net8 目录的 DateTime 与 DateTimeOffset 各 20 个公开解析重载，共 **40 个精确签名**，已经与实际编译后 IL 调用点关联。独立调用点审计核对 **218 条成功/失败样本关联**，缺失关联为 0；它本身不等于运行时验证。

本次发布进一步核对日期解析的 **92 条固定参考行**在 native/portable、普通/GC 四种组合下的 **368 条实际 CLI 记录**，并生成 `validation/dev36/datetime/api-map-verified.json`。每个映射样本保留 fixture SHA、原参考 JSON pointer，以及实际 execution JSON pointer/SHA。初始 `api-map.json` 保持未验证原稿。40 条是所选精确重载的观察连接，不是每个重载全部行为或完整 BCL 的证明；未映射也不等于实现缺失。

## 历史、完整基线与原始验收

原 C# DLL 和历史原始输出继续保留。旧时间/JSON 的原拒绝断言只有在同一旧 DLL 经固定 CoreCLR 重新观察后才迁移，旧 Rust 文件字节保留为历史。失败、中断和修复过程的旧 attempt 不被本发布器删除或替换。

完整交付由打包器从逐分片校验后的 dev35 完整归档继承全部旧成员，再合并当前文件；被覆盖原文件的旧字节保存于 `validation/dev36/preservation/baseline-files/`。稀疏工作目录不充当完整旧工程。此验证索引证明代码执行与证据绑定；完整归档、逐成员校验和保存身份另由工程索引与交付回执确认。

原 166 条、范围内 162 条、历史已整条验证 31 条及四条 native-JIT 排除完整保留。本轮九条取得限定推进，**新关闭整条数为 0，未整条关闭仍为 131 条**。所有旧字段与原验收文本保持原值，详见 `DEV36_NEXT_WORK.md` 和 `validation/dev36/non-jit-scope.json`。

## 复核入口

- 最终执行：`validation/dev36/final/attempt-03/execution.json`。
- 输入冻结：同 attempt 的 `inputs.json`。
- 验证索引：`validation/dev36/validation-index.json`。
- 精确解析 API 证据：`validation/dev36/datetime/api-map-verified.json`；编译后调用点审计：`validation/dev36/datetime/callsite-audit/mapping-audit.json`。
- 功能合同与复跑：`DEV36_TIME_PROFILE.md`、`DEV36_RUN.md`。
