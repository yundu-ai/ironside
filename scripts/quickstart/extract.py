"""Constants, regexes, and source/document extractors for quickstart checks."""
import json
import re
import subprocess

STATUS_PATTERN = re.compile(r"\b(Verified|Partial|Scaffold|Unsupported)\b")
TIER_PATTERN = re.compile(r"\b(Tier [123]|Out of Scope)\b")
PLATFORM_PATTERNS = (
    ("headless", ("headless / cli / mcp",)),
    ("terminal", ("terminal tui", "terminal")),
    ("wasm", ("headless webassembly", "无头 webassembly")),
    ("web", ("web browser", "web 浏览器")),
    ("macos", ("macos",)),
    ("linux", ("linux",)),
    ("windows", ("windows",)),
    ("ios", ("ios",)),
    ("android", ("android",)),
    ("harmonyos", ("harmonyos",)),
    ("embedded", ("embedded mcu",)),
)
EXPECTED_PLATFORM_TIERS = {
    "headless": "Tier 1",
    "terminal": "Tier 1",
    "macos": "Tier 1",
    "linux": "Tier 1",
    "windows": "Tier 1",
    "wasm": "Tier 1",
    "ios": "Tier 1",
    "android": "Tier 2",
    "harmonyos": "Tier 2",
    "embedded": "Tier 3",
    "web": "Out of Scope",
}
MEMBER_COUNT_PATTERN = re.compile(
    r"(\d+)(?:-crate| 包|-member)\s*(?:Cargo\s+)?(?:[Ww]orkspace|五层|five-layer)"
)
PUBLISHABLE_COUNT_PATTERN = re.compile(r"(\d+)\s*(?:publishable crates?|个可发布(?:\s*crate)?)")
HISTORICAL_MARKERS = ("historical", "历史", "not part of the", "not in the", "不在当前")
ADR_FILENAME_PATTERN = re.compile(r"^(\d+)-.*\.md$")
ADR_RANGE_PATTERN = re.compile(r"ADR-(\d{3,4})\s*(?:–|~|-|—)\s*ADR-(\d{3,4})")
CFFI_COUNT_PATTERN = re.compile(r"\b(\d+)(?:-symbol\b|\s*prototypes?\b|\s*符号)")
STABILITY_PUB_HEADING = re.compile(
    r"^##\s+Publishable Workspace Crates\s*\((\d+)\s+Crates?.*\)\s*$"
)
STABILITY_PRIV_HEADING = re.compile(
    r"^##\s+Unpublished.*\(.*?(\d+)\s+Crates?.*\)\s*$"
)
STABILITY_TABLE_CRATE = re.compile(r"^\|\s*`(ironside[-a-z0-9]*)`\s*\|")
STABILITY_BULLET_CRATE = re.compile(r"^-\s*`(ironside[-a-z0-9]*)`")
ADR_STATUS_HEADING = re.compile(r"^##\s+(?:Status|状态)\s*$", re.M)
VALID_TRIAGE_STATUSES = frozenset({
    "needs-triage",
    "needs-info",
    "ready-for-agent",
    "ready-for-human",
    "wontfix",
    "done",
    "resolved",
})
SCRATCH_IGNORED_DIRS = frozenset({
    "_archive",
    "logo-design",
    "visual-audit",
    "android-acceptance",
    "daypulse-android",
})
ISSUE_STATUS_LINE = re.compile(r"^\s*(?:\*\*)?Status(?:\*\*)?\s*[:：]\s*(.+?)\s*$", re.I | re.M)
TOOLING_HMOS_STATUS = re.compile(
    r"`FEATURE_MATRIX\.md`\s*中\s*HarmonyOS\s*(?:状态为|维持)\s*`(Verified|Partial|Scaffold|Unsupported)`"
)


def load_workspace_packages(root):
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=root,
    ))
    return {
        package["name"]: package
        for package in metadata["packages"]
        if package["id"] in metadata["workspace_members"]
    }


def parse_table_with_header(text, header_pattern):
    lines = text.splitlines()
    for index, line in enumerate(lines):
        if not re.match(header_pattern, line):
            continue
        header = [cell.strip() for cell in line.strip().strip("|").split("|")]
        rows = []
        for row in lines[index + 1:]:
            if not row.lstrip().startswith("|"):
                break
            cells = [cell.strip() for cell in row.strip().strip("|").split("|")]
            if len(cells) < 2 or all(set(cell) <= set("-: ") for cell in cells):
                continue
            rows.append(cells)
        return header, rows
    return [], []


def parse_table(text, header_pattern):
    _, rows = parse_table_with_header(text, header_pattern)
    return rows


def find_tier_column(header):
    for idx, cell in enumerate(header):
        lowered = cell.lower()
        if "tier" in lowered or "分级" in cell:
            return idx
    return None


def platform_key(label):
    text = label.replace("**", "").strip().lower()
    for key, needles in PLATFORM_PATTERNS:
        if any(needle in text for needle in needles):
            return key
    return None


def platform_statuses(rows, source, tier_col=None):
    statuses = {}
    errors = []
    for cells in rows:
        label, status_cell = cells[0], cells[1]
        key = platform_key(label)
        if key is None:
            errors.append(f"{source}: 无法识别平台行 → {label}")
            continue
        if key in statuses:
            errors.append(f"{source}: 平台重复 → {label}")
            continue
        status = STATUS_PATTERN.search(status_cell)
        if status is None:
            errors.append(f"{source}: 无法识别平台状态 → {label} / {status_cell}")
            continue
        tier_value = None
        if tier_col is not None:
            if tier_col >= len(cells):
                errors.append(f"{source}: 平台行缺少维护分级列 → {label}")
                continue
            tier_match = TIER_PATTERN.search(cells[tier_col])
            if tier_match is None:
                errors.append(f"{source}: 无法识别维护分级 → {label} / {cells[tier_col]}")
                continue
            tier_value = tier_match.group(1)
        statuses[key] = (label, status.group(1), tier_value)
    return statuses, errors


def strip_rust_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//.*", "", text)


def find_esp32_compile_error_files(root):
    esp32_dir = root / "platform-shells/embedded/esp32"
    if not esp32_dir.is_dir():
        return []
    hits = []
    for rs_file in sorted(esp32_dir.rglob("*.rs")):
        if "src" not in rs_file.relative_to(esp32_dir).parts:
            continue
        cleaned = strip_rust_comments(rs_file.read_text(encoding="utf-8"))
        if "compile_error!" in cleaned:
            hits.append(str(rs_file.relative_to(root)))
    return hits


def count_c_ffi_prototypes(header_path):
    raw = header_path.read_text(encoding="utf-8")
    no_comments = re.sub(r"/\*.*?\*/", "", raw, flags=re.S)
    no_comments = re.sub(r"//.*", "", no_comments)
    lines = [
        line for line in no_comments.splitlines()
        if not line.lstrip().startswith("#") and 'extern "C"' not in line
    ]
    cleaned = "\n".join(lines)
    cleaned = re.sub(r"\bIRONSIDE_COUNTED_BY\s*\([^)]*\)", "", cleaned)
    pattern = re.compile(
        r"([A-Za-z_][A-Za-z0-9_\s\*]*?)\b(ironside_[a-z0-9_]+)\s*\(([^)]*)\)\s*;",
        re.S,
    )
    names = []
    for match in pattern.finditer(cleaned):
        ret_raw, name = match.group(1), match.group(2)
        if ret_raw.strip().startswith("typedef"):
            continue
        names.append(name)
    return len(set(names))
