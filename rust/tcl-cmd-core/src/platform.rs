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

//! Platform-backed command helpers (`exec`, `pwd`, `cd`, …).
//!
//! The portable Tcl semantics (argument parsing, the error catalogue, result
//! building) live here once, while the actual host syscalls are reached through
//! the [`tcl_platform`] capability traits and live per-target. A
//! **platform-conditional** capability (subprocess, sockets) that
//! a host lacks — every WASM target lacks subprocess — surfaces as the faithful
//! Tcl "unsupported" error rather than a panic, exactly as the capability model
//! intends.

use tcl_dialect::TclVersion;
use tcl_platform::{ChildExit, ExecOutput, Filesystem, Host, HostError, StderrMode};
use tcl_syntax::value::ValueOps;

use crate::channel::EncodingProfile;
use crate::encoding::{Encoding, convert_from, resolve_encoding};
use crate::error::CmdError;
use crate::files::{force_option, posix_error};
use crate::path::translate;
use crate::prefix::OptionTable;

// `Tcl_ExecObjCmd`'s `options[]`, matched with `TCL_EXACT`: `-ignorestderr`
// arrived in 8.5, `-encoding` in 9.0, and the lookup's noun is "switch"
// through 8.5 and "option" from 8.6.
const EXEC_OPTIONS_8_4: OptionTable<'static> =
    OptionTable::exact_only("switch", &["-keepnewline", "--"]);
const EXEC_OPTIONS_8_5: OptionTable<'static> =
    OptionTable::exact_only("switch", &["-ignorestderr", "-keepnewline", "--"]);
const EXEC_OPTIONS_8_6: OptionTable<'static> =
    OptionTable::exact_only("option", &["-ignorestderr", "-keepnewline", "--"]);
const EXEC_OPTIONS_9_0: OptionTable<'static> = OptionTable::exact_only(
    "option",
    &["-ignorestderr", "-keepnewline", "-encoding", "--"],
);

/// The switch names `exec` accepts under `release`, in C's table order.
#[must_use]
pub fn exec_option_names(release: TclVersion) -> &'static [&'static str] {
    exec_options(release).names()
}

fn exec_options(release: TclVersion) -> &'static OptionTable<'static> {
    if release >= TclVersion::V9_0 {
        &EXEC_OPTIONS_9_0
    } else if release >= TclVersion::V8_6 {
        &EXEC_OPTIONS_8_6
    } else if release >= TclVersion::V8_5 {
        &EXEC_OPTIONS_8_5
    } else {
        &EXEC_OPTIONS_8_4
    }
}

/// `exec ?switches? arg ?arg ...?` — run a command and capture its standard
/// output, one trailing newline trimmed unless `-keepnewline` is given.
///
/// The switches are `release`'s. Every remaining word is passed through as a
/// word of the command line: redirections, pipelines and a trailing `&` are
/// not interpreted.
///
/// A non-zero exit, a child killed by a signal, or output on the child's
/// stderr without `-ignorestderr` is an error, built as
/// [`child_failure`] builds it.
///
/// Subprocess execution is a *platform-conditional* capability: when the host
/// provides no [`Process`](tcl_platform::Process) (every WASM target, a sandbox),
/// this yields the faithful unsupported error instead of running — the same
/// shared body, a different host.
///
/// Output is decoded with `-encoding`, or else `system_encoding`: the
/// interpreter's current `encoding system`, which a script can change.
///
/// # Errors
/// A bad switch, an unsupported host, a child that could not be started, or a
/// child that failed as above.
pub fn exec<O: ValueOps>(
    ops: &mut O,
    host: &dyn Host,
    args: &[O::Value],
    release: TclVersion,
    system_encoding: Encoding,
) -> Result<O::Value, CmdError> {
    let words: Vec<String> = args.iter().map(|a| ops.as_str(a).to_string()).collect();
    let options = exec_options(release);
    let mut keep_newline = false;
    let mut ignore_stderr = false;
    let mut encoding = system_encoding;
    let mut skip = 0;
    while let Some(word) = words.get(skip) {
        if !word.starts_with('-') {
            break;
        }
        skip += 1;
        match options.names()[options.index_of_in(word.as_bytes(), release)?] {
            "--" => break,
            "-keepnewline" => keep_newline = true,
            "-ignorestderr" => ignore_stderr = true,
            _ => {
                let name = words
                    .get(skip)
                    .ok_or_else(|| CmdError::new("No value given for option -encoding"))?;
                encoding = resolve_encoding(release, name)?;
                skip += 1;
            }
        }
    }
    if skip >= words.len() {
        return Err(CmdError::wrong_args(if release >= TclVersion::V8_6 {
            "exec ?-option ...? arg ?arg ...?"
        } else {
            "exec ?switches? arg ?arg ...?"
        }));
    }
    let Some(process) = host.process() else {
        return Err(CmdError::new(
            "exec is not available: this platform provides no subprocess support",
        ));
    };
    let command: Vec<&str> = words[skip..].iter().map(String::as_str).collect();
    let output = process
        .run(
            &command,
            if ignore_stderr {
                StderrMode::Inherit
            } else {
                StderrMode::Capture
            },
        )
        .map_err(|e| couldnt_execute(command[0], &e))?;
    let decode = |bytes: &[u8]| convert_from(bytes, encoding, release, EncodingProfile::Tcl8).value;
    let mut result = decode(&output.stdout);
    let stderr = decode(&output.stderr);
    let failure = child_failure(&output, &stderr);
    if let Some((message, _)) = &failure {
        result.push_str(message);
    }
    if !keep_newline && result.ends_with('\n') {
        result.pop();
    }
    match failure {
        None => Ok(ops.new_string(result)),
        Some((_, Some(code))) => Err(CmdError::with_error_code(result, code)),
        Some((_, None)) => Err(CmdError::new(result)),
    }
}

