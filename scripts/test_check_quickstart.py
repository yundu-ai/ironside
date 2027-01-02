import importlib.util
from pathlib import Path
import tempfile
import unittest

SCRIPT = Path(__file__).with_name("check-quickstart.py")
SPEC = importlib.util.spec_from_file_location("check_quickstart", SCRIPT)
checker = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(checker)

MATRIX = """# Matrix

Current Cargo workspace metadata: 3-member workspace with 1 publishable crate; local quick-start entry is ironside-ui / hello-rsx; the historical single-crate crates/ironside facade is not part of this workspace.

Maintenance Tier legend:
- **Tier 1**: release-blocking
- **Tier 2**: independent promotion
- **Tier 3**: protocol-stable / per-board certified

## 1. Platform Matrix

| Platform / Target | Status | Maintenance Tier | Rendering & Host Backend | Evidence |
| --- | --- | --- | --- | --- |
| macOS Desktop | **Verified** | **Tier 1** (Release-Blocking) | test | test |
| HarmonyOS (`platform-shells/harmonyos`) | **Partial** | **Tier 2** (Independent Promotion) | 2-symbol parity | test |
| Embedded MCU (`platform-shells/embedded/esp32`) | **Partial** | **Tier 3** (Per-Board Certified) | test | test |
| Web Browser / DOM Production Runner | **Unsupported** | **Out of Scope** | — | test |

## 2. Core Subsystem Matrix

| Declarative ABI | **Verified** | 2-symbol ABI | check-mobile-env (2 prototypes) |
| Historical only — the current 3-member workspace lacks the ironside facade. Use ironside-ui / hello-rsx for local builds. Single-Crate Facade (`crates/ironside`) | **Verified** | Archived | Archived |
"""

README = """# README

| Platform | Status | Tier | Renderer / Boundary |
| --- | --- | --- | --- |
| macOS | Verified | Tier 1 | test |
| HarmonyOS | Partial | Tier 2 | 2-symbol parity |
| Embedded MCU | Partial | Tier 3 | test |
| Web Browser / DOM Production | Unsupported | Out of Scope | test |

Historical note: the former single-crate `crates/ironside` facade is not part of the current 3-member workspace; use `ironside-ui` / `hello-rsx` for local builds.

A 3-crate Cargo workspace.

## Quick Start

```bash
cargo run -p ironside-ui --example hello-rsx --locked
```

1 publishable crate (`ironside-core`), while two workspace-only crates (`ironside-ui`, `ironside-xtask`) opt out via `publish = false`.

- [docs/adr/](docs/adr/): Architecture Decision Records (ADR-0001 – ADR-0003)
"""

README_ZH = """# 中文

| 平台 | 状态 | 维护分级 | Renderer / 架构边界 |
| --- | --- | --- | --- |
| macOS | Verified | Tier 1 | test |
| HarmonyOS | Partial | Tier 2 | 2 符号对齐 |
| Embedded MCU | Partial | Tier 3 | test |
| Web 浏览器端 / DOM 生产交付 | Unsupported | Out of Scope | test |

历史说明：早期单包 `crates/ironside` 门面不在当前 3 成员工作区内；本地构建请使用 `ironside-ui` 与 `hello-rsx` 示例。

按功能域组织的 3 包 Cargo Workspace。

## 快速开始

```bash
cargo run -p ironside-ui --example hello-rsx --locked
```

1 个可发布 crate（`ironside-core`），2 个工作区内部/门面 crate（`ironside-ui`、`ironside-xtask`）均通过 `publish = false` 自动跳过。

- [docs/adr/](docs/adr/)：架构决策记录（ADR-0001 ~ ADR-0003）
"""

STABILITY = """# Stability

20-free summary: 3-member workspace with 1 publishable crate.

## Publishable Workspace Crates (1 Crates across Tiers 1–3)

### Tier 1

| Crate | Layer | Stability Commitment |
| :--- | :---: | :--- |
| `ironside-core` | Layer 2 | core |

## Unpublished Internal / Application Facade Crates (`publish = false`, 2 Crates)

- `ironside-ui` — facade
- `ironside-xtask` — orchestrator
"""

BENCHMARKS = """# Benchmarks

```bash
cargo build --release -p ironside-ui --example hello-rsx --locked
```
"""

