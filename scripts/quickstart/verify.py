"""Verification routines for documented entry points, metadata, stability, ADRs, and C-FFI."""
import re

from .extract import (
    ADR_FILENAME_PATTERN,
    ADR_RANGE_PATTERN,
    ADR_STATUS_HEADING,
    CFFI_COUNT_PATTERN,
    EXPECTED_PLATFORM_TIERS,
    HISTORICAL_MARKERS,
    ISSUE_STATUS_LINE,
    MEMBER_COUNT_PATTERN,
    PUBLISHABLE_COUNT_PATTERN,
    SCRATCH_IGNORED_DIRS,
    STABILITY_BULLET_CRATE,
    STABILITY_PRIV_HEADING,
    STABILITY_PUB_HEADING,
    STABILITY_TABLE_CRATE,
    TOOLING_HMOS_STATUS,
    VALID_TRIAGE_STATUSES,
    count_c_ffi_prototypes,
    find_esp32_compile_error_files,
    find_tier_column,
    parse_table_with_header,
    platform_statuses,
)


def check_platform_statuses(root):
    matrix_text = (root / "FEATURE_MATRIX.md").read_text(encoding="utf-8")
    matrix_header, matrix_rows = parse_table_with_header(
        matrix_text, r"^\|\s*Platform / Target\s*\|"
    )
    if not matrix_rows:
        raise SystemExit("FEATURE_MATRIX.md: 缺少 Platform Matrix 平台表")
    matrix_tier_col = find_tier_column(matrix_header)
    if matrix_tier_col is None:
        raise SystemExit("FEATURE_MATRIX.md: Platform Matrix 缺少 Maintenance Tier（Tier 1/2/3）维护分级列")

    matrix, errors = platform_statuses(matrix_rows, "FEATURE_MATRIX.md", matrix_tier_col)
    if errors:
        raise SystemExit("\n".join(errors))
    if not matrix:
        raise SystemExit("FEATURE_MATRIX.md: Platform Matrix 平台表为空")

    problems = []
    present_tiers = {tier for _, _, tier in matrix.values()}
    for required_tier in ("Tier 1", "Tier 2", "Tier 3"):
        if required_tier not in present_tiers:
            problems.append(f"FEATURE_MATRIX.md: Platform Matrix 缺少 {required_tier} 维护分级声明")
        if required_tier not in matrix_text.split("## 1. Platform Matrix")[0]:
            problems.append(f"FEATURE_MATRIX.md: 顶部分级说明缺少 {required_tier} 定义")

    for key, (label, status, tier) in matrix.items():
        expected_tier = EXPECTED_PLATFORM_TIERS.get(key)
        if expected_tier and tier != expected_tier:
            problems.append(
                f"FEATURE_MATRIX.md: {label} 维护分级为 {tier}，与 ADR-0052 约定不符（应为 {expected_tier}）"
            )
        if status == "Unsupported" and tier != "Out of Scope":
            problems.append(f"FEATURE_MATRIX.md: {label} 状态为 Unsupported，但维护分级为 {tier}（应为 Out of Scope）")
        if tier == "Out of Scope" and status != "Unsupported":
            problems.append(f"FEATURE_MATRIX.md: {label} 维护分级为 Out of Scope，但状态为 {status}（应为 Unsupported）")

    esp32_stubs = find_esp32_compile_error_files(root)
    if esp32_stubs and "embedded" in matrix and matrix["embedded"][1] == "Verified":
        problems.append(
            "FEATURE_MATRIX.md: Embedded MCU 行不得标为 Verified，因为存在 compile_error! 固件入口: "
            + ", ".join(esp32_stubs)
        )

    for filename in ("README.md", "README.zh-CN.md"):
        doc = (root / filename).read_text(encoding="utf-8")
        header, rows = parse_table_with_header(doc, r"^\|\s*(?:Platform|平台)\s*\|")
        if not rows:
            problems.append(f"{filename}: 缺少平台状态表")
            continue
        readme_tier_col = find_tier_column(header)
        if readme_tier_col is None:
            problems.append(f"{filename}: 平台状态表缺少 Tier / 维护分级列")
            continue
        statuses, parse_errors = platform_statuses(rows, filename, readme_tier_col)
        problems.extend(parse_errors)
        for key, (label, _, _) in matrix.items():
            if key not in statuses:
                problems.append(f"{filename}: 平台表缺少矩阵中的平台 {label}")
        for key, (label, _, _) in statuses.items():
            if key not in matrix:
                problems.append(f"{filename}: 平台表存在矩阵外的平台 {label}")
        for key, (label, status, tier) in statuses.items():
            if key in matrix:
                if status != matrix[key][1]:
                    problems.append(
                        f"{filename}: {label} 状态 {status} 与 FEATURE_MATRIX.md 不一致"
                        f"（矩阵为 {matrix[key][1]}）"
                    )
                if tier != matrix[key][2]:
                    problems.append(
                        f"{filename}: {label} 维护分级 {tier} 与 FEATURE_MATRIX.md 不一致"
                        f"（矩阵为 {matrix[key][2]}）"
                    )
    if problems:
        raise SystemExit("\n".join(problems))
    return len(matrix)


