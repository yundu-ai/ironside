# Unicode Conformance Fixtures

Canonical Unicode conformance corpora vendored as gzip for offline CI verification of
Ironside's text editing and BiDi layout layers (ADR-0050). Fixtures are always
decompressed and verified against the pinned SHA-256 before any assertion runs.

## Sources and pinned digests

| File | Source | Version | Uncompressed SHA-256 |
| :--- | :--- | :--- | :--- |
| `18.0.0/GraphemeBreakTest.txt.gz` | <https://www.unicode.org/Public/18.0.0/ucd/auxiliary/GraphemeBreakTest.txt> | Unicode 18.0.0 | `b0cf047ee94485bbdc846de2b902f5f8a815f6b674f9d04223cddadd91c9df31` |
| `16.0.0/BidiTest.txt.gz` | <https://www.unicode.org/Public/16.0.0/ucd/BidiTest.txt> | Unicode 16.0.0 | `93e5eb9d88ca89dcf895f5576486a3363762ad2aa8f2db2fa56fe60cb82b9520` |
| `16.0.0/BidiCharacterTest.txt.gz` | <https://www.unicode.org/Public/16.0.0/ucd/BidiCharacterTest.txt> | Unicode 16.0.0 | `d04a51a90052dcd71c4e91ee5b3a9d973ee35c12406b5a99875ac8163c8f2804` |

## Version alignment

- Grapheme boundaries: `unicode-segmentation 1.14.0` reports `UNICODE_VERSION = (18, 0, 0)`.
- BiDi resolution: `unicode-bidi 0.3.18` reports `UNICODE_VERSION = (16, 0, 0)`.

The BiDi corpora intentionally track the implementation's Unicode 16.0.0 data, not the
grapheme baseline's 18.0.0.

## License

These files are part of the Unicode Character Database, © Unicode®, Inc., and are used
under <https://www.unicode.org/terms_of_use.html>. Do not edit the fixtures in place;
replace them only with a freshly downloaded file and updated digest above.
