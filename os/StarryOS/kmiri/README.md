# 在 KMiri 单核板运行 StarryOS

从 KMiri 聚合仓库根目录执行，每次启动一个独立内核。

```sh
make -C kmiri starryos TEST=check
make -C kmiri starryos TEST=check-axtest
make -C kmiri starryos TEST=axtest-alloc
make -C kmiri starryos TEST=pid1-fault
make -C kmiri starryos TEST=pid1-exit-thread
```

默认用例为 `pid1-fault`。依赖聚合仓库的 Rust 工具链、`rustc-dev`、`rust-src`、
`llvm-tools-preview`、`riscv64gc-unknown-none-elf`、libclang、GNU cpio、
GNU timeout、Python 3.11 以上和 `riscv64-linux-musl-gcc`。交叉工具链可安装在
PATH 或 `tgoskits/target/riscv64-linux-musl-cross/bin`。默认从相邻的
`kmiri` 仓库编译解释器，已有对应版本时可设置 `KMIRI_BIN_DIR` 指向含
`miri` 和 `cargo-miri` 的绝对路径。运行超时 `KMIRI_TIMEOUT` 默认 600 秒。
日志在 `tgoskits/target/kmiri-starry/<用例>.log`。

## 内核白盒测试

`check-axtest` 对独立目标 `starry-kernel --test axtest_kernel` 做类型检查。
`axtest-alloc` 用 `cargo miri test` 启动该目标，保留 `harness = false`，
启用 `axtest` 特性和 `cfg(axtest)`。内核解包空 newc 归档并建立内存根，
无需编译用户 ELF。主核完成初始化后，测试入口初始化内核服务，
从链接段中按模块路径和函数名选择
[分配审计测试](../kernel/src/alloc_audit_axtest.rs) 的两项单核用例。
跨核用例在单核上会直接返回，因此未纳入名单。

`verify_axtest.py` 核对启动日志、KTAP 计划、两个函数各自的成功记录、
`AXTEST_SUMMARY pass=2 fail=0 skip=0 total=2` 和 `AXTEST_SUITE_OK`。
解释器必须以状态 0 退出。扩大范围时同步更新
[内核名单](../kernel/src/axtest_kernel.rs) 和校验器期望。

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

* 单 hart，保留内核 SMP 编译路径。使用解释器的时钟、定时器、输出控制台、
  32 MiB 物理池和连续任务栈。没有串口 TTY、磁盘、网卡、GPU 或其他 MMIO 设备。
* `page_table = false` 关闭 KMiri 自身的四级硬件模型。内核仍建立 RISC-V Sv39
  页表。板级内存恒等映射，用户访问依据当前根逐级检查权限，缺页交回 StarryOS。
  不模拟缓存和 ASID。成功访问目前只支持单页恒等映射，普通用户缓冲区、
  跨页复制和完整用户程序仍需扩展。
* 解释器没有原生帧指针、跳转指令修补及 C 可变参数调用。信号返回页按原指令
  编码提供，原生静态键修补和模块打印回调初始化只在硬件路径执行。
* 两个用例不能代表整个 system、OpenRC 或多核套件。
