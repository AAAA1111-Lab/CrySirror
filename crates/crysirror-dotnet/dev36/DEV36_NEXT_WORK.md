# dev36 后续工作与全部未关闭原条款

下列 131 条保留 dev35 的全部原始 ID、标题与验收原文。历史 dev35 推进明确保留为历史记录；本轮追加限定进展，没有关闭任何完整原条款。原 166 条、范围内 162 条、历史已整条验证 31 条和四条 native-JIT 排除均保留在 `validation/dev36/non-jit-scope.json`。

## 后续工作的具体边界

继续围绕实际目标程序集依赖图和精确缺失成员工作。日期方向仍需补齐完整文化/非公历选择、历史纪元文本、其他日历、完整时区规则对象与平台数据差异；集合、反射/Binder/委托、真实 BCL 依赖闭包与 internal calls 等原目标继续保留。真实 Unity 和其他 OS/CPU 的验收各自需要实际执行证据。

继续使用本版本完整工程为基线，保持单 crate、std-only、零 Cargo 依赖，不恢复 QEMU、不新增 native JIT。API/方法/用例数用于描述已观察范围，不是完整功能比例。具体功能合同见 `DEV36_TIME_PROFILE.md`，复核入口见 `DEV36_RUN.md`。

## 原条款逐项原文

### BASE-01 — 明确支持的运行时与宿主 profile

逐个 profile 固定位宽、端序、平台、BCL版本和与CoreCLR/Mono的差异；禁止由TFM推导整个CLR行为

### BASE-02 — 逐成员API兼容性清单

从选定官方引用程序集生成类型/成员/重载/约束差异表，并逐项关联实现、成功例、拒绝例和独立参考结果

历史 dev35 推进（未整条关闭）：Pinned official net8 reference DLLs now have a complete raw signature/constraint/token catalog. Reviewed exact selectors join implementation, independent CoreCLR observations and the actual frozen native/portable ordinary/GC corpus executions. Unmapped declarations mean evidence has not been joined, not that implementation is absent. Selected observations never certify the entire API or clause.

dev36 推进（未整条关闭）：从固定官方 net8 目录选择 DateTime/DateTimeOffset 各20个公开解析重载，共40个精确签名，将实现、编译后IL实际调用点、正/负样本、固定CoreCLR参考与本次native/portable普通及GC实际CLI执行逐项绑定；218条调用点关联与92条参考行均有可核对的证据。

仍未闭合：这仅是40个精确重载的所选行为连接；完整BCL差异表、全部成员/约束及每个重载的所有语义仍开放。未映射声明不等于实现缺失。

### BASE-03 — 语言版本与运行时特性分离

C#1–15每个拟支持特性具有编译接受/旧版本拒绝和真实IL执行证据；不能把少量probe当成整版认证

### BASE-04 — 版本行为策略

为不同.NET/Mono行为差异提供明确策略或拒绝；同一DLL跨参考运行时验证，不只比较目标属性

### BASE-05 — Unsupported与预检可信度

支持清单按签名/重载描述；预检始终保持execution_verified=false且能列出可确定的阻塞项

### BASE-06 — 真实应用验收集

固定用户目标项目、依赖图、运行场景和失败预算，在独立CLR与unity-clr执行相同业务结果

### BASE-07 — 异常与资源失败的兼容策略

记录类型、发生时机、inner/stack、取消身份与Host策略；禁止异常吞掉或未实现API空成功

dev36 推进（未整条关闭）：固定参考语料记录日期解析样式/参数/格式错误的顺序、TryParse 失败输出槽位以及用户提供器/Calendar 抛错传播；时区未覆盖的系统名称和规则对象保持明确 Unsupported，并有异常/资源拒绝后的恢复测试。

仍未闭合：这些观测不代表全运行时异常时机、inner/stack、取消身份与所有宿主策略已经完成；本轮也未新增整套异常栈诊断能力。

### PE-01 — 恶意或损坏映像验证

对长度、索引、RVA、整数溢出、递归签名和循环类型做有界检查；持续fuzz、mutation与崩溃语料回归

### PE-02 — 全元数据表语义

覆盖有效与无效的表组合、coded index、跨表约束和重复定义，并与System.Reflection.Metadata对照

### PE-03 — 泛型与调用签名验证