/// How `TclCleanupChildren` reports a finished child: `None` when it exited
/// with status 0 and wrote nothing to `stderr`, and otherwise the text it
/// appends to the command's output and the `-errorcode` it sets.
///
/// A non-zero exit sets `CHILDSTATUS pid status`, and a signal `CHILDKILLED
/// pid SIGNAME message`. The text is `stderr` when there is any; otherwise
/// `child killed: message\n` for a signal and `child process exited
/// abnormally` for a non-zero exit. Output on `stderr` alone is an error with
/// no error code.
#[must_use]
pub fn child_failure(output: &ExecOutput, stderr: &str) -> Option<(String, Option<String>)> {
    let pid = output.pid.to_string();
    let (text, code) = match output.exit {
        ChildExit::Exited(0) => (None, None),
        ChildExit::Exited(status) => (
            Some("child process exited abnormally".to_owned()),
            Some(tcl_syntax::list::join_list([
                "CHILDSTATUS",
                &pid,
                &status.to_string(),
            ])),
        ),
        ChildExit::Killed { name, .. } => {
            let (id, message) = signal_text(name);
            (
                Some(format!("child killed: {message}\n")),
                Some(tcl_syntax::list::join_list([
                    "CHILDKILLED",
                    &pid,
                    id,
                    message,
                ])),
            )
        }
    };
    match (text, stderr.is_empty()) {
        (None, true) => None,
        (_, false) => Some((stderr.to_owned(), code)),
        (Some(text), true) => Some((text, code)),
    }
}

/// `Tcl_SignalId` and `Tcl_SignalMsg` for the signal the host names `name`:
/// both are `unknown signal` for one Tcl does not know.
fn signal_text(name: Option<&str>) -> (&str, &'static str) {
    let message = match name.unwrap_or_default() {
        "SIGABRT" => "SIGABRT",
        "SIGALRM" => "alarm clock",
        "SIGBUS" => "bus error",
        "SIGCHLD" | "SIGCLD" => "child status changed",
        "SIGCONT" => "continue after stop",
        "SIGEMT" => "EMT instruction",
        "SIGFPE" => "floating-point exception",
        "SIGHUP" => "hangup",
        "SIGILL" => "illegal instruction",
        "SIGINT" => "interrupt",
        "SIGIO" | "SIGPOLL" => "input/output possible on file",
        "SIGIOT" => "IOT instruction",
        "SIGKILL" => "kill signal",
        "SIGLOST" => "resource lost",
        "SIGPIPE" => "write on pipe with no readers",
        "SIGPROF" => "profiling alarm",
        "SIGPWR" => "power-fail restart",
        "SIGQUIT" => "quit signal",
        "SIGSEGV" => "segmentation violation",
        "SIGSTOP" => "stop",
        "SIGSYS" => "bad argument to system call",
        "SIGTERM" => "software termination signal",
        "SIGTRAP" => "trace trap",
        "SIGTSTP" => "stop signal from tty",
        "SIGTTIN" => "background tty read",
        "SIGTTOU" => "background tty write",
        "SIGURG" => "urgent I/O condition",
        "SIGUSR1" => "user-defined signal 1",
        "SIGUSR2" => "user-defined signal 2",
        "SIGVTALRM" => "virtual time alarm",
        "SIGWINCH" => "window changed",
        "SIGXCPU" => "exceeded CPU time limit",
        "SIGXFSZ" => "exceeded file size limit",
        "SIGINFO" => "information request",
        _ => return ("unknown signal", "unknown signal"),
    };
    (name.unwrap_or_default(), message)
}

/// `couldn't execute "name": reason`, with the POSIX error code where the
/// host's failure names an errno.
fn couldnt_execute(name: &str, error: &HostError) -> CmdError {
    let reason = error.reason();
    let message = format!("couldn't execute \"{name}\": {reason}");
    if let Some(code) = host_posix_error_code(error, &reason) {
        CmdError::with_error_code(message, code)
    } else {
        CmdError::new(message)
    }
}

/// Return the structured POSIX code when the host provides a known identity.
/// The caller supplies the reason already used in its error message.
#[must_use]
pub fn host_posix_error_code(error: &HostError, reason: &str) -> Option<String> {
    let errno = error.errno()?;
    Some(tcl_syntax::list::join_list(["POSIX", errno, reason]))
}

