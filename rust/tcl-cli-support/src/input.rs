// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Input-document resolution — reading input documents, combining sources, and
//! the supporting discovery helpers.

use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};

use tcl_dialect::DialectProfile;
use tcl_session::dialects;
use tcl_source_store::source_decode::{DecodeReport, decode_source_as};

/// Source file extensions the CLI accepts — the registry's single list, shared
/// with the LSP server's workspace scan and the VS Code activation glob.
///
/// `test` is the standard `tcltest` suite-file extension — without it,
/// `tcl check path/to/tests/` would skip a project's whole test suite,
/// mirroring the same gap in the workspace scan. The list must also stay in
/// sync with the server's `exp` / `apl` extensions.
use tcl_registry::dialects::{
    TCL_SOURCE_EXTENSIONS as SOURCE_SUFFIXES, is_skipped_scan_dir, is_tcl_source,
};

/// The input name that reads standard input.
const STDIN_INPUT: &str = "-";

const DEFAULT_DIALECT: &str = tcl_dialect::model::DEFAULT_ENVIRONMENT_ID;

/// Errors raised while resolving CLI input. Rendered as `error: {msg}`
/// by the binary, exit code 2.
#[derive(Debug, thiserror::Error)]
pub enum CliError {
    /// A user-facing input/usage problem, message matched to the captured text.
    #[error("{0}")]
    Input(String),
    /// An underlying I/O failure while reading a file or stdin.
    #[error("{0}")]
    Io(String),
}

impl CliError {
    /// Construct an input/usage error from any displayable message.
    pub fn input(msg: impl Into<String>) -> Self {
        CliError::Input(msg.into())
    }
}

/// A resolved input document.
#[derive(Debug, Clone)]
pub struct InputDocument {
    /// Human-readable label: a file path, `<inline:N>`, or `<stdin>`.
    pub label: String,
    /// The document source text.
    pub source: String,
    /// The originating file path, if any.
    pub path: Option<PathBuf>,
    /// What the decoder had to substitute to produce [`Self::source`] from the
    /// bytes on disk.
    ///
    /// [`DecodeReport::is_faithful`] holds for every document read from text
    /// the caller already had — `--source`, stdin — because there were no bytes
    /// to mis-decode; for a file it is the real verdict, and is what lets the
    /// byte-integrity pass
    /// (`tcl_ide_diagnostics::source_style::encoding_integrity_diagnostics`) name a
    /// byte offset and a malformation class instead of guessing from the
    /// U+FFFDs left behind.
    pub decode: DecodeReport,
}

impl InputDocument {
    /// The document as everything that *analyses* it must read it: lone `\r`
    /// rewritten to `\n`.
    ///
    /// A bare `\r` terminates a command in `tclsh` — scripts are read under
    /// `-translation auto` — but the lexer treats it as horizontal whitespace,
    /// so on the raw form an old-Mac document parses as one command. That
    /// breaks more than the diagnostics: `detect_dialect` scans by *line* for
    /// its directive, shebang and version-guard tiers, and Rust's `lines()`
    /// splits on `\n` only, so the whole file reads as line 1 and those tiers
    /// see nothing.
    ///
    /// The shared dialect resolver also normalises before scanning for hints.
    ///
    /// [`Self::source`] stays the bytes the caller supplied — the byte-backed
    /// encoding diagnostics describe the file on disk and must not be
    /// rewritten. The pass is byte-length preserving, so a span computed
    /// against this text is equally valid against `source`.
    #[must_use]
    pub fn analysis_source(&self) -> std::borrow::Cow<'_, str> {
        tcl_lexer::normalise_lone_cr(&self.source)
    }

    /// Refuse transformation or code generation when decoding lost source information.
    /// Diagnostic consumers can still report the original decoding failure.
    pub fn require_faithful_source(&self) -> Result<(), CliError> {
        if !self.decode.is_faithful() {
            return Err(CliError::input(format!(
                "{}: cannot transform or compile source with decoding errors",
                self.label
            )));
        }
        Ok(())
    }

    /// The analysis dialect for this document.
    ///
    /// An explicitly passed `--dialect` wins. Otherwise the shared policy
    /// checks in-source hints and the filename before falling back to `tcl8.6`.
    #[must_use]
    pub fn effective_dialect(
        &self,
        explicit: Option<&'static DialectProfile>,
    ) -> &'static DialectProfile {
        if let Some(profile) = explicit {
            return profile;
        }
        crate::environment::profile_for_dialect(dialects::resolve_source_dialect(
            &self.source,
            self.filename(),
            DEFAULT_DIALECT,
        ))
    }

    /// Whether assumption reporting found no explicit `--dialect` or hint in
    /// the original document or filename.
    #[must_use]
    pub fn dialect_is_assumed(&self, explicit: Option<&'static DialectProfile>) -> bool {
        explicit.is_none() && self.detected_dialect().is_none()
    }

    /// The dialect this document's own content or name gives away, or `None`
    /// when nothing does. Same detector as [`Self::effective_dialect`], minus
    /// the `tcl8.6` fallback. Invocation-wide detection and assumption
    /// reporting inspect the original source text.
    #[must_use]
    fn detected_dialect(&self) -> Option<&'static DialectProfile> {
        dialects::detected_dialect(&self.source, self.filename())
            .map(crate::environment::profile_for_dialect)
    }

    /// The originating file name, for the detector's extension tier.
    fn filename(&self) -> Option<&str> {
        self.path.as_deref().and_then(Path::to_str)
    }

    /// Whether analysis of this document should **abstain** — the bytes are not
    /// UTF-8 text, so every finding past the encoding one would be about
    /// characters that are decoding artefacts rather than about the user's
    /// code.
    #[must_use]
    pub fn abstains_on_encoding(&self) -> bool {
        self.decode.requires_abstention()
    }
}