完整验证modreq/modopt、sentinel、vararg、calling convention、method spec实参与约束

dev36 推进（未整条关闭）：为新增日期解析/本地转换/时区/历法成员使用精确签名形状检查，对选定参数/返回类型、实例/静态、泛型、calling convention、sentinel 错形状在提供器回调前拒绝；补充不同 time-value 接收者、静态自类型/out 槽位和空构造器参数的拒绝测试。

仍未闭合：这是选定 intrinsic 边界的加固；完整 modreq/modopt、vararg、method spec/泛型约束和所有调用路径仍未整条验收。

### PE-06 — 多模块程序集

支持ModuleRef/File/ExportedType关联、netmodule类型身份和跨模块执行

### PE-07 — 完整程序集绑定策略

按所选Framework/CoreCLR profile处理弱名称、强名称、转发、重定向、版本冲突和解析事件

### PE-08 — AssemblyLoadContext隔离与卸载

隔离程序集/类型身份、collectible上下文、根释放、并发加载与可观察卸载；不伪造成功

### PE-09 — 依赖解析与部署文件

解析选定deps.json/runtimeconfig/RID资产，明确探测路径与错误；NuGet恢复属于工具层

### PE-11 — ReadyToRun/NativeAOT/混合模式策略

明确选择回退IL、拒绝或实现目标机器码加载；不可把PE32+可解析当原生代码可执行

### IL-01 — 完整CIL指令与前缀矩阵

为全部拟支持opcode/前缀组合标明行为和拒绝，涵盖边界分支、stack类型和跨EH跳转

### IL-02 — 完整ECMA验证器

方法加载前验证stack合流、可达性、局部初始化、byref逃逸、EH区和非法调用；若不提供必须限定可信程序集

### IL-05 — 值类型地址与复制

嵌套struct、readonly/constrained、boxed/array/static/TLS byref在GC和线程handoff期间保持别名与生命周期

### IL-06 — byref-like生命周期验证

Span/ref struct/scoped/ref字段/允许ref struct泛型在调用、返回、存储、装箱、async与yield边界被正确约束

### IL-08 — 数值精度与转换

跨32/64位浮点/整数/NaN/负零/checked/unchecked/conv边界以及所有原生宽度规则对照

### IL-09 — 间接调用、尾调用和vararg

managed/native calli、ldftn/ldvirtftn、tail递归栈和合法calling convention有真实执行证据

### IL-10 — 不安全内存指令

localloc、cpblk/initblk、原生指针算术、unaligned/volatile内存访问、fixed和pinning的完整约束

### IL-11 — TypedReference与ArgIterator

mkrefany/refanytype/refanyval以及vararg参数枚举的布局、生命周期和错误行为

### IL-12 — 异常处理全组合

filter/fault/finally/rethrow、跨intrinsic边界、清理抛错替换、取消token和栈身份做系统化差分生成

### IL-13 — 类型初始化全组合

beforefieldinit触发点、泛型静态、跨线程循环、失败缓存、异常栈与卸载交叉验收

### MEM-01 — 所有GC根与安全点审计

managed栈、宿主root、暂停线程、回调、异常、任务、等待句柄和上下文均在分配/重入/释放时正确保活

dev36 推进（未整条关闭）：审计并补齐日期提供器临时结果、Calendar 回调和时区对象/缓存的根生命周期；新增 GC 压力语料及描述符随托管对象回收的测试，验证新路径异常后仍可再次调用。

仍未闭合：范围限本轮日期/时区/历法入口；所有托管栈、任务、等待句柄、暂停线程、宿主交接与卸载交叉根审计仍保持原条款开放。

### MEM-02 — 内存资源预算与OOM路径

可配置总堆/单对象/数组/元数据/任务/线程/原生buffer上限；失败原子且不会Rust panic或返回损坏对象

dev36 推进（未整条关闭）：日期文本/模式暂存与候选解析计入工作和分配预算，提供器重入受界限约束；时区 TZif/描述符读取和保留受上限控制，拒绝后保持接收者/缓存一致；历法 Eras 数组分配失败与时区描述符预算恢复有针对性测试。

仍未闭合：未完成整个运行时所有对象/元数据/线程/任务/native buffer 的统一总预算与全部 OOM 原子性证明。

### MEM-03 — 原生资源及时释放

流/句柄/托管对象/线程附件的Dispose、重复释放、异常清理与销毁竞态全部可验证

