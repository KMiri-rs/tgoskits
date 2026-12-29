# 在 KMiri 上运行 StarryOS

从 KMiri 聚合仓库根目录执行，每次启动一个独立内核。

```sh
make -C kmiri starryos TEST=check
make -C kmiri starryos TEST=check-axtest
make -C kmiri starryos TEST=axtest-alloc
make -C kmiri starryos TEST=axtest-smp-alloc
make -C kmiri starryos TEST=pid1-fault
make -C kmiri starryos TEST=pid1-exit-thread
```

默认用例为 `pid1-fault`。依赖聚合仓库的 Rust 工具链、`rustc-dev`、`rust-src`、
`llvm-tools-preview`、`riscv64gc-unknown-none-elf`、libclang、GNU cpio、
GNU timeout、Python 3.11 以上和 `riscv64-linux-musl-gcc`。交叉工具链可安装在
PATH 或 `tgoskits/target/riscv64-linux-musl-cross/bin`。默认从相邻的
`kmiri` 仓库编译解释器，已有对应版本时可设置 `KMIRI_BIN_DIR` 指向含
`miri` 和 `cargo-miri` 的绝对路径。可用 `KMIRI_TIMEOUT` 覆盖运行超时（单位为秒）。
日志在 `tgoskits/target/kmiri-starry/<用例>.log`。

## 内核白盒测试

`check-axtest` 对独立目标 `starry-kernel --test axtest_kernel` 做类型检查。
`axtest-*` 用 `cargo miri test` 启动该目标，保留 `harness = false`，
启用 `axtest` 特性和 `cfg(axtest)`。内核解包 newc 归档，默认建立内存根。
通常使用空归档。选中 `exec_snapshot_failure_is_fatal_instead_of_a_recoverable_success`
时，脚本把 `pid1-exit-thread` 的静态 ELF 放在 `/sbin/init`，供原测试调用
`do_execve`。用例在系统调用边界检查快照失败，不执行用户指令。
主核完成初始化后，测试入口初始化内核服务，
根据启动参数从[名单](axtest-cases.txt)选择模块与函数名，再由原执行器从链接段查找测试。

```sh
make -C kmiri starryos TEST=axtest-objects
make -C kmiri starryos TEST=axtest-pipe-wait
make -C kmiri starryos TEST=axtest-cow CASE=forked_split_thp_write_copies_only_faulting_subpage
make -C kmiri starryos TEST=axtest-vma CASE=ordered_iteration_does_not_retain_unvisited_snapshots
```

| TEST | 选中数 | 范围 |
| --- | ---: | --- |
| `axtest-alloc` | 2 | 单核分配审计 |
| `axtest-vma` | 15 | 可拆成 `axtest-vma-edit`（5）、`axtest-vma-range`（6）、`axtest-vma-search`（2）、`axtest-vma-stress`（2） |
| `axtest-index` | 5 | COW 与共享页面索引 |
| `axtest-objects` | 8 | 页面对象与映射生命周期 |
| `axtest-placement` | 3 | 地址选择 |
| `axtest-frames` | 2 | 页帧清零与线性映射 |
| `axtest-phase1` | 35 | 同一次内核启动选择以上六组 |
| `axtest-cow` | 34 | `cow-fault`（9）、`cow-rollback`（11）、`cow-move`（2）和 `cow-huge`（12） |
| `axtest-cow-huge` | 12 | `cow-huge-map`（5）、`cow-huge-split`（4）、`cow-huge-write`（3） |
| `axtest-shared` | 7 | 共享映射 |
| `axtest-fd` | 16 | 描述符表、关闭和所有权 |
| `axtest-pipe` | 20 | `pipe-io`（7）、`pipe-wait`（7）、`pipe-reopen`（6） |
| `axtest-phase2` | 77 | COW、共享映射、描述符与管道，含上述大页子组 |
| `axtest-aspace` | 9 | 映射发布、TLB 确认和回滚 |
| `axtest-lifecycle` | 21 | `lifecycle-active`（6）、`lifecycle-fault`（4）、`lifecycle-reclaim`（7）、`lifecycle-tag`（4） |
| `axtest-process` | 28 | `process-id`（10）、`process-topology`（10）、`process-state`（8） |
| `axtest-thread` | 13 | `thread-sched`（10）、`thread-switch`（3） |
| `axtest-syscall` | 18 | `syscall-fs`（5）、`syscall-mount`（6）、`syscall-task`（7） |
| `axtest-phase3` | 89 | 地址空间、进程、线程与系统调用，地址选择仍归第一阶段 |
| `axtest-epoll` | 7 | 嵌套监听、锁外析构、延迟唤醒 |
| `axtest-futex` | 24 | `futex-core`（10）、`futex-repark`（10）、`futex-deadline`（3）、`futex-syscall`（1） |
| `axtest-timer` | 15 | `timer-interval`（7）、`timer-posix`（7）、`timer-fd`（1） |
| `axtest-pseudofs` | 13 | `pseudofs-proc`（6）、`pseudofs-dev`（5）、`pseudofs-usb`（2） |
| `axtest-phase4` | 59 | 等待与唤醒、定时器、伪文件系统 |
| `axtest-access` / `axtest-swap` / `axtest-advice` | 2 / 3 / 2 | 内存访问、压缩换页、大页策略 |
| `axtest-mutation` / `axtest-page-cache` | 9 / 3 | 映射变更、文件后端和页表锁 |
| `axtest-drm` | 17 | `drm-event`（5）、`drm-lock`（6）、`drm-sync`（4）、`drm-wait`（2） |
| `axtest-ebpf` / `axtest-perf` / `axtest-hooks` | 5 / 5 / 4 | 探针、性能事件、共享内存、stop_machine、tracepoint、vsock |
| `axtest-block` | 7 | 块运行时 6 项及可写 ext4 重新挂载 |
| `axtest-phase5` | 57 | 上述第五阶段各组，同次启动使用块设备根 |
| `axtest-smp-alloc` / `axtest-smp-mm` / `axtest-smp-idle` | 1 / 1 / 1 | 跨核分配审计、地址空间快照、空闲核活动地址空间 |
| `axtest-smp-perf` / `axtest-smp-text` | 2 / 1 | perf 组事件同步、内核文本映射与别名写入 |
| `axtest-phase6` 或 `axtest-smp` | 6 | 双核，建议按以上五组分别运行 |