def check_workspace_metadata(root, packages):
    public = {name for name, package in packages.items() if package["publish"] != []}
    private = set(packages) - public
    entry = None
    for filename in ("README.md", "README.zh-CN.md", "docs/BENCHMARKS.md"):
        doc = (root / filename).read_text(encoding="utf-8")
        guide = filename.startswith("README")
        action = "run" if guide else "build --release"
        match = re.search(rf"^cargo {action} -p (\S+) --example (\S+) --locked$", doc, re.M)
        if not match:
            raise SystemExit(f"{filename}: 缺少 cargo {action} -p … --example … --locked")
        name, example = match.groups()
        if name not in packages or not any(
            "example" in target["kind"] and target["name"] == example
            for target in packages[name]["targets"]
        ):
            raise SystemExit(f"{filename}: 包或示例不存在 → {match[0]}")
        if entry and entry != match.groups():
            raise SystemExit(f"{filename}: 与快速开始入口 {entry} 不一致 → {match[0]}")
        entry = match.groups()
        if guide:
            release = next((line for line in doc.splitlines() if "publish = false" in line), None)
            if release is None:
                raise SystemExit(f"{filename}: 缺少 publish = false 发布名单说明")
            listed = re.findall(r"`(ironside[-a-z]*)`", release)
            if (set(listed[:len(public)]) != public or set(listed[len(public):]) != private
                    or not re.search(rf"\b{len(public)}(?: publishable| 个可发布)", release)):
                raise SystemExit(f"{filename}: 发布数量或名单与 Cargo 元数据不一致")

    for filename in ("README.md", "README.zh-CN.md", "FEATURE_MATRIX.md"):
        doc = (root / filename).read_text(encoding="utf-8")
        counts = [int(value) for value in MEMBER_COUNT_PATTERN.findall(doc)]
        if not counts:
            raise SystemExit(f"{filename}: 缺少工作区成员数量声明")
        if any(value != len(packages) for value in counts):
            raise SystemExit(
                f"{filename}: 工作区成员数量应为 {len(packages)}，发现 {sorted(set(counts))}"
            )
        published = [int(value) for value in PUBLISHABLE_COUNT_PATTERN.findall(doc)]
        if any(value != len(public) for value in published):
            raise SystemExit(
                f"{filename}: 可发布 crate 数量应为 {len(public)}，发现 {sorted(set(published))}"
            )
    return entry