### MEM-06 — GCHandle和固定对象

Normal/Weak/WeakTrackResurrection/Pinned及AddrOfPinnedObject、无效句柄和native指针生命周期

### MEM-08 — SafeHandle和关键终结

引用计数、DangerousAddRef/Release、PInvoke保活、CriticalFinalizerObject及失败路径

### MEM-09 — 代际和压缩回收

若性能预算要求，实现代际/LOH/压缩与写屏障、移动后byref/root更新，并建立暂停分布证据

### MEM-10 — 并行或并发GC

多线程安全点/停世界协议、读写屏障、并发标记与稳定吞吐/尾延迟；不得先解除heap独占后补安全性

### MEM-11 — GC控制和诊断API

Collect模式、GetGeneration/GetTotalMemory、内存压力、NoGCRegion和GC事件需真实对应实现或明确拒绝

### THR-01 — 真正多核托管并行

移除全局IL执行门需重构heap/静态/类型/缓存访问和GC协议，数据竞态检测、线程风暴和memory-model litmus全通过

### THR-03 — 线程退出与宿主销毁

前台/后台、pool/host附件（含宿主自然线程退出与显式detach的差异）、未处理异常、panic/关闭、阻塞wait唤醒和根清理必须收敛且不死锁

### THR-04 — Monitor和内存序

Enter/Exit/Wait/Pulse争用与重入、超时恢复、Interlocked/Volatile各宽度、非对齐访问与完整内存序矩阵

### THR-05 — Thread全部受支持功能

中断、priority、apartment、线程文化、Name/stack hint、ThreadState与profile差异；Thread.Abort按目标明确策略

### THR-06 — 线程池容量和调度

min/max/并发限制、饥饿补偿、work stealing或明确策略、阻塞补偿、取消/退出和超载背压

### THR-07 — 注册等待与IO完成

RegisterWaitForSingleObject/Unregister、timeout/callback竞态以及平台IO completion机制

### THR-11 — 命名跨进程同步

命名空间、OpenExisting、名称冲突、创建者竞争、跨进程生命周期和权限；不能用本进程字典替代

### THR-12 — SafeWaitHandle与系统互通

操作真实外部内核句柄、duplicate/close/refcount、Windows/Unix差异、STA/COM消息泵

### ASY-04 — Task状态机与并发完成

成功/取消/失败、同步/异步完成、continuation重入、TCS竞争、异常集合与未观察异常策略

### ASY-05 — 自定义awaiter和builder

任意合法INotifyCompletion/ICriticalNotifyCompletion、builder/state-machine boxing、Debug/Release所有路径

### ASY-06 — 自定义TaskScheduler

调度器捕获、TaskFactory、LongRunning/AttachedToParent/ExecuteSynchronously/inline约束和默认调度策略

### ASY-07 — Task/ValueTask完整重载

Wait/WaitAsync/WhenAll/WhenAny/ContinueWith/Delay、TimeProvider、新版本API、ValueTask复用和IValueTaskSource

### ASY-08 — 取消生命周期全矩阵

注册/取消/释放竞态、linked/CancelAfter、callback顺序/聚合、EC和SC流转、token身份和WaitHandle

### ASY-09 — 异步枚举与异步释放

IAsyncEnumerable/IAsyncEnumerator、await foreach、取消传播、迭代器DisposeAsync和异常清理组合，包含全部受支持profile的边界与生命周期

### ASY-10 — Channels与异步管线

bounded/unbounded channel、背压、取消/完成竞态、Pipelines与异步流API的真实工作队列

### ASY-11 — 上下文环境完整流转

按profile补principal、culture、LogicalCallContext和安全相关状态；Framework差异不能以CoreCLR8结果代替

### ASY-12 — 平台同步上下文

UI/Unity主线程dispatcher、SC.Wait/SetWaitNotificationRequired与Send死锁/重入规则

### ASY-13 — 运行时原生async

.NET11运行时原生async相关标记与执行机制；编译器builder状态机通过不等于该能力完成

### NUM-03 — Decimal剩余转换与API

float/double精确转换、span/泛型数学、新API和完整文化/自定义格式；未实现不得近似兜底

### NUM-04 — BigInteger完整API

Decimal/Int128/Half/span/格式与泛型数学，所有版本浮点输出规则、超大输入预算和性能

