# 代码覆盖率采集与门禁指南（`cargo-llvm-cov`）

Ironside 通过 [`cargo-llvm-cov`](https://github.com/taiki-e/cargo-llvm-cov) 在 CI（`.github/workflows/nightly.yml` 的 `coverage` Job）与本机统一采集全工作区行覆盖率、函数覆盖率与区域覆盖率，覆盖包含无头 GPU 渲染器在内的全部 22 个 Crate。

## 一次性安装（本机）

```bash
rustup component add llvm-tools-preview
cargo install cargo-llvm-cov --locked
```

> 在无物理显卡的 Linux 环境或容器中运行无头 GPU 测试前，需安装软件 Vulkan 驱动（与 CI 一致）：
> `sudo apt-get update && sudo apt-get install -y mesa-vulkan-drivers libvulkan1`

## 常用本机复现命令

```bash
# 1. 运行全工作区测试并在终端输出按文件与总计覆盖率摘要（与 CI 口径一致）
cargo llvm-cov --workspace --locked --summary-only

# 2. 导出 LCOV 文件与 JSON 汇总（供 IDE 插件或脚本分析）
cargo llvm-cov --workspace --locked --no-report
cargo llvm-cov report --lcov --output-path lcov.info
cargo llvm-cov report --json --summary-only --output-path coverage-summary.json

# 3. 生成可交互 HTML 报告并自动打开浏览器查看未覆盖行
cargo llvm-cov --workspace --locked --html --open

# 4. 覆盖阶段 2 可选特性（HTTP / OTel / SQLite / WASM 沙箱）
cargo llvm-cov -p ironside-protocol --features "http,otel,otel-otlp" --locked --summary-only
cargo llvm-cov -p ironside-kernel --features "sqlite-store,async-handle" --locked --summary-only
cargo llvm-cov -p ironside-plugins --features wasm-sandbox --locked --summary-only
```

## CI 覆盖率门禁约定

`.github/workflows/nightly.yml` 中的 `coverage` Job 会：

1. 在安装 `llvm-tools-preview`、`cargo-llvm-cov` 与 Mesa Lavapipe 软件 Vulkan 驱动后采集全工作区测试覆盖率；
2. 将总行覆盖率、函数覆盖率、区域覆盖率与明细表写入 **GitHub Actions Job Summary**；
3. 上传 `rust-coverage-lcov` 产物（包含 `lcov.info` 与 `coverage-summary.json`，保留 14 天）；
4. 执行两级基线校验：**60% 行覆盖率硬底线**（低于则阻断 CI）与 **75% 目标基线告警**（`::warning::` 提示，待稳定后可按需逐步调高硬底线）。