/// The analysis dialect for a verb that works over **all** its input documents
/// at once — the transforms (`format`, `opt`, `minify`), the graph verbs, the
/// explorer, and the compile verbs, which combine their inputs into one source
/// via [`combine_sources`].
///
/// An explicit `--dialect` wins. Otherwise the documents are detected in input
/// order and the first one that gives something away decides the invocation
/// (`probe.irule`, or a `.tcl` file opening `when HTTP_REQUEST {`, selects
/// `f5-irules`); when no document does, the `tcl8.6` fallback applies. This is
/// the same detector and priority order [`InputDocument::effective_dialect`]
/// gives the per-document diagnostics verbs, so `tcl opt` and `tcl diag` agree
/// about what a file is.
#[must_use]
pub fn combined_effective_dialect(
    documents: &[InputDocument],
    explicit: Option<&'static DialectProfile>,
) -> &'static DialectProfile {
    if let Some(profile) = explicit {
        return profile;
    }
    documents
        .iter()
        .find_map(InputDocument::detected_dialect)
        .unwrap_or_else(|| crate::environment::profile_for_dialect(DEFAULT_DIALECT))
}

/// Resolve an optional CLI dialect argument to its canonical profile.
///
/// This is the CLI ingest boundary: an unrecognised spelling is an input
/// error, never an accidental fallback to plain Tcl. Every accepted
/// spelling — a canonical id, an alias (`irules` → `f5-irules`), or an editor
/// language id — resolves through the one environment resolver
/// ([`crate::environment::known_profile_for_dialect`]), which hands back the
/// typed additive profile for `tk` the same way it does for a catalogue
/// profile.
///
/// A name the compiled environments know resolves at once. Any other name is
/// looked up after the current directory's packs are discovered and
/// published, because a pack may declare it. A reused process may still hold
/// an environment another directory's pack declared; publishing this
/// directory's set retires it, so it is never accepted on stale evidence. The argument parsers accept any
/// non-empty string for that reason, and this is the only place the value is
/// checked.
///
/// # Errors
///
/// An input error naming the selectable ids when `value` resolves to no
/// environment.
pub fn resolve_dialect(value: Option<&str>) -> Result<Option<&'static DialectProfile>, CliError> {
    value
        .map(|name| {
            crate::environment::compiled_profile_for_dialect(name)
                .or_else(|| {
                    crate::cli_packs(name);
                    crate::environment::known_profile_for_dialect(name)
                })
                .ok_or_else(|| {
                    CliError::input(format!(
                        "unknown dialect `{name}`; valid names are {} (aliases such as \
                         `irules`, editor language ids and environments declared by \
                         discovered packs are also accepted)",
                        known_dialect_names()
                    ))
                })
        })
        .transpose()
}

