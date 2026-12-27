# 在 KMiri 上启动 ArceOS

在聚合仓库根目录执行 `make -C kmiri arceos` 即可启动内核并实时查看日志。在 `kmiri/` 内可直接执行 `make arceos`。追加 `ARCEOS_MODE=check` 进行类型检查，或用 `ARCEOS_MODE=stacked`、`ARCEOS_MODE=tree`、`ARCEOS_MODE=uaf` 分别运行下文的单项回归。

从 KMiri 聚合仓库根目录运行。板级脚本继承聚合仓库的 `rust-toolchain.toml`，无需单独设置 `RUSTUP_TOOLCHAIN`。需要相邻的 `kmiri/` 源码、`nightly-2026-11-16` 的 rustc-dev、rust-src、llvm-tools-preview 和 `riscv64imac-unknown-none-elf` 目标。TGOSKits 的 xtask 没有 KMiri 后端，板级程序使用独立 Cargo 工作区。脚本在 TGOSKits 的 target 下构建优化版解释器及 cargo-miri，不覆盖已安装的 Miri。已有同版本的两个二进制时可指定绝对路径 `KMIRI_BIN_DIR`。

```bash
board=tgoskits/os/arceos/kmiri
"$board/run.sh" check
"$board/run.sh"
MIRIFLAGS=-Zmiri-tree-borrows "$board/run.sh"
"$board/run.sh" --features check-uaf
```

默认启用 Stacked Borrows，种子为 0，使用 permissive provenance 支持内核的整数地址转换。正例应依次看到以下输出，并以 0 退出。输出中的时间和任务编号会随构建变化。

```text
Primary CPU 0 init OK.
ArceOS KMiri: application entered
ArceOS KMiri: worker running
ArceOS KMiri: worker woke
ArceOS KMiri: application passed
```

最后一条命令是独立反例。进入应用后应以 1 退出，在 `read_volatile(stale)` 报告已释放对象的悬空指针，并指向 `drop(data)`。启动失败、超时等不能算反例通过。

可用以下命令分别检查启动日志顺序和退出码。脚本会覆盖外部 `MIRIFLAGS`，用 GNU `timeout` 将每次构建和运行合计限制在 15 分钟内。首次构建较慢时可设置 `BOOT_TIMEOUT=30m`。三个用例各自验证成功时脚本都返回 0，包括命中预期诊断的反例。

```bash
"$board/test-boot.sh" stacked
"$board/test-boot.sh" tree
"$board/test-boot.sh" uaf
```

## 运行 TGOSKits 的 Rust 内核用例

在聚合仓库根目录执行。构建 `ax-posix-api` 的绑定还需要可被 bindgen 找到的 libclang。运行脚本仅对本目标设置 Clang 的 RISC-V 三元组、指令集和 ABI。

```bash
make -C kmiri arceos TEST=list
make -C kmiri arceos TEST=task-sleep
make -C kmiri arceos TEST=task-kernel-timer,task-preempt-guard
make -C kmiri arceos TEST=cpu-capacity ARCEOS_MODE=tree
make -C kmiri arceos TEST=memtest ARCEOS_MODE=check
```

`TEST` 接受一个或多个逗号分隔的 ID。每次执行启动一次内核，同批用例按 [suite.toml](../../../test-suit/arceos/rust/suite.toml) 的顺序运行。重复或未支持的 ID 会报错。只有 `check` 做类型检查而不启动。套件默认超时 30 分钟，可用 `BOOT_TIMEOUT` 调整。省略 `TEST` 时保留下文的启动回归，`uaf` 只适用于该回归。

| ID | 单核上执行的检查 |
| --- | --- |
| `cpu-capacity` | 核对 HAL 与调度器的 CPU 数量和容量，在绑定的线程中读取拓扑 |
| `memtest` | 直接调用 ArceOS 的 memcpy，验证对齐、分配失败后的恢复。原用例在单核上跳过并行分配和跨核释放 |
| `task-affinity` | 八个线程绑定 CPU 0 并多次让出 CPU，单核不执行跨核迁移 |
| `task-executor` | 嵌套轮询、延迟唤醒、超时取消和线程间唤醒，使用内核互斥锁 |
| `task-kernel-timer` | 软硬定时器回调、重启、取消和回调执行期间的延迟回收 |
| `task-preempt-guard` | 验证嵌套抢占保护退出时实时任务的调度时机 |
| `task-sleep` | 过期、溢出、正常截止时间和相对睡眠 |