/// `file delete ?-force? ?--? ?pathname ...?`, given the words after `delete`.
/// A missing path is no error, and a directory that holds entries is removed
/// only by `-force`.
///
/// # Errors
/// The release's option, arity or removal error.
pub fn delete_paths<W: AsRef<str>>(
    host: &dyn Host,
    words: &[W],
    release: TclVersion,
) -> Result<(), CmdError> {
    let (force, paths) = force_option(words, release)?;
    if paths.is_empty() && release < TclVersion::V8_6 {
        return Err(CmdError::new(
            "wrong # args: should be \"file delete ?options? file ?file ...?\"",
        ));
    }
    let Some(fs) = host.filesystem() else {
        return Ok(());
    };
    for path in paths {
        let path = path.as_ref();
        let native = translate(path.as_bytes(), release, host.env())?;
        match remove(fs, &String::from_utf8_lossy(&native), force) {
            Ok(()) | Err(HostError::NotFound) => {}
            Err(error) => {
                let (_, reason) = posix_error(&error, release);
                let message = format!("error deleting \"{path}\": {reason}");
                let code = if error == HostError::DirectoryNotEmpty {
                    let reason = if release < TclVersion::V9_0 {
                        "file already exists"
                    } else {
                        "file exists"
                    };
                    Some(tcl_syntax::list::join_list(["POSIX", "EEXIST", reason]))
                } else {
                    host_posix_error_code(&error, &reason)
                };
                return Err(match code {
                    Some(code) => CmdError::with_error_code(message, code),
                    None => CmdError::new(message),
                });
            }
        }
    }
    Ok(())
}

/// `DoRemoveDirectory`: `-force` first gives the owner access to a directory
/// that denies it, and takes that back if the directory stays.
fn remove(fs: &dyn Filesystem, path: &str, force: bool) -> Result<(), HostError> {
    const OWNER: u32 = 0o700;
    let denied = match fs.symlink_metadata(path) {
        Ok(meta) if force && meta.is_dir && meta.mode & OWNER != OWNER => meta.mode & 0o7777,
        _ => return fs.remove(path, force),
    };
    // A host without modes, or a directory of someone else's: the removal
    // itself says what is wrong.
    let _ = fs.set_permissions(path, denied | OWNER);
    fs.remove(path, force).inspect_err(|_| {
        let _ = fs.set_permissions(path, denied);
    })
}

pub(crate) fn bad_force_option(option: &str, release: TclVersion) -> CmdError {
    if release < TclVersion::V8_6 {
        return CmdError::new(format!("bad option \"{option}\": should be -force or --"));
    }
    CmdError::lookup_index(
        format!("bad option \"{option}\": must be -force or --"),
        "option",
        option,
    )
}

/// `pwd` — the current working directory. The working directory is a *mandatory*
/// capability ([`Env`](tcl_platform::Env)), virtualised on hosts without a real
/// one, so this never reports "unsupported".
pub fn pwd<O: ValueOps>(ops: &mut O, host: &dyn Host) -> Result<O::Value, CmdError> {
    let dir = host.env().cwd()?;
    Ok(ops.new_string(dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(exit: ChildExit) -> ExecOutput {
        ExecOutput {
            pid: 42,
            exit,
            stdout: Vec::new(),
            stderr: Vec::new(),
        }
    }

    #[test]
    fn a_clean_exit_is_no_failure() {
        assert_eq!(child_failure(&output(ChildExit::Exited(0)), ""), None);
    }

    #[test]
    fn a_non_zero_exit_reports_childstatus() {
        assert_eq!(
            child_failure(&output(ChildExit::Exited(3)), ""),
            Some((
                "child process exited abnormally".into(),
                Some("CHILDSTATUS 42 3".into())
            ))
        );
    }

    #[test]
    fn a_signal_reports_childkilled() {
        let killed = ChildExit::Killed {
            signal: 9,
            name: Some("SIGKILL"),
        };
        assert_eq!(
            child_failure(&output(killed), ""),
            Some((
                "child killed: kill signal\n".into(),
                Some("CHILDKILLED 42 SIGKILL {kill signal}".into())
            ))
        );
    }

    #[test]
    fn a_signal_tcl_does_not_know_is_unknown() {
        let killed = ChildExit::Killed {
            signal: 16,
            name: Some("SIGSTKFLT"),
        };
        assert_eq!(
            child_failure(&output(killed), "").and_then(|(_, code)| code),
            Some("CHILDKILLED 42 {unknown signal} {unknown signal}".into())
        );
    }

    #[test]
    fn stderr_output_replaces_the_text_and_keeps_the_code() {
        assert_eq!(
            child_failure(&output(ChildExit::Exited(0)), "err\n"),
            Some(("err\n".into(), None))
        );
        assert_eq!(
            child_failure(&output(ChildExit::Exited(2)), "err\n"),
            Some(("err\n".into(), Some("CHILDSTATUS 42 2".into())))
        );
    }
}