BRIDGE_H = """#ifndef IRONSIDE_BRIDGE_H
#define IRONSIDE_BRIDGE_H
#include <stddef.h>
#include <stdint.h>
#define IRONSIDE_COUNTED_BY(n)
#ifdef __cplusplus
extern "C" {
#endif
typedef void (*ironside_ignored_cb)(void *user_data);
/* int32_t ironside_commented_out(void); */
int32_t ironside_app_state(const void *handle);
int32_t ironside_app_text_input(
    void *handle,
    const uint8_t *IRONSIDE_COUNTED_BY(utf8_len) utf8_ptr,
    size_t utf8_len
);
#ifdef __cplusplus
}
#endif
#endif
"""

ESP32_STUB_RS = """fn main() {
    compile_error!("requires physical ESP32 target");
}
"""

HISTORICAL_NOTE = (
    "Historical note: the former single-crate `crates/ironside` facade is not part of "
    "the current 3-member workspace; use `ironside-ui` / `hello-rsx` for local builds.\n"
)


class QuickstartCheckTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        (self.root / "docs/adr").mkdir(parents=True)
        (self.root / "platform-shells/ios").mkdir(parents=True)
        (self.root / "platform-shells/embedded/esp32/bridge-esp-hal/src/bin").mkdir(parents=True)
        self.write("FEATURE_MATRIX.md", MATRIX)
        self.write("README.md", README)
        self.write("README.zh-CN.md", README_ZH)
        self.write("docs/STABILITY.md", STABILITY)
        self.write("docs/BENCHMARKS.md", BENCHMARKS)
        self.write("docs/adr/001-first.md", "# 001\n\n## 状态\n\n已批准\n")
        self.write("docs/adr/0003-latest.md", "# 0003\n\n## Status\n\nAccepted\n")
        self.write("platform-shells/ios/IronsideBridge.h", BRIDGE_H)
        self.write(
            "platform-shells/embedded/esp32/bridge-esp-hal/src/bin/esp32_bridge.rs",
            ESP32_STUB_RS,
        )
        self.packages = {
            "ironside-core": {"publish": ["crates-io"], "targets": []},
            "ironside-ui": {
                "publish": [],
                "targets": [{"kind": ["example"], "name": "hello-rsx"}],
            },
            "ironside-xtask": {"publish": [], "targets": []},
        }

    def write(self, name, text):
        (self.root / name).write_text(text, encoding="utf-8")

    def assertFails(self, needle):
        with self.assertRaises(SystemExit) as error:
            checker.check_docs(self.root, self.packages)
        self.assertIn(needle, str(error.exception))

    def test_valid_docs_pass(self):
        self.assertEqual(
            checker.check_docs(self.root, self.packages),
            (4, ("ironside-ui", "hello-rsx")),
        )

    def test_readme_status_drift_fails(self):
        for filename, text in (("README.md", README), ("README.zh-CN.md", README_ZH)):
            self.write(filename, text.replace("| HarmonyOS | Partial |", "| HarmonyOS | Scaffold |"))
            self.assertFails(
                f"{filename}: HarmonyOS 状态 Scaffold 与 FEATURE_MATRIX.md 不一致（矩阵为 Partial）"
            )
            self.write(filename, text)

    def test_readme_tier_drift_fails(self):
        self.write(
            "README.md",
            README.replace("| HarmonyOS | Partial | Tier 2 |", "| HarmonyOS | Partial | Tier 1 |"),
        )
        self.assertFails("README.md: HarmonyOS 维护分级 Tier 1 与 FEATURE_MATRIX.md 不一致（矩阵为 Tier 2）")

    def test_matrix_tier_contradiction_and_missing_tier_fails(self):
        self.write(
            "FEATURE_MATRIX.md",
            MATRIX.replace("**Tier 3** (Per-Board Certified)", "**Tier 1** (Per-Board Certified)"),
        )
        self.assertFails("与 ADR-0052 约定不符（应为 Tier 3）")

        self.write(
            "FEATURE_MATRIX.md",
            MATRIX.replace("**Out of Scope**", "**Tier 2**"),
        )
        self.assertFails("状态为 Unsupported，但维护分级为 Tier 2")

    def test_esp32_compile_error_marked_verified_fails(self):
        self.write(
            "FEATURE_MATRIX.md",
            MATRIX.replace(
                "| Embedded MCU (`platform-shells/embedded/esp32`) | **Partial** |",
                "| Embedded MCU (`platform-shells/embedded/esp32`) | **Verified** |",
            ),
        )
        self.assertFails("Embedded MCU 行不得标为 Verified")

    def test_missing_platform_row_fails(self):
        self.write("README.md", README.replace("| HarmonyOS | Partial | Tier 2 | 2-symbol parity |\n", ""))
        self.assertFails("README.md: 平台表缺少矩阵中的平台 HarmonyOS")

    def test_member_count_drift_fails(self):
        self.write("README.md", README.replace("A 3-crate Cargo workspace.", "A 4-crate Cargo workspace."))
        self.assertFails("README.md: 工作区成员数量应为 3，发现 [3, 4]")

    def test_publishable_count_drift_fails(self):
        self.write("FEATURE_MATRIX.md", MATRIX.replace("1 publishable crate", "2 publishable crates"))
        self.assertFails("FEATURE_MATRIX.md: 可发布 crate 数量应为 1，发现 [2]")

    def test_stability_doc_count_and_crate_list_drift_fails(self):
        self.write(
            "docs/STABILITY.md",
            STABILITY.replace("(1 Crates across Tiers 1–3)", "(2 Crates across Tiers 1–3)"),
        )
        self.assertFails("docs/STABILITY.md: 标题声明的可发布 crate 数量为 2，与 Cargo 元数据不一致（应为 1）")

        self.write(
            "docs/STABILITY.md",
            STABILITY.replace(
                "| `ironside-core` | Layer 2 | core |",
                "| `ironside-core` | Layer 2 | core |\n| `ironside` | Layer 5 | ghost |",
            ),
        )
        self.assertFails("docs/STABILITY.md: 可发布 crate 名单与 Cargo 元数据不一致（缺少 []，多余 ['ironside']）")

        self.write(
            "docs/STABILITY.md",
            STABILITY.replace("- `ironside-xtask` — orchestrator\n", ""),
        )
        self.assertFails(
            "docs/STABILITY.md: publish = false crate 名单与 Cargo 元数据不一致（缺少 ['ironside-xtask']，多余 []）"
        )

    def test_adr_range_drift_fails(self):
        self.write("README.md", README.replace("ADR-0001 – ADR-0003", "ADR-0001 – ADR-0002"))
        self.assertFails("README.md: ADR 编号范围 ADR-0001–ADR-0002 与 docs/adr/ 不一致（应为 ADR-0001–ADR-0003）")

        self.write("README.md", README)
        self.write("README.zh-CN.md", README_ZH.replace("ADR-0001 ~ ADR-0003", "ADR-0001 ~ ADR-0002"))
        self.assertFails("README.zh-CN.md: ADR 编号范围 ADR-0001–ADR-0002 与 docs/adr/ 不一致（应为 ADR-0001–ADR-0003）")

    def test_c_ffi_symbol_count_drift_fails(self):
        self.write("FEATURE_MATRIX.md", MATRIX.replace("2 prototypes", "1 prototypes"))
        self.assertFails("FEATURE_MATRIX.md: C-FFI 符号数量应为 2（源自 IronsideBridge.h），发现 [1, 2]")

        self.write("FEATURE_MATRIX.md", MATRIX)
        self.write("README.md", README.replace("2-symbol parity", "9-symbol parity"))
        self.assertFails("README.md: C-FFI 符号数量应为 2（源自 IronsideBridge.h），发现 [9]")

        self.write("README.md", README)
        self.write("README.zh-CN.md", README_ZH.replace("2 符号对齐", "5 符号对齐"))
        self.assertFails("README.zh-CN.md: C-FFI 符号数量应为 2（源自 IronsideBridge.h），发现 [5]")

    def test_example_entry_drift_fails(self):
        self.write(
            "README.md",
            README.replace(
                "cargo run -p ironside-ui --example hello-rsx --locked",
                "cargo run -p ironside-ui --example hello-missing --locked",
            ),
        )
        self.assertFails("README.md: 包或示例不存在")

    def test_historical_facade_drift_fails(self):
        self.write("README.md", README.replace(HISTORICAL_NOTE, ""))
        self.assertFails("README.md: 未说明历史单包 crates/ironside")

    def test_restored_ironside_facade_rejects_stale_historical_markers(self):
        packages = {
            "ironside-core": {"publish": ["crates-io"], "targets": []},
            "ironside": {
                "publish": ["crates-io"],
                "targets": [{"kind": ["example"], "name": "counter"}],
            },
            "ironside-ui": {"publish": [], "targets": []},
            "ironside-xtask": {"publish": [], "targets": []},
        }
        self.write(
            "FEATURE_MATRIX.md",
            MATRIX.replace("3-member workspace with 1 publishable crate", "4-member workspace with 2 publishable crates")
            .replace("3-member workspace", "4-member workspace"),
        )
        self.write(
            "README.md",
            README.replace(HISTORICAL_NOTE, "")
            .replace("3-crate", "4-crate")
            .replace("ironside-ui --example hello-rsx", "ironside --example counter")
            .replace("1 publishable crate (`ironside-core`)", "2 publishable crates (`ironside-core`, `ironside`)"),
        )
        self.write(
            "README.zh-CN.md",
            README_ZH.replace("历史说明：早期单包 `crates/ironside` 门面不在当前 3 成员工作区内；本地构建请使用 `ironside-ui` 与 `hello-rsx` 示例。\n", "")
            .replace("3 包", "4 包")
            .replace("ironside-ui --example hello-rsx", "ironside --example counter")
            .replace("1 个可发布 crate（`ironside-core`）", "2 个可发布 crate（`ironside-core`、`ironside`）"),
        )
        self.write(
            "docs/STABILITY.md",
            STABILITY.replace("3-member workspace with 1 publishable crate", "4-member workspace with 2 publishable crates")
            .replace("(1 Crates across Tiers 1–3)", "(2 Crates across Tiers 1–3)")
            .replace("| `ironside-core` | Layer 2 | core |", "| `ironside-core` | Layer 2 | core |\n| `ironside` | Layer 5 | entry |"),
        )
        self.write(
            "docs/BENCHMARKS.md",
            BENCHMARKS.replace("ironside-ui --example hello-rsx", "ironside --example counter"),
        )
        with self.assertRaises(SystemExit) as err:
            checker.check_docs(self.root, packages)
        self.assertIn("crates/ironside 已进入工作区，但文档仍标为历史单包", str(err.exception))

        self.write(
            "FEATURE_MATRIX.md",
            (self.root / "FEATURE_MATRIX.md")
            .read_text(encoding="utf-8")
            .replace("Historical only — ", ""),
        )
        self.assertEqual(
            checker.check_docs(self.root, packages),
            (4, ("ironside", "counter")),
        )

    def test_adr_missing_status_section_fails(self):
        self.write("docs/adr/0003-latest.md", "# 0003\n\nNo status heading here.\n")
        self.assertFails("以下 ADR 缺少 `## 状态` 或 `## Status` 小节: 0003-latest.md")

    def test_active_scratch_requires_spec_and_valid_status(self):
        feat = self.root / ".scratch/demo-feature/issues"
        feat.mkdir(parents=True)
        self.write(".scratch/demo-feature/issues/01-task.md", "# 01\n\n**Status:** done\n")
        self.assertFails(".scratch/demo-feature: 活跃 feature 目录缺少 spec.md")

        self.write(".scratch/demo-feature/spec.md", "# Spec\n")
        self.write(
            ".scratch/demo-feature/issues/01-task.md",
            "# 01\n\n**Status:** done（带自由文本）\n",
        )
        self.assertFails("非法 Status 值 `done（带自由文本）`")

        self.write(".scratch/demo-feature/issues/01-task.md", "# 01\n\n**Status:** done\n")
        self.assertEqual(
            checker.check_docs(self.root, self.packages),
            (4, ("ironside-ui", "hello-rsx")),
        )

    def test_agent_tooling_docs_drift_fails(self):
        (self.root / "docs/agents").mkdir(parents=True)
        self.write("docs/agents/xcode-tooling.md", "通过 9 符号 C-FFI 交互\n")
        self.assertFails("docs/agents/xcode-tooling.md: C-FFI 符号数量应为 2")

        self.write("docs/agents/xcode-tooling.md", "通过 2 符号 C-FFI 交互\n")
        self.write(
            "docs/agents/harmonyos-tooling.md",
            "`FEATURE_MATRIX.md` 中 HarmonyOS 状态为 `Verified`。\n",
        )
        self.assertFails(
            "docs/agents/harmonyos-tooling.md: HarmonyOS 状态 `Verified` 与 FEATURE_MATRIX.md 不一致（矩阵为 `Partial`）"
        )


if __name__ == "__main__":
    unittest.main()