内核经 `rust_main → ax_app_entry → main` 调用 [原套件 runner](../../../test-suit/arceos/rust/src/runner.rs)，复用生成的用例表、断言、任务状态恢复和失败处理。脚本要求每个请求的 ID 都有 `ARCEOS_TEST_END ... status=pass`、数量一致、套件及应用都报告成功且正常退出。仅看到 `Primary CPU 0 init OK.` 不能判定测试通过。

QEMU 目标继续使用工具链 `std`。裸机 KMiri 的测试库用 `ax_std` 提供线程、时钟和输出，用 `alloc` 调用内核全局分配器。该路径不覆盖标准库启动、musl 和 pthread 兼容层。验证这些接口仍需运行原生套件。当前不支持整个 `general` 批次、C 组、设备组或 SMP。

## 启动路径

1. `miri_start` 读取启动表，绑定控制台和 CPU 0，注册中断入口。KMiri 不执行 someboot。板级代码创建可切回的启动上下文，在该栈上直接调用 `ax_runtime::rust_main(0, 0)`。第二个参数为 0 表示没有设备树。
2. 原始 `modules/axruntime/src/bootstrap.rs` 初始化每 CPU slab、日志、全局堆、调度器、时钟事件、定时器服务和延迟任务服务。板级代码选择 rdrive 的静态平台，运行时执行驱动注册、探测和串口选择。没有串口设备时，`NoSerialDevice` 表示继续使用 HAL 控制台。
3. 原生构造函数遍历完成后，运行时经 `ax_app_entry` 调用本板的 C ABI `main`。应用断言构造函数已执行一次。选择套件时进入上述 runner，默认启动回归则核对小对象、跨页扩容、数据保留与释放，再用 ax-task 创建工作线程。工作线程睡眠 2 毫秒，检查实际定时器中断和经过的虚拟时间。主线程等待 join 成功后返回，运行时经 `terminate` 排空输出并关机。
4. 应用通过标志仅在断言通过后设置。此前 panic 的关机路径返回非零值。新增验证放入应用入口，保留整个运行时初始化和退出路径。

## 机器契约

- 单核、无分页、无 TLS、无外接设备。RISC-V 目标提供数据布局。CPU 本地绑定、开关中断、等待、任务上下文和定时器使用抽象机器。未覆盖 SMP、页表、DMA、用户态、动态固件交接和可选文件系统或网络功能。
- `kmiri.toml` 的 Ram 是 32 MiB 固定池，CpuArea 和 BootStack 分别预留 1 MiB 和 4 MiB。调整地址时同步修改 `src/arch.rs`。普通任务使用运行时分配的真实堆栈，回收经 ax-alloc 的对象通知结束其上下文。
- KMiri 按同尺寸条目收集 `.percpu.init`、`.percpu.align`、`.driver.register` 和 `.init_array`。不同尺寸的每 CPU 存储按注册顺序和对齐重建偏移，保留 ax-percpu 的布局验证和原始初始化函数。模板对齐符号的差为 64 字节。静态文本边界仅供运行时登记，不能作为原生 ELF 或回溯证据。
- 共享代码中也修正了调度队列及当前任务的指针来源、slab 链表操作后的头部借用、IRQ 回调和构造函数 ABI。已知分配布局时，按 buddy 分配时请求的整块对齐定位 slab 头，避免探测后续页上的用户数据。未验证无布局信息的跨核释放路径。逐项理由见 `port-audit.toml`。

从聚合仓库运行 `python3 tool/port-neutral.py --kernel arceos`。提交到子仓库后运行 `python3 tool/port-audit.py --config tgoskits/os/arceos/kmiri/port-audit.toml`，后者只比较指定基点与 HEAD。