def check_stability_doc(root, packages):
    stability_path = root / "docs/STABILITY.md"
    if not stability_path.is_file():
        raise SystemExit("docs/STABILITY.md: 文件不存在")
    doc = stability_path.read_text(encoding="utf-8")
    public = {name for name, package in packages.items() if package["publish"] != []}
    private = set(packages) - public

    lines = doc.splitlines()
    pub_idx = None
    priv_idx = None
    pub_declared = None
    priv_declared = None
    for idx, line in enumerate(lines):
        m_pub = STABILITY_PUB_HEADING.match(line.strip())
        if m_pub:
            pub_idx = idx
            pub_declared = int(m_pub.group(1))
        m_priv = STABILITY_PRIV_HEADING.match(line.strip())
        if m_priv:
            priv_idx = idx
            priv_declared = int(m_priv.group(1))

    if pub_idx is None:
        raise SystemExit("docs/STABILITY.md: 缺少 `## Publishable Workspace Crates (<N> Crates...)` 标题")
    if priv_idx is None or priv_idx <= pub_idx:
        raise SystemExit("docs/STABILITY.md: 缺少 `## Unpublished ... (<M> Crates)` 标题")

    problems = []
    if pub_declared != len(public):
        problems.append(
            f"docs/STABILITY.md: 标题声明的可发布 crate 数量为 {pub_declared}，与 Cargo 元数据不一致（应为 {len(public)}）"
        )
    if priv_declared != len(private):
        problems.append(
            f"docs/STABILITY.md: 标题声明的 publish = false crate 数量为 {priv_declared}，与 Cargo 元数据不一致（应为 {len(private)}）"
        )

    pub_listed = []
    for line in lines[pub_idx + 1:priv_idx]:
        m = STABILITY_TABLE_CRATE.match(line.strip())
        if m:
            pub_listed.append(m.group(1))

    priv_end = len(lines)
    for idx in range(priv_idx + 1, len(lines)):
        if lines[idx].startswith("## "):
            priv_end = idx
            break
    priv_listed = []
    for line in lines[priv_idx + 1:priv_end]:
        m = STABILITY_BULLET_CRATE.match(line.strip())
        if m:
            priv_listed.append(m.group(1))

    if len(pub_listed) != len(set(pub_listed)):
        problems.append(f"docs/STABILITY.md: 可发布 crate 表存在重复条目: {pub_listed}")
    if len(priv_listed) != len(set(priv_listed)):
        problems.append(f"docs/STABILITY.md: 未发布 crate 列表存在重复条目: {priv_listed}")

    missing_pub = sorted(public - set(pub_listed))
    extra_pub = sorted(set(pub_listed) - public)
    if missing_pub or extra_pub:
        problems.append(
            f"docs/STABILITY.md: 可发布 crate 名单与 Cargo 元数据不一致"
            f"（缺少 {missing_pub}，多余 {extra_pub}）"
        )

    missing_priv = sorted(private - set(priv_listed))
    extra_priv = sorted(set(priv_listed) - private)
    if missing_priv or extra_priv:
        problems.append(
            f"docs/STABILITY.md: publish = false crate 名单与 Cargo 元数据不一致"
            f"（缺少 {missing_priv}，多余 {extra_priv}）"
        )

    counts = [int(value) for value in MEMBER_COUNT_PATTERN.findall(doc)]
    if any(value != len(packages) for value in counts):
        problems.append(
            f"docs/STABILITY.md: 工作区成员数量应为 {len(packages)}，发现 {sorted(set(counts))}"
        )
    published_mentions = [int(value) for value in PUBLISHABLE_COUNT_PATTERN.findall(doc)]
    if any(value != len(public) for value in published_mentions):
        problems.append(
            f"docs/STABILITY.md: 可发布 crate 数量应为 {len(public)}，发现 {sorted(set(published_mentions))}"
        )

    if problems:
        raise SystemExit("\n".join(problems))
    return len(pub_listed), len(priv_listed)


def check_adr_range(root):
    adr_dir = root / "docs/adr"
    if not adr_dir.is_dir():
        return 0, 0
    nums = []
    for path in adr_dir.glob("*.md"):
        m = ADR_FILENAME_PATTERN.match(path.name)
        if m:
            nums.append(int(m.group(1)))
    if not nums:
        raise SystemExit("docs/adr: 未发现任何 ADR 文档")
    min_adr, max_adr = min(nums), max(nums)

    problems = []
    for filename in ("README.md", "README.zh-CN.md"):
        doc = (root / filename).read_text(encoding="utf-8")
        matches = [(int(a), int(b)) for a, b in ADR_RANGE_PATTERN.findall(doc)]
        if not matches:
            problems.append(
                f"{filename}: 缺少 ADR 编号范围说明（应为 ADR-{min_adr:04d} – ADR-{max_adr:04d}）"
            )
            continue
        for start, end in matches:
            if start != min_adr or end != max_adr:
                problems.append(
                    f"{filename}: ADR 编号范围 ADR-{start:04d}–ADR-{end:04d} 与 docs/adr/ 不一致"
                    f"（应为 ADR-{min_adr:04d}–ADR-{max_adr:04d}）"
                )
    if problems:
        raise SystemExit("\n".join(problems))
    return min_adr, max_adr


def check_c_ffi_symbol_count(root):
    header = root / "platform-shells/ios/IronsideBridge.h"
    if not header.is_file():
        raise SystemExit("platform-shells/ios/IronsideBridge.h: 文件不存在")
    expected = count_c_ffi_prototypes(header)
    if expected == 0:
        raise SystemExit("platform-shells/ios/IronsideBridge.h: 未解析到任何 ironside_* C-FFI 函数原型")

    problems = []
    for filename in ("FEATURE_MATRIX.md", "README.md", "README.zh-CN.md"):
        doc = (root / filename).read_text(encoding="utf-8")
        found = [int(value) for value in CFFI_COUNT_PATTERN.findall(doc)]
        if not found:
            problems.append(
                f"{filename}: 缺少 C-FFI 符号数量声明（IronsideBridge.h 当前为 {expected} 个原型）"
            )
            continue
        if any(value != expected for value in found):
            problems.append(
                f"{filename}: C-FFI 符号数量应为 {expected}（源自 IronsideBridge.h），发现 {sorted(set(found))}"
            )
    if problems:
        raise SystemExit("\n".join(problems))
    return expected


