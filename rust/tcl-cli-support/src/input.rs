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

use tcl_dialect::{DeclaredEncoding, DialectProfile};
use tcl_lsp_core::source_decode::{DecodeReport, decode_source_as};

/// Source file extensions the CLI accepts — the registry's single list, shared
/// with the LSP server's workspace scan and the VS Code activation glob.
///
/// `test` is the standard `tcltest` suite-file extension — without it,
/// `tcl check path/to/tests/` would skip a project's whole test suite,
/// mirroring the same gap in the workspace scan. The list must also stay in
/// sync with the server's `exp` / `apl` extensions.
use tcl_registry::dialects::TCL_SOURCE_EXTENSIONS as SOURCE_SUFFIXES;

/// Directory names skipped during recursive discovery.
const SKIP_DIRECTORY_NAMES: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".venv",
    "__pycache__",
    "node_modules",
    "build",
    "dist",
];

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
    /// ([`tcl_lsp_core::source_decode::encoding_integrity_diagnostics`]) name a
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
    /// The server normalises at every entry point that reaches the analyser
    /// (`DocumentState::normalised_for_analysis`), and detection there runs on
    /// the normalised text. This is the CLI's one place to do the same, so a
    /// verb gets it by asking rather than by remembering.
    ///
    /// [`Self::source`] stays the bytes the caller supplied — the byte-backed
    /// encoding diagnostics describe the file on disk and must not be
    /// rewritten. The pass is byte-length preserving, so a span computed
    /// against this text is equally valid against `source`.
    #[must_use]
    pub fn analysis_source(&self) -> std::borrow::Cow<'_, str> {
        tcl_lexer::normalise_lone_cr(&self.source)
    }

    /// The analysis dialect for this document.
    ///
    /// An explicitly-passed `--dialect` wins; otherwise the registry's
    /// standard detection runs over the document (a `# tcl-dialect:` /
    /// shebang / content signal, then the file extension), falling back to
    /// `tcl8.6` — the same priority order the LSP server applies, so `tcl
    /// diag` and the editor report the same set for the same file.
    #[must_use]
    pub fn effective_dialect(
        &self,
        explicit: Option<&'static DialectProfile>,
    ) -> &'static DialectProfile {
        if let Some(profile) = explicit {
            return profile;
        }
        // The `tcl8.6` invocation default stays the detector's own
        // fallback spelling rather than the configured default environment:
        // resolving it here would change what an unstated document is
        // analysed as.
        crate::environment::profile_for_dialect(tcl_registry::dialects::detect_dialect(
            &self.analysis_source(),
            self.filename(),
            "tcl8.6",
        ))
    }

    /// The dialect a rewrite of this document is proven under: an explicit
    /// `--dialect`, else the one the document gives away, else the release-less
    /// `tcl` profile rather than [`Self::effective_dialect`]'s `tcl8.6`. A
    /// document that names no release runs under whichever one loads it, and
    /// the release-less profile folds only what every release agrees on, where
    /// 8.6 alone would read `1_000` as a string (#2373).
    #[must_use]
    pub fn rewrite_dialect(
        &self,
        explicit: Option<&'static DialectProfile>,
    ) -> &'static DialectProfile {
        explicit
            .or_else(|| self.detected_dialect())
            .unwrap_or_else(|| crate::environment::profile_for_dialect("tcl"))
    }

    /// The diagnostics route gives a recognised configuration filename priority
    /// over Tcl syntax in its embedded rules.
    #[must_use]
    pub fn diagnostic_dialect(
        &self,
        explicit: Option<&'static DialectProfile>,
    ) -> &'static DialectProfile {
        explicit
            .or_else(|| {
                self.filename()
                    .and_then(tcl_lsp_core::bigip::configuration_file_dialect)
            })
            .unwrap_or_else(|| self.effective_dialect(None))
    }

    /// The dialect this document's own content or name gives away, or `None`
    /// when nothing does. Same detector as [`Self::effective_dialect`], minus
    /// the `tcl8.6` fallback — so a caller resolving one dialect for several
    /// documents can tell "this file says nothing" from "this file says plain
    /// Tcl".
    #[must_use]
    fn detected_dialect(&self) -> Option<&'static DialectProfile> {
        let detected = tcl_registry::dialects::detect_dialect(&self.source, self.filename(), "");
        (!detected.is_empty()).then(|| crate::environment::profile_for_dialect(detected))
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
        // The hardcoded `tcl8.6` invocation default — see
        // `InputDocument::effective_dialect`.
        .unwrap_or_else(|| crate::environment::profile_for_dialect("tcl8.6"))
}