第六阶段自动选择 `SMP=2`，解释器在 MIR 基本块之间按 0.01 的概率切换 CPU，
种子为 0。双核编译产物存入 `target/kmiri-starry/smp2`，日志目录不变。
校验器要求运行时确认两个 CPU 已就绪，且 CPU 1 至少处理一次 IPI。
文本组额外依赖 `riscv64-linux-musl-objcopy`。脚本交叉编译与测试共用的目标函数，
内核在真实 RX 映射上检查临时 RW 别名写入、读回、恢复与映射属性。函数调用执行 MIR，
不执行 RISC-V 指令。当前只支持单页文本修补。

选中块运行时或可写重新挂载用例时，需安装 e2fsprogs 的 `mke2fs`。
脚本在本次启动的临时目录中生成 MBR 镜像，由内核从 initramfs 读取。
单队列软件块设备通过原有块运行时提交和回收请求，使用软件通知完成，
不访问宿主块设备。LBA 8 到 71 用于写入和恢复，ext4 从 LBA 72 开始。
校验器要求内核选择块设备根，拒绝跳过读写和缺少实际完成记录的结果。

每行名单记录阶段、分组、模块路径和函数名。子组同样使用 `axtest-` 前缀。
建议分组启动，按阶段选择会在同一内核中连续执行，耗时与内存峰值可能增加。

`CASE` 只接受组内唯一的完整函数名，空匹配和歧义会在启动前报错。
跨核审计只列入双核组，避免在单核上提前返回。VMA 和页面索引包含长循环，
`phase1`、`vma`、`vma-stress`、`vma-search`、`index` 和第二至第五阶段各入口默认超时 14400 秒，
其他入口为 600 秒。命中 `futex-deadline` 中的用例时，每个 MIR 基本块推进
32 ns，其他运行沿用 1 ns。内核中的超时值保持不变。单项日志名为 `<TEST>-<CASE>.log`。

`verify_axtest.py` 按名单核对启动顺序、KTAP 计划、每个函数的具名成功记录、
汇总和 `AXTEST_SUITE_OK`。解释器必须以状态 0 退出。未执行、跳过或重复执行
选中的用例都会失败。

## PID 1 系统测试

运行器交叉编译 [StarryOS 系统测试](../../../test-suit/starryos/qemu/standard)
中该用例的 `init/src/main.c`，打包为 newc 归档，再运行
`cargo miri run -p starryos --bin starryos`。没有启用 axtest。
`miri_start` 只负责接入 [ArceOS KMiri 板](../../arceos/kmiri/README.md)。
原有 `ax_runtime::rust_main` 完成分配器、地址空间、调度、中断、设备探测和
内存根文件系统初始化。StarryOS 的 `main` 和 `init_candidates` 负责挂载伪文件系统、
加载 ELF、建立用户栈、创建并调度 PID 1。

KMiri 在 RISC-V 返回用户态的位置使用 `kern_miri_user_step`。解释器根据
用例目录的 `kmiri.steps.toml` 驱动用户行为。系统调用返回值、缺页处理、
信号及最终退出码由内核决定。C 程序中的 libc 初始化和 puts 不会执行。
修改用例时须同步检查脚本，原始指令行为仍需用 QEMU 验证。

| 用例 | 用户操作 | 原始用例要求的 PID 1 终止状态 |
| --- | --- | --- |
| `pid1-fault` | 匿名映射一页 PROT_NONE，确认 getpid() 为 1，再写一个字节 | `0x0000008b` |
| `pid1-exit-thread` | 确认 getpid() 为 1，执行 exit(37) | `0x00002500` |

两个用例都期待内核在最后一个 init 线程退出时 panic。运行器按顺序核对启动、
ELF 装载、PID 1 激活及用户事件，并读取原 `qemu-riscv64.toml` 的成功与失败
表达式。超时、未定义行为和解释器错误均为失败。

## 适配边界

* 默认单 hart，第六阶段使用双 hart。使用解释器的时钟、定时器、输出控制台、
  32 MiB 物理池和连续任务栈。没有串口 TTY、硬件磁盘、网卡、GPU 或其他 MMIO 设备。
* `page_table = false` 关闭 KMiri 自身的四级硬件模型。内核仍建立 RISC-V Sv39
  页表。板级内存恒等映射，用户访问依据当前根逐级检查权限，缺页交回 StarryOS。
  不模拟缓存和 ASID。用户脚本的成功访问目前只支持单页恒等映射。
  内核的 nofault 用户同步字操作可翻译非恒等映射并检查读写权限。内核读写用户缓冲区时
  分页翻译，缺页由原内核处理。用户脚本和完整用户程序的执行范围不变。
* 解释器没有原生帧指针、跳转指令修补及 C 可变参数调用。信号返回页按原指令
  编码提供，原生静态键修补和模块打印回调初始化只在硬件路径执行。
* 两个用例不能代表整个 system、OpenRC 或多核套件。