### NUM-05 — Half、Int128、UInt128

位级转换、运算溢出、Parse/TryParse/format、generic math接口与版本兼容

### NUM-06 — 通用数值接口和SIMD

INumber/IBinaryInteger等静态接口分派、Vector/Vector<T>/intrinsics按架构实现或明确拒绝

### NUM-07 — 数值格式与解析全套

各整型/浮点NumberStyles、roundtrip格式、文化符号、负零、溢出/Unicode/边界精度

### NUM-08 — String与Char完整API

UTF16非法代理项、Rune、Unicode分类、大小写、比较/查找/拆分/格式化全重载和分配边界

### NUM-09 — Globalization与排序

CultureInfo/CompareInfo/NumberFormatInfo/DateTimeFormatInfo、culture-sensitive排序与平台版本数据

dev36 推进（未整条关闭）：日期解析使用实际 DateTimeFormatInfo 与可变 Calendar.TwoDigitYearMax，覆盖所列文化的日期模式、月/星期名称、分隔符和自定义 IFormatProvider；提供器返回临时 DateTimeFormatInfo 时的惰性日历分配纳入根保护。

仍未闭合：本轮没有扩大排序/CompareInfo/NumberFormatInfo 的整体实现；所有文化、平台 ICU/CLDR 版本数据、非公历默认/可选日历与日本历史纪元名称仍需各自验收。

### NUM-10 — 正则表达式

Regex语法、匹配/替换/捕获/超时、Unicode、NonBacktracking/编译模式或明确支持profile

### NUM-11 — 时间类型完整行为

DateTime/Offset/Span所有选定解析格式、精度、溢出、Kind与平台时间来源

历史 dev35 推进（未整条关闭）：TimeSpan text overloads advance standard/custom parsing and formatting, format arrays, styles, provider/culture callbacks, UTF-16/UTF-8 destinations, overflow, failure and output preservation. The original clause also requires the remaining DateTime/DateTimeOffset/Kind/platform-clock combinations, so it remains partial.

dev36 推进（未整条关闭）：新增限定 profile 下 DateTime/DateTimeOffset 的 Parse、TryParse、ParseExact、TryParseExact：string、UTF-16 span、格式数组、样式、文化/提供器、两位年份及静态解析接口；并接通本地/UTC 转换、Kind 与重复本地时刻的内部身份、二进制/文件时间、偏移构造及本地格式化。独立语料包含 Debug/Release、普通与 GC 压力执行入口。

仍未闭合：仍未证明所有日期文本语法、历法/文化组合、全部精度/溢出组合或各平台时间来源；本轮固定 CoreCLR 8.0.22 观察不能替代其他 .NET/Mono 版本。

### NUM-12 — 时区与日历

TimeZoneInfo、本地/DST歧义和无效时间、系统时区库、Calendar/非公历及平台差异

dev36 推进（未整条关闭）：新增 Unix TZif 系统时区的限定读取/转换 profile，涵盖本地缓存、查找、固定偏移自定义时区、DST 缺口/重叠、偏移与转换、保留的 POSIX 未来规则，以及 ThaiBuddhist/Korean/Taiwan/Japanese 四个独立太阳历的范围、纪元、日期部件、闰年、算术、两位年份、Clone/ReadOnly。

仍未闭合：其他非公历、文化默认/可选日历和日本纪元名称解析仍开放；日本纪元与默认两位年份截点是固定版本数据。非平凡 AdjustmentRule 对象、带规则的自定义时区、系统时区本地化名称、完整系统枚举/ID 映射、Windows 注册表及跨平台执行矩阵未闭合。

### NUM-13 — 常用标量值类库

Guid、Random/Random.Shared、Uri/Version/Enum完整API、StringBuilder容量/格式、BitConverter/BinaryPrimitives

### COL-05 — List和Dictionary完整契约

所有接口/重载、comparer、枚举失效规则、容量、碰撞/扩容、null/value类型和性能

### COL-06 — 其他常用集合

HashSet/SortedSet/SortedDictionary/Queue/Stack/LinkedList/PriorityQueue及非泛型集合、观察集合

历史 dev35 推进（未整条关闭）：BitArray constructors, packed values, length/index operations, logical operations, shifts, cloning, supported CopyTo representations and enumerator invalidation now execute with bounded atomic updates and selected reflection/composition evidence. This does not close all remaining collections, observable collections, or every inherited/reflection contract.

