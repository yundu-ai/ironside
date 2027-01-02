class Ironside < Formula
  desc "Unified human- and AI-Agent-first CLI (is) and MCP 2026-07-28 server for Ironside"
  homepage "https://github.com/yundu-ai/ironside"
  # Release automation updates `url` and `sha256` from the tagged GitHub source archive:
  #   curl -fsSL https://github.com/yundu-ai/ironside/archive/refs/tags/v0.6.0.tar.gz | shasum -a 256
  url "https://github.com/yundu-ai/ironside/archive/refs/tags/v0.6.0.tar.gz"
  sha256 "REPLACE_WITH_TAG_TARBALL_SHA256_ON_RELEASE"
  license "Apache-2.0"
  head "https://github.com/yundu-ai/ironside.git", branch: "main"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args(path: "crates/cli")
    generate_completions_from_executable(bin/"is", "completions")
  end

  test do
    version_output = shell_output("#{bin}/is --version")
    assert_match(/\bis\s+\d+\.\d+\.\d+/, version_output)

    schema_output = shell_output("#{bin}/is schema list")
    assert_match "SemanticTree", schema_output
    assert_match "ActionRequest", schema_output

    json_output = shell_output("#{bin}/is schema list --json")
    assert_match "\"SemanticTree\"", json_output
  end
end
