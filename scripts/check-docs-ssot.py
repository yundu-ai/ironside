#!/usr/bin/env python3
"""Single-Source-of-Truth (SSOT) guard for Ironside docs, commands, versions, and skills.

Checks:
1. Zero broken relative Markdown links across the repository.
2. Current workspace version (from `cargo metadata`) synced across root docs, skills, and apps/web.
3. `docs/COMMANDS.md` covers 100% of `.cargo/config.toml` aliases, `is` CLI subcommands, and `platform-shells/scripts/*.sh`.
4. Every `skills/<name>/SKILL.md` matches directory name, workspace version, and stays <= 500 lines.
"""

from __future__ import annotations

import json
from pathlib import Path
import re
import subprocess
import sys

SKIP_DIRS = frozenset({".git", "target", "node_modules", ".claude", ".scratch"})
LINK_RE = re.compile(r"\[[^\]]*\]\(([^)]+)\)")
CARGO_ALIAS_RE = re.compile(r'^\s*"?([A-Za-z0-9:_-]+)"?\s*=\s*"')
CLI_VARIANT_RE = re.compile(r"^\s{4}([A-Z][A-Za-z0-9]*)\s*(?:\{|\(|,)")
FRONTMATTER_NAME_RE = re.compile(r"^name:\s*([a-z0-9-]+)\s*$", re.M)
FRONTMATTER_VERSION_RE = re.compile(r'^\s*version:\s*"([^"]+)"\s*$', re.M)

VERSION_SYNC_FILES = (
    "CONTEXT.md",
    "README.md",
    "README.zh-CN.md",
    "FEATURE_MATRIX.md",
    "apps/web/src/locales/en/common.json",
    "apps/web/src/locales/en/home.json",
    "apps/web/src/locales/en/docs.json",
    "apps/web/src/locales/zh-CN/common.json",
    "apps/web/src/locales/zh-CN/home.json",
    "apps/web/src/locales/zh-CN/docs.json",
    "apps/web/src/pages/docs/catalog/en-core.ts",
    "apps/web/src/pages/docs/catalog/zh-core.ts",
)


def workspace_version(root: Path) -> str:
    meta = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
            cwd=root,
        )
    )
    members = set(meta["workspace_members"])
    for pkg in meta["packages"]:
        if pkg["id"] in members:
            return str(pkg["version"])
    raise RuntimeError("No workspace members found in cargo metadata")


def check_broken_markdown_links(root: Path) -> list[str]:
    errors: list[str] = []
    for path in sorted(root.rglob("*.md")):
        if any(part in SKIP_DIRS for part in path.parts):
            continue
        text = path.read_text(encoding="utf-8", errors="ignore")
        for lineno, line in enumerate(text.splitlines(), 1):
            for match in LINK_RE.finditer(line):
                raw_target = match.group(1).strip()
                target = raw_target.split("#", 1)[0].split()[0] if raw_target else ""
                if not target or target.startswith(("http://", "https://", "mailto:", "#")):
                    continue
                resolved = (path.parent / target).resolve()
                if not resolved.exists():
                    rel = path.relative_to(root)
                    errors.append(f"死链: {rel}:{lineno} -> {target}")
    return errors


def check_version_sync(root: Path, version: str) -> list[str]:
    errors: list[str] = []
    for rel in VERSION_SYNC_FILES:
        path = root / rel
        if not path.is_file():
            errors.append(f"缺少版本受控文档: {rel}")
            continue
        text = path.read_text(encoding="utf-8")
        if version not in text:
            errors.append(f"版本漂移: {rel} 未包含当前工作区版本 `{version}`")
    return errors


def parse_cargo_aliases(config_text: str) -> list[str]:
    aliases: list[str] = []
    in_alias = False
    for line in config_text.splitlines():
        stripped = line.strip()
        if stripped.startswith("["):
            in_alias = stripped == "[alias]"
            continue
        if not in_alias or not stripped or stripped.startswith("#"):
            continue
        m = CARGO_ALIAS_RE.match(line)
        if m:
            aliases.append(m.group(1))
    return aliases