### COL-07 — 并发与不可变集合

ConcurrentDictionary/Queue/Bag/Stack/BlockingCollection、Immutable/Frozen集合的真实线程/持久化语义

### COL-10 — Comparer和EqualityComparer全套

string文化默认比较、nullable/enum/boxed/non-generic/custom比较器、身份缓存、版本特殊化和不一致比较器异常

### COL-11 — 表达式树与IQueryable

Expression节点/访问器/编译或解释、闭包/提升/nullability、query provider协议与真实执行

### COL-12 — PLINQ与并行算法

分区、顺序/merge策略、取消/异常聚合、调度与真正CPU并行性能，不能由串行Enumerable代替

### IO-01 — 同步IO全错误和生命周期

共享模式、权限、异常类型、短读写、偏移、Flush、seek、路径边界与Dispose/GC/宿主销毁竞态

### IO-02 — 真正异步IO

OS异步文件/网络等待、取消、超时、线程池/IO completion集成，避免后台线程伪称完成端口

### IO-03 — 文件系统平台矩阵

Windows/Unix路径、大小写、symlink/reparse、锁、timestamp、rename/delete、枚举和FileSystemWatcher

### IO-04 — 编码与fallback全套

增量Encoder/Decoder、部分多字节、BOM、strict/replacement、自定义fallback和其他code pages

历史 dev35 推进（未整条关闭）：Selected modern Encoding/Encoder/Decoder Span and pointer conversions now share the existing state/fallback machinery, including incremental input, bounded output, aliasing, strict failures and retry/state preservation. Independent observations cover the declared builtin encoding profile; arbitrary guest codec implementations and all code pages remain outside this closure.

### IO-05 — Sockets与DNS

TCP/UDP/Unix socket、DNS、IPv4/v6、选项、poll/select、取消/半关闭/超时/错误映射

### IO-06 — HTTP客户端

HTTP协议、连接池/重用、代理、重定向、解压、取消/超时与流式响应；明确可支持的协议版本

### IO-07 — TLS与证书

平台TLS或经审计实现、证书链/主机名/信任库、ALPN、取消与资源生命周期；std-only约束下设计明确native边界

### IO-09 — Environment和Process

进程/环境变量/工作目录/退出/标准流、OS权限和不支持平台的明确行为

### IO-10 — 其他系统服务

命名管道、共享内存、内存映射、注册表/服务/事件日志、平台特定功能按产品profile验收

### SER-01 — 反射类型和成员完整性

开放泛型/泛型参数/约束、属性/事件/构造器、default值、BindingFlags/Binder/继承与全部intrinsic成员

历史 dev35 推进（未整条关闭）：Selected BCL types now use pinned public constructor/method/property and parameter metadata with inherited discovery and actual reflection invocation. Incomplete nonpublic queries explicitly refuse. Complete intrinsic/event/generic reflection and all metadata combinations remain open.

### SER-02 — 反射调用与委托创建

参数转换/optional/default/ref/out、TargetInvocationException、CreateDelegate与非public访问profile

历史 dev35 推进（未整条关闭）：Type-based Activator uses real constructor candidates and the reflection binder/invoker for exact/assignable/widening selection, optional/Missing/params, ref/out, target exceptions, builtin/guest types and actual Binder callbacks including void ReorderArgumentArray. Assembly/remoting activation, complete delegate creation and all nonpublic/binder combinations remain open.

### SER-04 — Reflection.Emit与DynamicMethod

动态程序集/ILGenerator/验证、泛型/异常/locals/labels、生命周期和调用，或明确禁用profile

### SER-05 — DLR和dynamic

CallSite、runtime binder、动态成员/转换/运算符、缓存与错误；编译dynamic成功不等于可执行

### SER-06 — JSON

System.Text.Json或明确兼容子集、对象/集合/引用/自定义converter、UTF8流、版本选项与安全预算

dev36 推进（未整条关闭）：JSON 的 DateTime 带数字偏移输入通过实际本地时区转换，保留重复本地时刻的 DST 身份；本地 DateTime 输出使用实际偏移，缺省偏移的 DateTimeOffset 输入使用本地时区。新增独立日期标量组合语料，并把既有 json/json_graph 回归列入最终 gate。

