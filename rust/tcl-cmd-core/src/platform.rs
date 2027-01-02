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

mod pipeline;

use tcl_dialect::TclVersion;
use tcl_platform::{
    ChildExit, ErrorStream, ExecOutput, Filesystem, Host, HostError, PipelineChannel,
    PipelineError, Process, Stream,
};
use tcl_syntax::value::ValueOps;

use crate::channel::{ChannelDirection, EncodingProfile};
use crate::encoding::{Encoding, convert_from, resolve_encoding};
use crate::error::CmdError;
use crate::files::{force_option, posix_error};
use crate::path::{PathReading, translate};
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

/// What `exec` needs of the interpreter that runs it.
#[derive(Clone, Copy)]
pub struct ExecContext<'a> {
    pub host: &'a dyn Host,
    pub release: TclVersion,
    /// The interpreter's current `encoding system`, which a script can change.
    pub encoding: Encoding,
}

impl<'a> ExecContext<'a> {
    fn process(self, what: &str) -> Result<&'a dyn Process, CmdError> {
        self.host.process().ok_or_else(|| {
            CmdError::new(format!(
                "{what} is not available: this platform provides no subprocess support"
            ))
        })
    }
}

/// The interpreter's open channels, as `exec` hands them to a child.
pub trait ChildChannels {
    /// The stream behind the channel called `name` (`<@`, `>@`, `2>@`), which
    /// the child uses in `direction`. What a written channel still holds goes
    /// out first.
    ///
    /// # Errors
    /// No such channel, or one not open in that direction.
    fn child_stream(&mut self, name: &str, direction: ChannelDirection)
    -> Result<Stream, CmdError>;
}

/// A child asks for a channel that is not open its way.
#[must_use]
pub fn channel_not_opened(name: &str, direction: ChannelDirection) -> CmdError {
    let way = if direction == ChannelDirection::Input {
        "reading"
    } else {
        "writing"
    };
    CmdError::with_error_code(
        format!("channel \"{name}\" wasn't opened for {way}"),
        "TCL OPERATION EXEC BADCHAN",
    )
}

/// `exec ?switches? arg ?arg ...?` — run a pipeline and capture its standard
/// output, one trailing newline trimmed unless `-keepnewline` is given.
///
/// The switches are `release`'s. The other words are the commands, `|` or
/// `|&` between them, and redirections anywhere among them, as
/// [`pipeline::parse`] reads them. A last word `&` runs the pipeline in the
/// background and returns its process ids.
///
/// A non-zero exit, a child killed by a signal, or output on the children's
/// captured stderr is an error, built as [`child_failure`] builds it.
///
/// Subprocess execution is a *platform-conditional* capability: when the host
/// provides no [`Process`](tcl_platform::Process) (every WASM target, a sandbox),
/// this yields the faithful unsupported error instead of running — the same
/// shared body, a different host.
///
/// Output is decoded with `-encoding`, or else the system encoding.
///
/// # Errors
/// A bad switch, a malformed pipeline, an unsupported host, a file or channel
/// that cannot be used, a child that could not be started, or a child that
/// failed as above.
pub fn exec<O: ValueOps + ChildChannels>(
    ops: &mut O,
    context: ExecContext<'_>,
    args: &[O::Value],
) -> Result<O::Value, CmdError> {
    let release = context.release;
    let words: Vec<String> = args.iter().map(|a| ops.as_str(a).to_string()).collect();
    let options = exec_options(release);
    let mut keep_newline = false;
    let mut ignore_stderr = false;
    let mut encoding = context.encoding;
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
                let name = words.get(skip).ok_or_else(|| {
                    let stop = if release < TclVersion::V9_1 { "." } else { "" };
                    CmdError::new(format!("No value given for option -encoding{stop}"))
                })?;
                encoding = resolve_encoding(release, name)?;
                skip += 1;
            }
        }
    }
    let mut words = &words[skip..];
    if words.is_empty() {
        return Err(CmdError::wrong_args(if release >= TclVersion::V8_6 {
            "exec ?-option ...? arg ?arg ...?"
        } else {
            "exec ?switches? arg ?arg ...?"
        }));
    }
    let process = context.process("exec")?;
    let background = words.last().is_some_and(|word| word == "&");
    if background {
        words = &words[..words.len() - 1];
    }
    let (mut pipeline, programs) = pipeline::parse(process, context, ops, words)?;
    if matches!(pipeline.error, ErrorStream::Captured) && (ignore_stderr || background) {
        pipeline.error = ErrorStream::To(Stream::Stderr);
    }
    if background {
        let pids = process
            .detach(pipeline)
            .map_err(|error| not_started(&programs, &error))?;
        let pids: Vec<String> = pids.iter().map(u32::to_string).collect();
        return Ok(ops.new_string(tcl_syntax::list::join_list(&pids)));
    }
    let output = process
        .run(pipeline)
        .map_err(|error| not_started(&programs, &error))?;
    let mut result = child_text(&output.stdout, encoding, release);
    let stderr = child_text(&output.stderr, context.encoding, release);
    let failure = child_failure(&output, &stderr, release);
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

