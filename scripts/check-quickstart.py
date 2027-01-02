"""Check documented entry points, workspace metadata, stability contract, ADR range, C-FFI count, and platform tiers/statuses against workspace sources."""
from pathlib import Path
import sys

_SCRIPTS_DIR = str(Path(__file__).resolve().parent)
if _SCRIPTS_DIR not in sys.path:
    sys.path.insert(0, _SCRIPTS_DIR)

from quickstart import (  # noqa: E402,F401
    ADR_FILENAME_PATTERN,
    ADR_RANGE_PATTERN,
    ADR_STATUS_HEADING,
    CFFI_COUNT_PATTERN,
    EXPECTED_PLATFORM_TIERS,
    HISTORICAL_MARKERS,
    ISSUE_STATUS_LINE,
    MEMBER_COUNT_PATTERN,
    PLATFORM_PATTERNS,
    PUBLISHABLE_COUNT_PATTERN,
    SCRATCH_IGNORED_DIRS,
    STABILITY_BULLET_CRATE,
    STABILITY_PRIV_HEADING,
    STABILITY_PUB_HEADING,
    STABILITY_TABLE_CRATE,
    STATUS_PATTERN,
    TIER_PATTERN,
    TOOLING_HMOS_STATUS,
    VALID_TRIAGE_STATUSES,
    check_active_scratch,
    check_adr_range,
    check_adr_status_sections,
    check_agent_tooling_docs,
    check_c_ffi_symbol_count,
    check_docs,
    check_docs_detailed,
    check_historical_facade,
    check_platform_statuses,
    check_stability_doc,
    check_workspace_metadata,
    count_c_ffi_prototypes,
    find_esp32_compile_error_files,
    find_tier_column,
    load_workspace_packages,
    parse_table,
    parse_table_with_header,
    platform_key,
    platform_statuses,
    strip_rust_comments,
)


def main():
    root = Path(__file__).resolve().parents[1]
    packages = load_workspace_packages(root)
    platforms, entry, (pub_count, priv_count), (min_adr, max_adr), ffi_count = (
        check_docs_detailed(root, packages)
    )
    print(f"平台状态与维护分级与能力矩阵一致（{platforms} 项）")
    print(f"稳定度契约与 Cargo 元数据一致（{pub_count} 可发布 + {priv_count} 内部包）")
    if min_adr and max_adr:
        print(f"ADR 范围一致（ADR-{min_adr:04d} – ADR-{max_adr:04d}），C-FFI 原型一致（{ffi_count} 个）")
    else:
        print(f"C-FFI 原型一致（{ffi_count} 个）")
    print("快速开始与包体入口一致", *entry)


if __name__ == "__main__":
    main()