仍未闭合：推进仅限日期时间标量的时区语义；未据此声明完整 System.Text.Json、全部 converter/流式 UTF-8/选项/引用图或安全预算闭合。

### SER-07 — XML与数据契约

XmlReader/Writer/Serializer/DataContract选择、schema/namespace、流式边界与实体扩张策略

### SER-09 — 密码学与安全随机

RandomNumberGenerator、Hash/HMAC、对称/非对称算法、密钥生命周期和平台密码学provider；不能用非安全Random替代

### NAT-01 — C ABI生命周期和线程契约

runtime/object/state句柄代次、双释放/错域、重入、销毁竞态、错误缓冲与并发外部调用具备稳定文档和压力测试

### NAT-02 — PInvoke完整标量ABI

float/double、返回值、寄存器/栈传参、cdecl/stdcall等与32/64位/ARM64平台差分

### NAT-03 — struct布局和传值

Sequential/Explicit/Pack/offset、nested/unions、padding/alignment、blittable和非blittable调用与返回

### NAT-04 — 数组与字符串封送

in/out/ref arrays、大小参数、字符集/ANSI平台规则、返回字符串、内存所有权和allocator配对

### NAT-05 — 原生回调与反向PInvoke

delegate trampoline、线程attachment、GC保活、异常边界、卸载/释放后调用与同线程重入

### NAT-06 — SafeHandle与自定义marshaler

PInvoke期间保活、SetLastError/PreserveSig=false、自定义MarshalAs与异常/清理路径

### NAT-07 — 阻塞native调用释放执行权

release/reacquire domain时参数pinning/root/堆访问规则健全，跨线程回调不死锁

### NAT-08 — 动态库解析和符号策略

搜索路径、进程/插件符号、加载/卸载/符号版本、缺失库和错误码按平台验收

### NAT-09 — COM和平台互操作

COM对象身份/引用计数/apartment/marshaling与WinRT等按Windows profile分开实现和验证

### UNITY-01 — 真实Editor和Player基线

在目标Unity版本中导入native插件、加载DLL、执行生命周期与退出；保存Editor/Player日志和构建产物

### UNITY-02 — UnityEngine/UnityEditor绑定

基于真实引擎API建立签名/类型/结构体/enum/属性/事件绑定与版本映射，明确主线程限制

### UNITY-03 — 主线程调度与PlayerLoop

async continuation/SC、Update/FixedUpdate/LateUpdate阶段、跨线程回调和停止/销毁时清理

### UNITY-04 — Unity对象身份和销毁语义

Component/GameObject/UnityEngine.Object身份、native实例复用、destroyed fake-null、GC与引擎生命周期交叉

### UNITY-05 — 完整协程协议

nested IEnumerator、WaitForSeconds/Realtime/FixedUpdate/EndOfFrame/AsyncOperation、取消和异常/Dispose

### UNITY-06 — 序列化与Inspector

SerializeField/SerializeReference、场景/prefab/引用图、属性drawer策略、域重载与版本迁移真实验收

### UNITY-07 — 场景/组件/资源API

AddComponent/GetComponent、scene切换、Asset/Addressables/资源释放与异步加载按实际项目覆盖

### UNITY-08 — 热重载与状态恢复

程序集更换、schema兼容/失败回滚、活跃Task/线程/委托/引擎引用迁移和旧域卸载

### UNITY-09 — IL2CPP与裁剪构建

真实IL2CPP宿主、link.xml/AOT保留、reverse callback、iOS __Internal、Android native打包与架构设置

### UNITY-10 — Unity跨平台CI

至少目标Windows/macOS/Linux与移动设备的真实Editor批处理/Player smoke、压力和退出验证

### UNITY-11 — 替换Unity内建Mono/IL2CPP

若产品目标包含替换内建脚本运行时，需要Unity私有ABI/引擎协作；当前附加解释器不能宣称具备此能力

### JIT-01 — 解释执行性能基线

启动/装载/首次调用/稳态/分配/GC/线程handoff/IO延迟按真实脚本和独立CLR比较，设可接受预算

### JIT-02 — 执行热点分析和缓存

调用分派/签名/field access/解码缓存需要profile证据，避免类型/版本失效和缓存无限增长

### JIT-07 — AOT和代码缓存