def check_historical_facade(root, packages):
    docs = {
        filename: (root / filename).read_text(encoding="utf-8")
        for filename in ("README.md", "README.zh-CN.md", "FEATURE_MATRIX.md")
    }
    if "ironside" in packages:
        for filename, doc in docs.items():
            if "Historical only" in doc or "不在当前" in doc:
                raise SystemExit(f"{filename}: crates/ironside 已进入工作区，但文档仍标为历史单包")
        return

    problems = []
    for filename, doc in docs.items():
        lowered = doc.lower()
        if "crates/ironside" not in doc:
            problems.append(f"{filename}: 未说明历史单包 crates/ironside（当前不在工作区）")
        elif not any(marker in lowered for marker in HISTORICAL_MARKERS):
            problems.append(f"{filename}: 未将 crates/ironside 标为历史单包且不在当前工作区")
    if problems:
        raise SystemExit("\n".join(problems))


def check_adr_status_sections(root):
    adr_dir = root / "docs/adr"
    if not adr_dir.is_dir():
        return
    missing = []
    for path in sorted(adr_dir.glob("*.md")):
        if not ADR_FILENAME_PATTERN.match(path.name):
            continue
        text = path.read_text(encoding="utf-8")
        if not ADR_STATUS_HEADING.search(text):
            missing.append(path.name)
    if missing:
        raise SystemExit(
            "docs/adr/: 以下 ADR 缺少 `## 状态` 或 `## Status` 小节: " + ", ".join(missing)
        )


def check_active_scratch(root):
    scratch_dir = root / ".scratch"
    if not scratch_dir.is_dir():
        return
    problems = []
    for entry in sorted(scratch_dir.iterdir()):
        if not entry.is_dir() or entry.name.startswith(".") or entry.name in SCRATCH_IGNORED_DIRS:
            continue
        if not (entry / "spec.md").is_file():
            problems.append(f".scratch/{entry.name}: 活跃 feature 目录缺少 spec.md")
        issues_dir = entry / "issues"
        if not issues_dir.is_dir():
            continue
        for issue in sorted(issues_dir.glob("*.md")):
            text = issue.read_text(encoding="utf-8")
            match = ISSUE_STATUS_LINE.search(text)
            if not match:
                problems.append(f".scratch/{entry.name}/issues/{issue.name}: 缺少 Status 行")
                continue
            status_val = match.group(1).strip().strip("*`").strip()
            if status_val not in VALID_TRIAGE_STATUSES:
                problems.append(
                    f".scratch/{entry.name}/issues/{issue.name}: 非法 Status 值 `{status_val}`"
                    f"（允许: {', '.join(sorted(VALID_TRIAGE_STATUSES))}）"
                )
    if problems:
        raise SystemExit("\n".join(problems))


def check_agent_tooling_docs(root, expected_ffi):
    agents_dir = root / "docs/agents"
    if not agents_dir.is_dir():
        return
    problems = []
    for name in ("xcode-tooling.md", "android-tooling.md", "harmonyos-tooling.md"):
        doc_path = agents_dir / name
        if not doc_path.is_file():
            continue
        doc = doc_path.read_text(encoding="utf-8")
        found = [int(value) for value in CFFI_COUNT_PATTERN.findall(doc)]
        if any(value != expected_ffi for value in found):
            problems.append(
                f"docs/agents/{name}: C-FFI 符号数量应为 {expected_ffi}（源自 IronsideBridge.h），发现 {sorted(set(found))}"
            )
    hmos_path = agents_dir / "harmonyos-tooling.md"
    if hmos_path.is_file():
        matrix_text = (root / "FEATURE_MATRIX.md").read_text(encoding="utf-8")
        _, rows = parse_table_with_header(matrix_text, r"^\|\s*Platform / Target\s*\|")
        matrix, _ = platform_statuses(rows, "FEATURE_MATRIX.md")
        if "harmonyos" in matrix:
            expected_status = matrix["harmonyos"][1]
            m = TOOLING_HMOS_STATUS.search(hmos_path.read_text(encoding="utf-8"))
            if m and m.group(1) != expected_status:
                problems.append(
                    f"docs/agents/harmonyos-tooling.md: HarmonyOS 状态 `{m.group(1)}` 与 FEATURE_MATRIX.md 不一致"
                    f"（矩阵为 `{expected_status}`）"
                )
    if problems:
        raise SystemExit("\n".join(problems))


def check_docs_detailed(root, packages):
    platforms = check_platform_statuses(root)
    entry = check_workspace_metadata(root, packages)
    pub_count, priv_count = check_stability_doc(root, packages)
    min_adr, max_adr = check_adr_range(root)
    check_adr_status_sections(root)
    ffi_count = check_c_ffi_symbol_count(root)
    check_historical_facade(root, packages)
    check_active_scratch(root)
    check_agent_tooling_docs(root, ffi_count)
    return platforms, entry, (pub_count, priv_count), (min_adr, max_adr), ffi_count


def check_docs(root, packages):
    platforms, entry, _, _, _ = check_docs_detailed(root, packages)
    return platforms, entry