/// `open "|command"`: start the pipeline of the list's `words` for a
/// channel that reads its output, writes its input, or both.
///
/// # Errors
/// A malformed pipeline, a pipeline that redirects the stream the
/// channel is for, or a child that could not be started.
pub fn open_pipeline(
    channels: &mut dyn ChildChannels,
    context: ExecContext<'_>,
    words: &[String],
    direction: ChannelDirection,
) -> Result<PipelineChannel, CmdError> {
    let process = context.process("a command pipeline")?;
    let (pipeline, programs) = pipeline::parse(process, context, channels, words)?;
    let reads = direction != ChannelDirection::Output;
    let writes = direction != ChannelDirection::Input;
    let channel = process
        .connect(pipeline, reads, writes)
        .map_err(|error| not_started(&programs, &error))?;
    let redirected = if reads && channel.output.is_none() {
        "read output from command: standard output"
    } else if writes && channel.input.is_none() {
        "write input to command: standard input"
    } else {
        return Ok(channel);
    };
    Err(CmdError::with_error_code(
        format!("can't {redirected} was redirected"),
        "TCL OPERATION EXEC BADREDIRECT",
    ))
}

/// What closing the channel of a pipeline reports once its commands ended.
///
/// # Errors
/// Any failure [`child_failure`] finds.
pub fn close_pipeline(output: &ExecOutput, context: ExecContext<'_>) -> Result<(), CmdError> {
    let stderr = child_text(&output.stderr, context.encoding, context.release);
    let Some((mut message, code)) = child_failure(output, &stderr, context.release) else {
        return Ok(());
    };
    if message.ends_with('\n') {
        message.pop();
    }
    Err(match code {
        Some(code) => CmdError::with_error_code(message, code),
        None => CmdError::new(message),
    })
}

/// A child's output, read as a channel with `-translation auto` reads it.
fn child_text(bytes: &[u8], encoding: Encoding, release: TclVersion) -> String {
    let profile = if release >= TclVersion::V9_0 {
        EncodingProfile::Replace
    } else {
        EncodingProfile::Tcl8
    };
    let text = convert_from(bytes, encoding, release, profile).value;
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text
    }
}