/// [`combined_effective_dialect`] for a verb that rewrites its inputs:
/// with no document giving a dialect away, the release-less `tcl` profile
/// stands in for the `tcl8.6` fallback, as [`InputDocument::rewrite_dialect`]
/// gives for one document (#2373).
#[must_use]
pub fn combined_rewrite_dialect(
    documents: &[InputDocument],
    explicit: Option<&'static DialectProfile>,
) -> &'static DialectProfile {
    explicit
        .or_else(|| documents.iter().find_map(InputDocument::detected_dialect))
        .unwrap_or_else(|| crate::environment::profile_for_dialect("tcl"))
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
/// looked up again after the workspace and user packs are discovered and
/// published, because a pack may declare it: an environment a pack declares is
/// in the live registry from then on. The argument parsers accept any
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
            crate::environment::known_profile_for_dialect(name)
                .or_else(|| {
                    crate::cli_packs();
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

/// The file extensions [`is_supported_source_file`] accepts, rendered
/// `.tcl, .tk, …` for user-facing errors.
fn expected_source_extensions() -> String {
    SOURCE_SUFFIXES
        .iter()
        .map(|ext| format!(".{ext}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `pkgIndex.tcl` is always accepted; otherwise the extension must be known.
fn is_supported_source_file(path: &Path) -> bool {
    if path.file_name().is_some_and(|n| n == "pkgIndex.tcl") {
        return true;
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => {
            let lower = ext.to_ascii_lowercase();
            SOURCE_SUFFIXES.contains(&lower.as_str())
        }
        None => false,
    }
}

/// Parse a dot-optional, case-insensitive filename extension for CLI discovery.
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

/// Discover matching files in a directory, visiting files before child
/// directories in sorted order. Skip hidden directories and directory links.
pub fn discover_files(
    directory: &Path,
    recursive: bool,
    matches: impl Fn(&Path) -> bool,
) -> Result<Vec<PathBuf>, CliError> {
    fn walk(
        dir: &Path,
        recursive: bool,
        matches: &impl Fn(&Path) -> bool,
        out: &mut Vec<PathBuf>,
    ) -> Result<(), CliError> {
        let mut subdirs = Vec::new();
        for path in read_dir_sorted(dir)? {
            if path.is_file() && matches(&path) {
                out.push(path);
            } else if recursive
                && path
                    .symlink_metadata()
                    .is_ok_and(|metadata| metadata.is_dir())
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| !SKIP_DIRECTORY_NAMES.contains(&n) && !n.starts_with('.'))
            {
                subdirs.push(path);
            }
        }
        for sub in subdirs {
            walk(&sub, recursive, matches, out)?;
        }
        Ok(())
    }

    let mut files = Vec::new();
    walk(directory, recursive, &matches, &mut files)?;
    Ok(files)
}

fn read_dir_sorted(dir: &Path) -> Result<Vec<PathBuf>, CliError> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| CliError::Io(format!("failed to read directory {}: {e}", dir.display())))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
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
/// that position. With no inputs, a pipe is read as `<stdin>`.
///
/// Package-name inputs (a bare token that is not an existing path) are not
/// supported — they require the `tclpkg` resolver — and produce a clear error
/// rather than being silently dropped.
///
/// Files and stdin are decoded with `encoding` when the user declared one, and
/// each document's [`DecodeReport::declared`] records it.
pub fn read_input_documents(
    inputs: &[PathBuf],
    inline_sources: &[String],
    recursive: bool,
    encoding: Option<DeclaredEncoding>,
) -> Result<Vec<InputDocument>, CliError> {
    read_input_documents_with_extensions(inputs, inline_sources, recursive, &[], encoding)
}

/// Resolve inputs with an optional replacement extension list for directory
/// discovery. Explicit files accept standard extensions and any listed here.
pub fn read_input_documents_with_extensions(
    inputs: &[PathBuf],
    inline_sources: &[String],
    recursive: bool,
    extensions: &[String],
    encoding: Option<DeclaredEncoding>,
) -> Result<Vec<InputDocument>, CliError> {
    read_selected_documents(
        inputs,
        inline_sources,
        recursive,
        extensions,
        encoding,
        |_| false,
        false,
    )
}

/// Read Tcl and catalogued BIG-IP inputs for diagnostic verbs. An explicit
/// BIG-IP dialect also accepts configuration files named by the caller.
pub fn read_diagnostic_documents(
    inputs: &[PathBuf],
    inline_sources: &[String],
    recursive: bool,
    extensions: &[String],
    encoding: Option<DeclaredEncoding>,
    explicit: Option<&DialectProfile>,
) -> Result<Vec<InputDocument>, CliError> {
    let bigip_file = |file: &Path| {
        file.to_str()
            .and_then(tcl_lsp_core::bigip::configuration_file_dialect)
            .is_some()
    };
    let explicit_bigip =
        explicit.is_some_and(|dialect| tcl_lsp_core::bigip::is_bigip_dialect(dialect.name));
    read_selected_documents(
        inputs,
        inline_sources,
        recursive,
        extensions,
        encoding,
        bigip_file,
        explicit_bigip,
    )
}

/// The document `--source` number `index` gives. Its text arrived as a `String`,
/// so there were never any bytes to mis-decode.
fn inline_document(
    index: usize,
    source: &str,
    encoding: Option<DeclaredEncoding>,
) -> InputDocument {
    InputDocument {
        label: format!("<inline:{}>", index + 1),
        source: source.to_owned(),
        path: None,
        decode: DecodeReport {
            declared: encoding,
            ..DecodeReport::default()
        },
    }
}

fn read_selected_documents(
    inputs: &[PathBuf],
    inline_sources: &[String],
    recursive: bool,
    extensions: &[String],
    encoding: Option<DeclaredEncoding>,
    additional_file: impl Fn(&Path) -> bool,
    accept_named_file: bool,
) -> Result<Vec<InputDocument>, CliError> {
    let custom_extension = |path: &Path| {
        path.extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                extensions
                    .iter()
                    .any(|allowed| ext.eq_ignore_ascii_case(allowed))
            })
    };
    let mut ordered_files: Vec<PathBuf> = Vec::new();
    let mut package_names: Vec<String> = Vec::new();

    for raw in inputs {
        if raw == Path::new("-") {
            ordered_files.push(raw.clone());
            continue;
        }
        let path = expand_user(raw);
        if !path.exists() {
            package_names.push(raw.display().to_string());
            continue;
        }
        if path.is_file() {
            if !(accept_named_file
                || is_supported_source_file(&path)
                || additional_file(&path)
                || custom_extension(&path))
            {
                return Err(CliError::input(format!(
                    "unsupported source file: {} (expected one of: {}, or a pkgIndex.tcl)",
                    path.display(),
                    expected_source_extensions()
                )));
            }
            ordered_files.push(canonical(&path));
        } else if path.is_dir() {
            let discovered = discover_files(&canonical(&path), recursive, |file| {
                if extensions.is_empty() {
                    is_supported_source_file(file) || additional_file(file)
                } else {
                    custom_extension(file)
                }
            })?;
            if discovered.is_empty() {
                return Err(CliError::input(format!(
                    "directory has no supported Tcl source files: {}",
                    path.display()
                )));
            }
            ordered_files.extend(discovered.iter().map(|file| canonical(file)));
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

    let mut documents: Vec<InputDocument> = inline_sources
        .iter()
        .enumerate()
        .map(|(index, source)| inline_document(index, source, encoding))
        .collect();

    let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    for file_path in ordered_files {
        if !seen.insert(file_path.clone()) {
            continue;
        }
        if file_path == Path::new("-") {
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

fn read_stdin_document(encoding: Option<DeclaredEncoding>) -> Result<InputDocument, CliError> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .read_to_end(&mut bytes)
        .map_err(|error| CliError::Io(format!("failed to read stdin: {error}")))?;
    let (source, decode) = decode_source_as(&bytes, encoding);
    if decode.first_error.is_some() {
        return Err(CliError::Io(
            "failed to read stdin: stream did not contain valid UTF-8".to_owned(),
        ));
    }
    Ok(InputDocument {
        label: "<stdin>".to_owned(),
        source,
        path: None,
        // A stream has only ever been refused for ill-formed UTF-8, never
        // held back as looking like some other encoding.
        decode: DecodeReport {
            non_text: None,
            ..decode
        },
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

    use super::{known_dialect_names, resolve_dialect};
    use tcl_dialect::model::EnvironmentRegistry;

    #[test]
    fn explicit_irules_alias_resolves_to_the_canonical_profile() {
        let profile = resolve_dialect(Some("irules"))
            .expect("registered alias")
            .expect("an explicit dialect resolves");
        assert_eq!(profile.name, "f5-irules");
        assert!(profile.is_irules());
    }

    #[test]
    fn explicit_set_only_dialect_resolves_at_cli_ingress() {
        let profile = resolve_dialect(Some("tk"))
            .expect("recognized set-only dialect")
            .expect("an explicit dialect resolves");
        assert_eq!(profile.name, "tk");
        assert!(!profile.is_fallback());
        assert!(profile.hosts_tk());
        // The retired `availability_for_name` validator's answer, taken
        // from the resolved environment's document authoring point.
        assert!(
            crate::environment::context_for_dialect("tk")
                .authoring_query()
                .carries("Tk")
        );
    }

    #[test]
    fn unknown_explicit_dialect_is_an_input_error() {
        let error = resolve_dialect(Some("not-a-real-dialect"))
            .expect_err("an unknown spelling must not fall back");
        let message = error.to_string();
        assert!(
            message.starts_with("unknown dialect `not-a-real-dialect`; valid names are "),
            "unexpected message: {message}"
        );
        for environment in EnvironmentRegistry::compiled_selectable() {
            assert!(
                message.contains(environment.id.as_str()),
                "message omits `{}`: {message}",
                environment.id
            );
        }
        assert!(message.contains("jim"), "message omits `jim`: {message}");
        assert!(message.contains("tk"), "message omits `tk`: {message}");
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

    /// The language ids an environment lists as selecting it are dialect
    /// names too, though no argument parser knows them.
    #[test]
    fn a_selecting_language_id_resolves() {
        for (name, canonical) in [
            ("tcl-bpf", "bpf"),
            ("tcl-libero", "microchip-libero-eda-tcl"),
            ("tcl-spec", "spectcl"),
            ("tcl-apl", "f5-iapps"),
        ] {
            let profile = resolve_dialect(Some(name))
                .unwrap_or_else(|error| panic!("`{name}` resolves: {error}"))
                .expect("an explicit dialect resolves");
            assert_eq!(
                profile.name,
                crate::environment::known_profile_for_dialect(canonical)
                    .expect("the canonical id resolves")
                    .name,
                "{name}"
            );
        }
    }

    #[test]
    fn unsupported_source_file_error_names_the_registry_extensions() {
        let error = super::read_input_documents(
            &[std::path::PathBuf::from("Cargo.toml")],
            &[],
            false,
            None,
        )
        .expect_err("a .toml file is not a Tcl source");
        let message = error.to_string();
        for ext in tcl_registry::dialects::TCL_SOURCE_EXTENSIONS {
            assert!(
                message.contains(&format!(".{ext}")),
                "message omits `.{ext}`: {message}"
            );
        }
    }
}