/// The canonical ids of the selectable environments [`resolve_dialect`]
/// accepts, comma-separated, read from the live registry so a registered pack
/// environment is named too.
fn known_dialect_names() -> String {
    tcl_registry::model::selectable_environments()
        .iter()
        .map(|environment| environment.id.as_str().to_owned())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The file extensions [`is_tcl_source`] accepts, rendered
/// `.tcl, .tk, …` for user-facing errors.
fn expected_source_extensions() -> String {
    SOURCE_SUFFIXES
        .iter()
        .map(|ext| format!(".{ext}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Parse a filename extension for directory discovery. The leading dot is
/// optional and case is ignored.
///
/// # Errors
/// Refuses an empty extension and any character that cannot be in one.
pub fn parse_source_extension(value: &str) -> Result<String, String> {
    let extension = value.strip_prefix('.').unwrap_or(value);
    if extension.is_empty()
        || !extension
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err(format!("invalid filename extension: {value}"));
    }
    Ok(extension.to_ascii_lowercase())
}

fn has_extension(path: &Path, extensions: &[String]) -> bool {
    path.extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|ext| {
            extensions
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
}

/// The files of a directory that `accept` takes: each directory's files in
/// sorted order, then its child directories. Hidden and skipped directories
/// stay out.
pub fn discover_files(
    directory: &Path,
    recursive: bool,
    accept: impl Fn(&Path) -> bool,
) -> Result<Vec<PathBuf>, CliError> {
    let mut files = Vec::new();
    walk_recursive(directory, recursive, &accept, &mut files)?;
    Ok(files)
}

/// Collect the files under `dir` that `accept` takes: each directory's files in
/// sorted order, then its child directories in sorted order, honouring the
/// skip-directory set and the leading-dot rule.
fn walk_recursive(
    dir: &Path,
    recursive: bool,
    accept: &impl Fn(&Path) -> bool,
    out: &mut Vec<PathBuf>,
) -> Result<(), CliError> {
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for path in read_dir_sorted(dir)? {
        if recursive && path.is_dir() {
            path.file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| CliError::input("directory name is not representable as Unicode"))?;
            if !is_skipped_scan_dir(&path) {
                subdirs.push(path);
            }
        } else if path.is_file() && accept(&path) {
            out.push(canonical(&path));
        }
    }
    for sub in subdirs {
        walk_recursive(&sub, recursive, accept, out)?;
    }
    Ok(())
}

fn read_dir_sorted(dir: &Path) -> Result<Vec<PathBuf>, CliError> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| CliError::Io(format!("failed to read directory {}: {e}", dir.display())))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<_>>()
        .map_err(|e| {
            CliError::Io(format!(
                "failed to read a directory entry under {}: {e}",
                dir.display()
            ))
        })?;
    entries.sort();
    Ok(entries)
}

/// Resolve to an absolute path, falling back to the input on failure. Does
/// not require the path to exist, since the caller has already checked.
fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Resolve CLI inputs into ordered [`InputDocument`]s.
///
/// Resolves inputs in order: inline `--source` snippets come first
/// (labelled `<inline:N>`), then files and directory-discovered files
/// (deduplicated, UTF-8 with lossy replacement). A `-` entry reads stdin at
/// that position. If nothing resolves and stdin is not a TTY, stdin is read as
/// `<stdin>`; otherwise an error is returned.
///
/// Package-name inputs (a bare token that is not an existing path) are not
/// supported — they require the `tclpkg` resolver — and produce a clear error
/// rather than being silently dropped.
pub fn read_input_documents(
    inputs: &[PathBuf],
    inline_sources: &[String],
    recursive: bool,
) -> Result<Vec<InputDocument>, CliError> {
    read_input_documents_as(
        inputs,
        inline_sources,
        recursive,
        tcl_cmd_core::encoding::ScriptEncoding::Auto,
    )
}

/// [`read_input_documents`] with a declared script encoding
/// (`--source-encoding`): files and stdin are decoded with it, and every
/// document's [`DecodeReport::encoding`] records it, so the analysis reads
/// the text as the target does.
///
/// # Errors
///
/// As [`read_input_documents`].
pub fn read_input_documents_as(
    inputs: &[PathBuf],
    inline_sources: &[String],
    recursive: bool,
    encoding: tcl_cmd_core::encoding::ScriptEncoding,
) -> Result<Vec<InputDocument>, CliError> {
    read_input_documents_with_extensions(inputs, inline_sources, recursive, encoding, &[])
}

/// [`read_input_documents_as`] with the filename extensions a directory scan
/// looks for. An empty list means the standard Tcl set; a file named directly
/// may have a standard extension or a listed one.
///
/// # Errors
///
/// As [`read_input_documents`].
pub fn read_input_documents_with_extensions(
    inputs: &[PathBuf],
    inline_sources: &[String],
    recursive: bool,
    encoding: tcl_cmd_core::encoding::ScriptEncoding,
    extensions: &[String],
) -> Result<Vec<InputDocument>, CliError> {
    let mut ordered_files: Vec<PathBuf> = Vec::new();
    let mut package_names: Vec<String> = Vec::new();

    for raw in inputs {
        if raw == Path::new(STDIN_INPUT) {
            ordered_files.push(raw.clone());
            continue;
        }
        let path = expand_user(raw);
        if !path.exists() {
            package_names.push(raw.display().to_string());
            continue;
        }
        if path.is_file() {
            if !is_tcl_source(&path) && !has_extension(&path, extensions) {
                return Err(CliError::input(format!(
                    "unsupported source file: {} (expected one of: {}, or a pkgIndex.tcl)",
                    path.display(),
                    expected_source_extensions()
                )));
            }
            ordered_files.push(canonical(&path));
        } else if path.is_dir() {
            let mut discovered = Vec::new();
            walk_recursive(
                &canonical(&path),
                recursive,
                &|file: &Path| {
                    if extensions.is_empty() {
                        is_tcl_source(file)
                    } else {
                        has_extension(file, extensions)
                    }
                },
                &mut discovered,
            )?;
            if discovered.is_empty() {
                return Err(CliError::input(format!(
                    "directory has no supported Tcl source files: {}",
                    path.display()
                )));
            }
            ordered_files.extend(discovered);
        } else {
            return Err(CliError::input(format!(
                "unsupported input path type: {}",
                path.display()
            )));
        }
    }

    if !package_names.is_empty() {
        return Err(CliError::input(format!(
            "package resolution is not yet implemented: {}",
            package_names.join(", ")
        )));
    }

    let mut documents: Vec<InputDocument> = Vec::new();
    for (index, source_text) in inline_sources.iter().enumerate() {
        documents.push(InputDocument {
            label: format!("<inline:{}>", index + 1),
            source: source_text.clone(),
            path: None,
            // `--source` text arrived as a `String` already: there were never
            // any bytes for us to mis-decode.
            decode: DecodeReport {
                encoding,
                ..DecodeReport::default()
            },
        });
    }

    let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    for file_path in ordered_files {
        if !seen.insert(file_path.clone()) {
            continue;
        }
        if file_path == Path::new(STDIN_INPUT) {
            documents.push(read_stdin_document(encoding)?);
            continue;
        }
        let bytes = std::fs::read(&file_path)
            .map_err(|e| CliError::input(format!("failed to read {}: {e}", file_path.display())))?;
        // The one byte -> text boundary for Tcl source: a lossy decode (so a
        // broken file is analysed rather than refused), but not a silent
        // one — `decode` carries exactly what was substituted, and
        // the byte-integrity pass turns it into a real finding.
        let (source, decode) = decode_source_as(&bytes, encoding);
        documents.push(InputDocument {
            label: file_path.display().to_string(),
            source,
            path: Some(file_path),
            decode,
        });
    }

    if documents.is_empty() && !std::io::stdin().is_terminal() {
        documents.push(read_stdin_document(encoding)?);
    }

    if documents.is_empty() {
        return Err(CliError::input(
            "no input provided; pass files/directories/packages, --source, or pipe stdin",
        ));
    }

    Ok(documents)
}

fn read_stdin_document(
    encoding: tcl_cmd_core::encoding::ScriptEncoding,
) -> Result<InputDocument, CliError> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .read_to_end(&mut bytes)
        .map_err(|e| CliError::Io(format!("failed to read stdin: {e}")))?;
    if matches!(
        encoding,
        tcl_cmd_core::encoding::ScriptEncoding::Auto
            | tcl_cmd_core::encoding::ScriptEncoding::Declared(
                tcl_source_store::source_decode::SCRIPT_UTF8
            )
    ) && std::str::from_utf8(&bytes).is_err()
    {
        return Err(CliError::Io(
            "failed to read stdin: stream did not contain valid UTF-8".to_owned(),
        ));
    }
    let (source, decode) = decode_source_as(&bytes, encoding);
    Ok(InputDocument {
        label: "<stdin>".to_owned(),
        source,
        path: None,
        decode,
    })
}

