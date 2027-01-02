#!/usr/bin/env python3
"""Unit tests for scripts/check-docs-ssot.py."""

from __future__ import annotations

import importlib.util
from pathlib import Path
import tempfile
import unittest

SCRIPT_PATH = Path(__file__).resolve().parent / "check-docs-ssot.py"
SPEC = importlib.util.spec_from_file_location("check_docs_ssot", SCRIPT_PATH)
assert SPEC is not None and SPEC.loader is not None
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)


class CheckDocsSsotTests(unittest.TestCase):
    def test_parse_cargo_aliases_extracts_quoted_and_bare_keys(self) -> None:
        toml = """
[alias]
xtask = "run -p ironside-xtask --"
"gate:crates" = "run -p ironside-xtask -- gate:crates"
# comment = "ignored"

[target.wasm32-wasip2]
runner = "wasmtime"
"""
        self.assertEqual(MOD.parse_cargo_aliases(toml), ["xtask", "gate:crates"])

    def test_parse_cli_subcommands_converts_camel_to_kebab(self) -> None:
        src = """
pub enum CliCommand {
    /// New project
    New { name: String },
    Doctor,
    DryRunCheck { flag: bool },
}
"""
        self.assertEqual(MOD.parse_cli_subcommands(src), ["new", "doctor", "dry-run-check"])

    def test_broken_markdown_link_detection(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "exists.md").write_text("# ok\n", encoding="utf-8")
            (root / "doc.md").write_text(
                "[ok](exists.md) [ext](https://example.com) [bad](missing.md)\n",
                encoding="utf-8",
            )
            errors = MOD.check_broken_markdown_links(root)
            self.assertEqual(len(errors), 1)
            self.assertIn("missing.md", errors[0])

    def test_skills_ssot_detects_name_and_version_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            skill_dir = root / "skills/demo-skill"
            skill_dir.mkdir(parents=True)
            (skill_dir / "SKILL.md").write_text(
                '---\nname: wrong-name\nmetadata:\n  version: "0.6.0"\n---\n# Demo\n',
                encoding="utf-8",
            )
            errors = MOD.check_skills_ssot(root, "0.7.0")
            self.assertEqual(len(errors), 2)


if __name__ == "__main__":
    unittest.main()