def parse_cli_subcommands(args_rs_text: str) -> list[str]:
    subcommands: list[str] = []
    in_enum = False
    for line in args_rs_text.splitlines():
        if line.startswith("pub enum CliCommand"):
            in_enum = True
            continue
        if in_enum:
            if line.startswith("}"):
                break
            m = CLI_VARIANT_RE.match(line)
            if m:
                camel = m.group(1)
                kebab = re.sub(r"(?<!^)(?=[A-Z])", "-", camel).lower()
                subcommands.append(kebab)
    return subcommands


def check_commands_ssot(root: Path) -> list[str]:
    errors: list[str] = []
    commands_doc = root / "docs/COMMANDS.md"
    if not commands_doc.is_file():
        return ["缺少命令总手册: docs/COMMANDS.md"]
    doc_text = commands_doc.read_text(encoding="utf-8")

    config_path = root / ".cargo/config.toml"
    for alias in parse_cargo_aliases(config_path.read_text(encoding="utf-8")):
        needle = f"cargo {alias}"
        if needle not in doc_text:
            errors.append(f"命令总手册遗漏 Cargo 别名: `{needle}`（来源 .cargo/config.toml）")

    args_path = root / "crates/cli/src/cli/args.rs"
    for subcmd in parse_cli_subcommands(args_path.read_text(encoding="utf-8")):
        needle = f"is {subcmd}"
        if needle not in doc_text:
            errors.append(f"命令总手册遗漏 CLI 子命令: `{needle}`（来源 crates/cli/src/cli/args.rs）")

    scripts_dir = root / "platform-shells/scripts"
    for script in sorted(scripts_dir.glob("*.sh")):
        rel = f"platform-shells/scripts/{script.name}"
        if rel not in doc_text:
            errors.append(f"命令总手册遗漏平台脚本: `{rel}`")

    return errors


def check_skills_ssot(root: Path, version: str) -> list[str]:
    errors: list[str] = []
    skills_dir = root / "skills"
    if not skills_dir.is_dir():
        return ["缺少 skills/ 目录"]

    skill_files = sorted(skills_dir.glob("*/SKILL.md"))
    if not skill_files:
        return ["skills/ 下未发现任何 SKILL.md"]

    for skill_md in skill_files:
        dir_name = skill_md.parent.name
        text = skill_md.read_text(encoding="utf-8")
        lines = text.splitlines()
        if len(lines) > 500:
            errors.append(f"Skill 超行数上限 (>500): skills/{dir_name}/SKILL.md ({len(lines)} 行)")

        name_match = FRONTMATTER_NAME_RE.search(text)
        if not name_match or name_match.group(1) != dir_name:
            got = name_match.group(1) if name_match else "<missing>"
            errors.append(f"Skill frontmatter name 与目录名不符: skills/{dir_name}/SKILL.md (`{got}`)")

        ver_match = FRONTMATTER_VERSION_RE.search(text)
        if not ver_match or ver_match.group(1) != version:
            got = ver_match.group(1) if ver_match else "<missing>"
            errors.append(
                f"Skill 版本漂移: skills/{dir_name}/SKILL.md (`{got}` != 工作区 `{version}`)"
            )

    return errors


def run_all_checks(root: Path) -> tuple[str, list[str]]:
    version = workspace_version(root)
    errors: list[str] = []
    errors.extend(check_broken_markdown_links(root))
    errors.extend(check_version_sync(root, version))
    errors.extend(check_commands_ssot(root))
    errors.extend(check_skills_ssot(root, version))
    return version, errors


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    version, errors = run_all_checks(root)
    if errors:
        print(f"[SSOT 校验失败] 共发现 {len(errors)} 处文档漂移（工作区版本 {version}）：", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    skill_count = len(list((root / "skills").glob("*/SKILL.md")))
    print(f"SSOT 文档总指挥校验通过（版本 {version}，零死链，命令手册对齐，{skill_count} 个公开 Skill 对齐）")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