/// Combine documents into one source string: each doc's trailing newlines are
/// stripped and the chunks are joined with a blank line (mirrors
/// `_combine_sources`).
///
/// Every combining verb (the transforms, the graph verbs, the explorer, and
/// the compile verbs) feeds its result straight into the analyser or the
/// compiler, so this joins each document's [`InputDocument::analysis_source`]
/// rather than its raw `source` — the one join point normalising lone `\r`
/// once means a verb that starts combining documents tomorrow gets it by
/// construction, rather than by remembering to call `analysis_source` itself
/// (#1953: six verbs had not).
#[must_use]
pub fn combine_sources(documents: &[InputDocument]) -> String {
    let sources: Vec<_> = documents
        .iter()
        .map(InputDocument::analysis_source)
        .collect();
    combine_texts(sources.iter().map(AsRef::as_ref))
}

/// [`combine_sources`] over texts a verb already transformed one by one —
/// the same trailing-newline strip and blank-line join, so a per-document
/// run renders exactly as a combined one.
#[must_use]
pub fn combine_texts<'a>(texts: impl IntoIterator<Item = &'a str>) -> String {
    texts
        .into_iter()
        .map(|text| text.trim_end_matches('\n'))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Expand a leading `~` to the user's home directory (best-effort).
fn expand_user(path: &Path) -> PathBuf {
    let Some(s) = path.to_str() else {
        return path.to_path_buf();
    };
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return Path::new(&home).join(rest);
        }
    } else if s == "~"
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home);
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {

    use super::{known_dialect_names, read_input_documents, resolve_dialect};

    #[test]
    fn explicit_irules_alias_resolves_to_the_canonical_profile() {
        let profile = resolve_dialect(Some("irules"))
            .expect("registered alias")
            .expect("an explicit dialect resolves");
        assert_eq!(profile.name, "f5-irules");
        assert!(profile.is_irules());
    }

    /// The names the unknown-dialect message lists are the live registry's
    /// selectable canonical ids, in selectable order: no hand list, and not
    /// the lenient sink.
    #[test]
    fn every_runtime_enumeration_is_the_registry() {
        let expected: Vec<String> = tcl_registry::model::selectable_environments()
            .iter()
            .map(|environment| environment.id.as_str().to_owned())
            .collect();
        let listed = known_dialect_names();
        assert_eq!(listed.split(", ").collect::<Vec<_>>(), expected);
    }

    #[cfg(unix)]
    #[test]
    fn recursive_discovery_refuses_opaque_directory_and_keeps_unicode_directories() {
        use std::os::unix::ffi::OsStringExt;

        let root =
            std::env::temp_dir().join(format!("tcl-input-opaque-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let opaque_dir = root.join(std::ffi::OsString::from_vec(b"vendor-\xff".to_vec()));
        std::fs::create_dir_all(&opaque_dir).expect("create opaque directory");
        std::fs::write(opaque_dir.join("found.tcl"), "set marker 1\n").expect("write Tcl source");

        let error = read_input_documents(std::slice::from_ref(&root), &[], true).expect_err(
            "opaque directory names must not disappear from a recursive source inventory",
        );
        assert_eq!(
            error.to_string(),
            "directory name is not representable as Unicode"
        );

        let unicode_root = root.join("unicode-positive");
        let unicode_dir = unicode_root.join("vendor");
        std::fs::create_dir_all(&unicode_dir).expect("create Unicode directory");
        std::fs::write(unicode_dir.join("found.tcl"), "set marker 1\n").expect("write Tcl source");
        let discovered =
            read_input_documents(&[unicode_root], &[], true).expect("discover Unicode path");
        assert_eq!(discovered.len(), 1);
        assert_eq!(
            discovered[0]
                .path
                .as_deref()
                .and_then(|path| path.file_name()?.to_str()),
            Some("found.tcl")
        );

        std::fs::remove_dir_all(&root).expect("remove temp directory");
    }

    #[test]
    fn unsupported_source_file_error_names_the_registry_extensions() {
        let error =
            super::read_input_documents(&[std::path::PathBuf::from("Cargo.toml")], &[], false)
                .expect_err("a .toml file is not a Tcl source");
        let message = error.to_string();
        for ext in tcl_registry::dialects::TCL_SOURCE_EXTENSIONS {
            assert!(
                message.contains(&format!(".{ext}")),
                "message omits `.{ext}`: {message}"
            );
        }
    }

    #[test]
    fn discovery_lists_files_before_child_directories() {
        let root = std::env::temp_dir().join(format!("tcl-discover-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        for file in ["a/x.irul", "b.irul", "c.txt", ".hidden/y.irul"] {
            std::fs::write(root.join(file), "").unwrap();
        }
        let is_rule = |path: &std::path::Path| path.extension().is_some_and(|e| e == "irul");
        let names = |recursive| -> Vec<_> {
            let found = super::discover_files(&root, recursive, is_rule).unwrap();
            let name = |path: &std::path::PathBuf| path.file_name().unwrap().to_owned();
            found.iter().map(name).collect()
        };
        assert_eq!(names(true), ["b.irul", "x.irul"]);
        assert_eq!(names(false), ["b.irul"]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
