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

## 启动路径

1. `miri_start` 读取启动表，绑定控制台和 CPU 0，注册中断入口。KMiri 不执行 someboot。板级代码创建可切回的启动上下文，在该栈上直接调用 `ax_runtime::rust_main(0, 0)`。第二个参数为 0 表示没有设备树。
2. 原始 `modules/axruntime/src/bootstrap.rs` 初始化每 CPU slab、日志、全局堆、调度器、时钟事件、定时器服务和延迟任务服务。板级代码选择 rdrive 的静态平台，运行时执行驱动注册、探测和串口选择。没有串口设备时，`NoSerialDevice` 表示继续使用 HAL 控制台。
3. 原生构造函数遍历完成后，运行时经 `ax_app_entry` 调用本板的 C ABI `main`。应用断言构造函数已执行一次，核对小对象、跨页扩容、数据保留与释放，再用 ax-task 创建工作线程。工作线程睡眠 2 毫秒，检查实际定时器中断和经过的虚拟时间。主线程等待 join 成功后返回，运行时经 `terminate` 排空输出并关机。
4. 应用通过标志仅在断言通过后设置。此前 panic 的关机路径返回非零值。新增验证放入应用入口，保留整个运行时初始化和退出路径。

## 机器契约

- 单核、无分页、无 TLS、无外接设备。RISC-V 目标提供数据布局。CPU 本地绑定、开关中断、等待、任务上下文和定时器使用抽象机器。未覆盖 SMP、页表、DMA、用户态、动态固件交接和可选文件系统或网络功能。
- `kmiri.toml` 的 Ram 是 32 MiB 固定池，CpuArea 和 BootStack 分别预留 1 MiB 和 4 MiB。调整地址时同步修改 `src/arch.rs`。普通任务使用运行时分配的真实堆栈，回收经 ax-alloc 的对象通知结束其上下文。
- KMiri 按同尺寸条目收集 `.percpu.init`、`.percpu.align`、`.driver.register` 和 `.init_array`。不同尺寸的每 CPU 存储按注册顺序和对齐重建偏移，保留 ax-percpu 的布局验证和原始初始化函数。模板对齐符号的差为 64 字节。静态文本边界仅供运行时登记，不能作为原生 ELF 或回溯证据。
- 共享代码中也修正了调度队列及当前任务的指针来源、slab 链表操作后的头部借用、IRQ 回调和构造函数 ABI。已知分配布局时，按 buddy 分配时请求的整块对齐定位 slab 头，避免探测后续页上的用户数据。未验证无布局信息的跨核释放路径。逐项理由见 `port-audit.toml`。

从聚合仓库运行 `python3 tool/port-neutral.py --kernel arceos`。提交到子仓库后运行 `python3 tool/port-audit.py --config tgoskits/os/arceos/kmiri/port-audit.toml`，后者只比较指定基点与 HEAD。