架构/程序集身份/版本相关cache、重定位、裁剪、泛型实例和失效策略，可重复构建和真实运行

### JIT-08 — 性能回归门

容量扩展、哈希碰撞、数值大输入、队列压力、长时间GC/泄漏、p95/p99预算进入自动门禁

### DBG-01 — Portable PDB和源码定位

sequence points、文档校验、async/iterator方法映射、源行与IL位置用于异常和调试

### DBG-02 — 调试器协议

breakpoint/step/暂停/继续、变量/调用栈、线程与任务视图及GC安全调试求值

### DBG-03 — 错误栈与崩溃定位

managed/native跨层栈、inner/async链、类型/方法/IL offset、结构化日志和稳定错误分类

### DBG-04 — 运行时诊断事件

GC/分配/线程/锁/任务/装载事件、低开销开关、死锁/饥饿和资源占用观测

### DBG-05 — Profiler与dump工具

采样/堆快照/线程dump、调用图与泄漏保留链；若对接现有.NET协议需真实兼容测试

### DBG-06 — 模块边界与代码审查

intrinsic路由/类型/默认值/接口/根声明有统一审查清单，减少新类型只补一个调用入口的遗漏

### DBG-07 — 文档和支持矩阵生成

machine-readable清单、API及测试映射、历史差异和当前hash自动验证，无过时的未实现声明

### PLAT-03 — 差分、属性和模糊测试

系统生成IL/元数据/数值/异常/线程组合，以独立CLR/规范为参考，禁止运行时自生成oracle

### PLAT-04 — Windows x64/ARM64

动态加载/ABI/路径/编码/线程/GC/原生宿主和Unity实际执行证据

### PLAT-05 — macOS x64/ARM64

dylib/rpath、签名/arm ABI、线程/文件系统、真实Unity Editor/Player验证

### PLAT-06 — Linux ARM64和其他目标

实际硬件/可靠模拟器运行，不能把交叉编译通过当执行验证

### PLAT-07 — Android和iOS

架构/NDK/设备权限、AOT/解释政策、__Internal、应用生命周期与真机验收

### PLAT-08 — WebGL/Wasm

无原生线程或动态库时的明确profile、内存限制/异步宿主桥、实际浏览器执行

### PLAT-09 — 持续集成和发布门禁

版本矩阵自动化、长时压力、失败产物、变更审查、许可证与完整来源记录

### PLAT-10 — 二进制与API版本兼容

Rust公共API/Native ABI升级政策、C# wrapper与旧guest回归、导出集合和构建元数据精确校验

### PLAT-11 — 安全边界与服务化隔离

如果接收不可信程序集，需进程隔离、IO/网络能力控制、CPU/内存限额与完整输入验证；当前不得宣称沙箱

### SDK-01 — 标准BCL程序集执行与转发

决定内置intrinsic与真实托管类库的边界，正确实现runtime internal calls并建立无假成功的可用类库集合

历史 dev35 推进（未整条关闭）：Explicit host selection can execute actual Microsoft framework implementation/facade IL and type forwarding with exact Default identity, binding freeze, redirects and custom/collectible consumer contexts. Reference-only images and intrinsic CoreLib replacement reject; unknown internal calls do not silently fall back by name. Additional BCL dependency closures/internal calls and full CoreLib compatibility remain open.

### SDK-02 — C#/F#/VB编译器和SDK

若交付可独立编译源代码的完整dotnet工具链，需编译器/SDK集成、语言服务和版本选择；当前是执行已编译DLL

### SDK-03 — MSBuild和NuGet工具链

restore/build/publish、包解析/RID/引用资产、任务插件、离线缓存和可重现锁定

### SDK-04 — ASP.NET和服务框架

HTTP服务、DI/配置/日志/hosting、线程/网络/反射依赖及真实服务负载需另立工作负载验收

### SDK-05 — 桌面UI和跨平台UI工作负载

WPF/WinForms/MAUI/WinUI等平台库和native依赖，不能由核心CLR实现自动推导支持

### SDK-06 — 数据与第三方包生态

ADO.NET/数据库provider/ORM、测试框架、常用NuGet/Unity包逐包验证和依赖闭包覆盖

### SDK-07 — 旧系统专属工作负载

完整Framework/AppDomain/remoting/COM+/WCF等按真实需求选择；将平台不适用与尚未实现分别报告
