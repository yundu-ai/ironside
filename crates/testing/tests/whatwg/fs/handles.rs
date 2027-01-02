//! WHATWG File System §2.1–§2.4 WPT-grade conformance vectors (Option A `#[ignore]` spec gaps):
//! - §2.1 Valid file name rules
//! - §2.2 & §2.2.1 `FileSystemHandle` (`kind`, `name`, `isSameEntry`, locator equality)
//! - §2.3 `FileSystemFileHandle` (`getFile`, `createWritable`, `createSyncAccessHandle`)
//! - §2.4 `FileSystemDirectoryHandle` (`getFileHandle`, `getDirectoryHandle`, `removeEntry`,
//!   `resolve`, async iteration, and error matrix)

/// WHATWG File System §2.1: Valid file name rules — non-empty, not `.` or `..`, no `/` or `\`,
/// and platform-agnostic UTF-16/Unicode edge cases.
#[test]
#[ignore = "spec gap: WHATWG File System §2.1 valid file name validator is not implemented in Ironside"]
fn fs_2_1_valid_file_name_rules_and_unicode_edge_cases() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct FileNameCase(&'static str, &'static str, bool);

    let cases: &[FileNameCase] = &[
        // Invalid names per §2.1: empty, ".", "..", or containing U+002F (/) or U+005C (\).
        FileNameCase("empty string rejected", "", false),
        FileNameCase("single dot '.' rejected", ".", false),
        FileNameCase("double dot '..' rejected", "..", false),
        FileNameCase("embedded forward slash rejected", "a/b", false),
        FileNameCase("leading forward slash rejected", "/root", false),
        FileNameCase("trailing forward slash rejected", "dir/", false),
        FileNameCase("embedded backslash rejected", "a\\b", false),
        FileNameCase("leading backslash rejected", "\\root", false),
        FileNameCase("trailing backslash rejected", "dir\\", false),
        FileNameCase("parent traversal with slash rejected", "../escape", false),
        FileNameCase(
            "parent traversal with backslash rejected",
            "..\\escape",
            false,
        ),
        FileNameCase("mixed separators rejected", "a/b\\c", false),
        // Valid names: dotfiles, spaces, platform-agnostic punctuation, Unicode & astral planes.
        FileNameCase("plain ASCII filename", "notes.txt", true),
        FileNameCase("dotfile starting with single dot", ".gitignore", true),
        FileNameCase("name starting with double dot", "..hidden", true),
        FileNameCase("triple dot '...' is valid", "...", true),
        FileNameCase("single space is valid", " ", true),
        FileNameCase("spaces inside and around name", " a b ", true),
        FileNameCase("Windows-reserved device name valid in OPFS", "CON", true),
        FileNameCase(
            "colon and wildcard chars valid in OPFS",
            "a:b*c?d<e>f|g",
            true,
        ),
        FileNameCase(
            "embedded NUL code point spec-valid USVString",
            "a\u{0000}b",
            true,
        ),
        FileNameCase("CJK characters", "文档-2027.md", true),
        FileNameCase(
            "astral-plane emoji (UTF-16 surrogate pair)",
            "📄_report_🚀.txt",
            true,
        ),
        FileNameCase("NFD combining acute accent", "cafe\u{0301}.txt", true),
        FileNameCase(
            "NFC precomposed acute accent (distinct from NFD)",
            "caf\u{00e9}.txt",
            true,
        ),
        FileNameCase(
            "fullwidth solidus U+FF0F is not ASCII '/'",
            "a\u{ff0f}b",
            true,
        ),
        FileNameCase(
            "fullwidth reverse solidus U+FF3C is not ASCII '\\'",
            "a\u{ff3c}b",
            true,
        ),
        FileNameCase(
            "RTL override and zero-width joiner",
            "a\u{200d}b\u{202e}txt",
            true,
        ),
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG FS §2.1 valid file name validator missing: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG File System §2.2 & §2.2.1: `FileSystemHandle` (`kind`, `name`, `isSameEntry(other)`,
/// and locator equality invariants).
#[test]
#[ignore = "spec gap: WHATWG File System §2.2 & §2.2.1 FileSystemHandle is not implemented in Ironside"]
fn fs_2_2_handle_kind_name_and_is_same_entry_matrix() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct HandleEqualityCase(&'static str, &'static str, &'static str, bool);

    let cases: &[HandleEqualityCase] = &[
        HandleEqualityCase(
            "reflexivity: file handle compared with itself",
            "bucket:default/file:/docs/a.txt",
            "bucket:default/file:/docs/a.txt",
            true,
        ),
        HandleEqualityCase(
            "reflexivity: root directory handle (kind='directory', name='')",
            "bucket:default/dir:/",
            "bucket:default/dir:/",
            true,
        ),
        HandleEqualityCase(
            "symmetry: two independently obtained handles to same file",
            "bucket:default/file:/sub/report.json#h1",
            "bucket:default/file:/sub/report.json#h2",
            true,
        ),
        HandleEqualityCase(
            "structured-cloned handle retains identical locator",
            "bucket:default/file:/clone/data.bin#orig",
            "bucket:default/file:/clone/data.bin#cloned",
            true,
        ),
        HandleEqualityCase(
            "cross-kind false: file vs directory at identical path after replace",
            "bucket:default/file:/shared/item",
            "bucket:default/dir:/shared/item",
            false,
        ),
        HandleEqualityCase(
            "distinct sibling files in same directory",
            "bucket:default/file:/dir/a.txt",
            "bucket:default/file:/dir/b.txt",
            false,
        ),
        HandleEqualityCase(
            "same filename under different parent directories",
            "bucket:default/file:/dir1/a.txt",
            "bucket:default/file:/dir2/a.txt",
            false,
        ),
        HandleEqualityCase(
            "case-distinct segments have distinct locators",
            "bucket:default/file:/README.md",
            "bucket:default/file:/readme.md",
            false,
        ),
        HandleEqualityCase(
            "NFC vs NFD visually similar names are distinct locators",
            "bucket:default/file:/caf\u{00e9}.txt",
            "bucket:default/file:/cafe\u{0301}.txt",
            false,
        ),
        HandleEqualityCase(
            "distinct roots / storage buckets are never same entry",
            "bucket:alpha/file:/same.txt",
            "bucket:beta/file:/same.txt",
            false,
        ),
        HandleEqualityCase(
            "distinct origins are never same entry",
            "origin:https://a.example/dir:/",
            "origin:https://b.example/dir:/",
            false,
        ),
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG FS §2.2 FileSystemHandle missing: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG File System §2.3: `FileSystemFileHandle` (`getFile()`, `createWritable(options)`,
/// and DedicatedWorker-only `createSyncAccessHandle()`).
#[test]
#[ignore = "spec gap: WHATWG File System §2.3 FileSystemFileHandle is not implemented in Ironside"]
fn fs_2_3_file_handle_get_file_writable_and_sync_access_contract() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct FileHandleCase(&'static str, &'static str, &'static str, &'static str);

    let cases: &[FileHandleCase] = &[
        FileHandleCase(
            "getFile()",
            "Window or Worker",
            "existing file with committed bytes",
            "resolves File snapshot with matching name, size, lastModified, content",
        ),
        FileHandleCase(
            "getFile()",
            "Window or Worker",
            "open FileSystemWritableFileStream has uncommitted writes",
            "returns pre-commit snapshot without staged bytes",
        ),
        FileHandleCase(
            "getFile()",
            "Window or Worker",
            "underlying file removed via parent.removeEntry()",
            "rejects NotFoundError",
        ),
        FileHandleCase(
            "createWritable()",
            "Window or Worker",
            "default options (keepExistingData omitted -> false)",
            "resolves FileSystemWritableFileStream starting with empty staged buffer",
        ),
        FileHandleCase(
            "createWritable({ keepExistingData: true })",
            "Window or Worker",
            "existing non-empty file",
            "resolves stream pre-populated with existing file bytes, cursor at 0",
        ),
        FileHandleCase(
            "createWritable()",
            "Window or Worker",
            "another writable stream is already open on same file",
            "allowed (shared lock); independent staged buffers, last close() wins",
        ),
        FileHandleCase(
            "createWritable()",
            "Window or Worker",
            "FileSystemSyncAccessHandle holds exclusive lock on same file",
            "rejects NoModificationAllowedError",
        ),
        FileHandleCase(
            "createWritable()",
            "Window or Worker",
            "underlying entry removed before call",
            "rejects NotFoundError",
        ),
        FileHandleCase(
            "createSyncAccessHandle()",
            "DedicatedWorker",
            "existing unlocked file in bucket file system",
            "resolves FileSystemSyncAccessHandle and acquires exclusive lock",
        ),
        FileHandleCase(
            "createSyncAccessHandle()",
            "Window / SharedWorker / ServiceWorker",
            "non-DedicatedWorker global scope",
            "method not exposed ([Exposed=DedicatedWorker]) -> undefined / TypeError",
        ),
        FileHandleCase(
            "createSyncAccessHandle()",
            "DedicatedWorker",
            "open writable stream or second sync access handle exists on same file",
            "rejects NoModificationAllowedError",
        ),
        FileHandleCase(
            "createSyncAccessHandle()",
            "DedicatedWorker",
            "underlying file was removed",
            "rejects NotFoundError",
        ),
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG FS §2.3 FileSystemFileHandle missing: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG File System §2.4: `FileSystemDirectoryHandle` (`getFileHandle`, `getDirectoryHandle`,
/// `removeEntry`, `resolve`, async iteration, and `TypeMismatchError` / `NotFoundError` /
/// `InvalidModificationError` matrix).
#[test]
#[ignore = "spec gap: WHATWG File System §2.4 FileSystemDirectoryHandle is not implemented in Ironside"]
fn fs_2_4_directory_handle_operations_resolve_and_error_matrix() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct DirectoryOpCase(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    );

    let cases: &[DirectoryOpCase] = &[
        // getFileHandle(name, { create })
        DirectoryOpCase(
            "getFileHandle",
            "missing.txt",
            "create: false (default)",
            "entry does not exist",
            "rejects NotFoundError",
        ),
        DirectoryOpCase(
            "getFileHandle",
            "created.txt",
            "create: true",
            "entry does not exist",
            "creates empty file and resolves FileSystemFileHandle(kind='file')",
        ),
        DirectoryOpCase(
            "getFileHandle",
            "existing.txt",
            "create: false",
            "file already exists",
            "resolves existing FileSystemFileHandle without truncating",
        ),
        DirectoryOpCase(
            "getFileHandle",
            "subdir",
            "create: true",
            "directory with same name exists",
            "rejects TypeMismatchError",
        ),
        DirectoryOpCase(
            "getFileHandle",
            "../escape",
            "create: true",
            "invalid file name per §2.1",
            "rejects TypeError",
        ),
        // getDirectoryHandle(name, { create })
        DirectoryOpCase(
            "getDirectoryHandle",
            "missing_dir",
            "create: false (default)",
            "entry does not exist",
            "rejects NotFoundError",
        ),
        DirectoryOpCase(
            "getDirectoryHandle",
            "nested",
            "create: true",
            "entry does not exist",
            "creates empty directory and resolves FileSystemDirectoryHandle",
        ),
        DirectoryOpCase(
            "getDirectoryHandle",
            "existing.txt",
            "create: true",
            "file with same name exists",
            "rejects TypeMismatchError",
        ),
        DirectoryOpCase(
            "getDirectoryHandle",
            "a\\b",
            "create: false",
            "invalid file name containing backslash",
            "rejects TypeError",
        ),
        // removeEntry(name, { recursive })
        DirectoryOpCase(
            "removeEntry",
            "file.txt",
            "recursive: false (default)",
            "unlocked file exists",
            "removes file and resolves undefined",
        ),
        DirectoryOpCase(
            "removeEntry",
            "empty_dir",
            "recursive: false",
            "empty directory exists",
            "removes directory and resolves undefined",
        ),
        DirectoryOpCase(
            "removeEntry",
            "non_empty_dir",
            "recursive: false",
            "directory contains at least one child",
            "rejects InvalidModificationError and leaves subtree intact",
        ),
        DirectoryOpCase(
            "removeEntry",
            "non_empty_dir",
            "recursive: true",
            "directory contains nested files and subdirectories",
            "removes entire subtree and resolves undefined",
        ),
        DirectoryOpCase(
            "removeEntry",
            "ghost.txt",
            "recursive: true",
            "entry does not exist",
            "rejects NotFoundError",
        ),
        DirectoryOpCase(
            "removeEntry",
            ".",
            "recursive: false",
            "invalid file name '.'",
            "rejects TypeError",
        ),
        DirectoryOpCase(
            "removeEntry",
            "locked_dir",
            "recursive: true",
            "descendant file holds active SyncAccessHandle or WritableStream lock",
            "rejects NoModificationAllowedError",
        ),
        // resolve(possibleDescendant)
        DirectoryOpCase(
            "resolve",
            "self",
            "n/a",
            "directory resolved against itself",
            "resolves Some([])",
        ),
        DirectoryOpCase(
            "resolve",
            "direct_child.txt",
            "n/a",
            "child directly under directory",
            "resolves Some(['direct_child.txt'])",
        ),
        DirectoryOpCase(
            "resolve",
            "a/b/c.bin",
            "n/a",
            "deeply nested descendant under directory",
            "resolves Some(['a', 'b', 'c.bin'])",
        ),
        DirectoryOpCase(
            "resolve",
            "parent_or_sibling",
            "n/a",
            "ancestor or sibling handle outside subtree",
            "resolves None (null)",
        ),
        DirectoryOpCase(
            "resolve",
            "other_bucket_child",
            "n/a",
            "handle belongs to different root / storage bucket",
            "resolves None (null)",
        ),
        // Async iteration
        DirectoryOpCase(
            "entries/keys/values",
            "populated_dir",
            "async iterable",
            "directory has files and subdirs",
            "yields matching (name, handle) pairs; rejects NotFoundError if dir removed",
        ),
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG FS §2.4 FileSystemDirectoryHandle missing: {case:?} [{} vectors]",
            cases.len()
        );
    }
}