/// How `TclCleanupChildren` reports finished children: `None` when all exited
/// with status 0 and none wrote to the captured `stderr`, and otherwise the
/// text it appends to the output and the `-errorcode` it sets.
///
/// A non-zero exit sets `CHILDSTATUS pid status`, and a signal `CHILDKILLED
/// pid SIGNAME message`; the last one to fail wins. The text is `stderr` when
/// there is any; otherwise `child killed: message\n` for a signal and `child
/// process exited abnormally` for a non-zero exit. Before 8.6 these add up,
/// and since then the last replaces the others. Output on `stderr` alone is an
/// error with no error code.
#[must_use]
pub fn child_failure(
    output: &ExecOutput,
    stderr: &str,
    release: TclVersion,
) -> Option<(String, Option<String>)> {
    let adds_up = release < TclVersion::V8_6;
    let mut text = String::new();
    let mut code = None;
    let mut abnormal = false;
    for (pid, exit) in &output.children {
        let pid = pid.to_string();
        match exit {
            ChildExit::Exited(0) => {}
            ChildExit::Exited(status) => {
                abnormal = true;
                code = Some(tcl_syntax::list::join_list([
                    "CHILDSTATUS",
                    &pid,
                    &status.to_string(),
                ]));
            }
            ChildExit::Killed { name, .. } => {
                let (id, message) = signal_text(*name);
                if !adds_up {
                    text.clear();
                }
                text.extend(["child killed: ", message, "\n"]);
                code = Some(tcl_syntax::list::join_list([
                    "CHILDKILLED",
                    &pid,
                    id,
                    message,
                ]));
            }
        }
    }
    if !stderr.is_empty() {
        return Some((stderr.to_owned(), code));
    }
    if abnormal {
        if !adds_up {
            text.clear();
        }
        text.push_str("child process exited abnormally");
    }
    code.is_some().then_some((text, code))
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

/// Why a pipeline of `programs` did not start.
fn not_started(programs: &[String], error: &PipelineError) -> CmdError {
    match error {
        // C keeps 150 bytes of the name.
        PipelineError::Command(index, error) => with_reason(
            &format!(
                "couldn't execute \"{:.150}\"",
                programs.get(*index).map_or("", String::as_str)
            ),
            error,
        ),
        PipelineError::Plumbing(error) => with_reason("couldn't create pipe", error),
    }
}

/// `text: reason`, with the POSIX error code where the host's failure names an
/// errno.
#[must_use]
pub fn with_reason(text: &str, error: &HostError) -> CmdError {
    let reason = error.reason();
    let message = format!("{text}: {reason}");
    match host_posix_error_code(error, &reason) {
        Some(code) => CmdError::with_error_code(message, code),
        None => CmdError::new(message),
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
        let native = String::from_utf8_lossy(&native);
        if cfg!(windows) && force {
            leave_directory(host, fs, &native, release)?;
        }
        match remove(fs, &native, force) {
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

/// `Tcl_FSRemoveDirectory`: Windows removes no directory that holds the
/// working directory, so that one moves up first.
fn leave_directory(
    host: &dyn Host,
    fs: &dyn Filesystem,
    path: &str,
    release: TclVersion,
) -> Result<(), CmdError> {
    let env = host.env();
    if !fs.metadata(path).is_ok_and(|meta| meta.is_dir) {
        return Ok(());
    }
    let normalized = |name: &str| crate::path::normalize(name.as_bytes(), release, env, Some(fs));
    let directory = normalized(path)?;
    let current = normalized(&env.cwd()?)?;
    if current
        .strip_prefix(directory.as_slice())
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(b"/"))
    {
        let parent = crate::path::dirname(&directory, PathReading::of_release(release));
        let _ = env.chdir(&String::from_utf8_lossy(&parent));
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
            children: vec![(42, exit)],
            stdout: Vec::new(),
            stderr: Vec::new(),
        }
    }

    #[test]
    fn a_clean_exit_is_no_failure() {
        assert_eq!(
            child_failure(&output(ChildExit::Exited(0)), "", TclVersion::V9_0),
            None
        );
    }

    #[test]
    fn a_non_zero_exit_reports_childstatus() {
        assert_eq!(
            child_failure(&output(ChildExit::Exited(3)), "", TclVersion::V9_0),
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
            child_failure(&output(killed), "", TclVersion::V9_0),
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
            child_failure(&output(killed), "", TclVersion::V9_0).and_then(|(_, code)| code),
            Some("CHILDKILLED 42 {unknown signal} {unknown signal}".into())
        );
    }

    #[test]
    fn stderr_output_replaces_the_text_and_keeps_the_code() {
        assert_eq!(
            child_failure(&output(ChildExit::Exited(0)), "err\n", TclVersion::V9_0),
            Some(("err\n".into(), None))
        );
        assert_eq!(
            child_failure(&output(ChildExit::Exited(2)), "err\n", TclVersion::V9_0),
            Some(("err\n".into(), Some("CHILDSTATUS 42 2".into())))
        );
    }

    #[test]
    fn failures_add_up_before_8_6() {
        let killed = ChildExit::Killed {
            signal: 9,
            name: Some("SIGKILL"),
        };
        let output = ExecOutput {
            children: vec![(1, ChildExit::Exited(4)), (2, killed)],
            stdout: Vec::new(),
            stderr: Vec::new(),
        };
        let code = Some("CHILDKILLED 2 SIGKILL {kill signal}".to_owned());
        assert_eq!(
            child_failure(&output, "", TclVersion::V8_5),
            Some((
                "child killed: kill signal\nchild process exited abnormally".into(),
                code.clone()
            ))
        );
        assert_eq!(
            child_failure(&output, "", TclVersion::V8_6),
            Some(("child process exited abnormally".into(), code))
        );
    }
}
