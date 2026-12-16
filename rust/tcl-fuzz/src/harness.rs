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

//! Differential harness: run a script through both backends and compare.
//!
//! Each backend runs as a subprocess (so a hang or crash is contained and
//! killed on timeout) reading the script from a file. The outcome is the pair
//! `(stdout, status)`; a mismatch in either is a finding. A backend is not
//! hardcoded to `tclvm`/`tclsh` — [`run_backend`] takes any binary plus a
//! fixed set of leading arguments, so the same harness drives every backend
//! pair (`tclvm`↔`tclsh`, `runtime/rust`↔`tclsh`, `tclvm`↔`runtime/rust`; see
//! `engine.rs`).

#[cfg(unix)]
use std::io::Read;
use std::io::{self, Write as _};
#[cfg(unix)]
use std::os::fd::AsFd;
#[cfg(unix)]
use std::os::unix::process::ExitStatusExt as _;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

/// One backend's outcome on a script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Process exited; carries the **verbatim** stdout (lossy-UTF-8 decoded,
    /// but no whitespace or blank-line normalisation), stderr, and whether it
    /// reported an error (non-zero exit). Stderr is captured but, by default,
    /// only folded into the error flag — error *message* text legitimately
    /// differs between engines, so comparing it is opt-in (`--compare-error-text`,
    /// see [`compare_outcomes`]). Keeping stdout byte-faithful is what lets the
    /// differential harness see trailing-whitespace / trailing-blank-line
    /// divergences (`format "%-5s"` / `string repeat " "` padding) — the exact
    /// class of output bug it exists to catch.
    Ran {
        /// Verbatim stdout (no whitespace normalisation).
        stdout: String,
        /// Verbatim stderr (lossy-UTF-8 decoded), for triage and the optional
        /// error-text comparison. Not shown in a routine stdout/status diff.
        stderr: String,
        /// Whether the engine reported an error (non-zero exit).
        errored: bool,
    },
    /// The operating system reports that a signal terminated the process.
    Signalled {
        /// Signal number reported by the OS.
        signal: i32,
        /// Partial stdout captured before termination.
        stdout: String,
        /// Partial stderr captured before termination.
        stderr: String,
    },
    /// The process exceeded the wall-clock timeout (a hang).
    Timeout,
    /// The backend could not be launched (binary missing / spawn error).
    Unavailable(String),
}

/// How two backends' outcomes relate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Identical stdout and matching error status (and, when error-text
    /// comparison is enabled, matching stderr on a shared error).
    Match,
    /// stdout differed.
    StdoutMismatch,
    /// The subject terminated by signal or the engines reported different error status.
    StatusMismatch,
    /// Both engines errored, but their error message text differed — only
    /// produced when error-text comparison is explicitly requested (see
    /// [`compare_outcomes`]); folded into [`Verdict::Match`] otherwise, since error
    /// *wording* legitimately differs between independent implementations.
    ErrorTextMismatch,
    /// One engine hung.
    Timeout,
    /// The reference terminated by signal, leaving no result to compare.
    ReferenceCrash,
    /// A backend was unavailable — the script is skipped, not a finding.
    Skipped,
}

/// Run `script` through `binary`, invoked as `binary [args...] script_file`,
/// with a wall-clock `timeout`.
#[must_use]
pub fn run_backend(
    binary: &Path,
    args: &[String],
    script_file: &Path,
    timeout: Duration,
) -> Outcome {
    let child = match Command::new(binary)
        .args(args)
        .arg(script_file)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return Outcome::Unavailable(format!("{}: {e}", binary.display())),
    };

    #[cfg(unix)]
    let out = capture_with_deadline(child, timeout);
    #[cfg(not(unix))]
    let out = capture_after_exit(child, timeout);
    let out = match out {
        Ok(Some(out)) => out,
        Ok(None) => return Outcome::Timeout,
        Err(error) => return Outcome::Unavailable(format!("capture: {error}")),
    };
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    #[cfg(unix)]
    if let Some(signal) = out.status.signal() {
        return Outcome::Signalled {
            signal,
            stdout,
            stderr,
        };
    }
    Outcome::Ran {
        stdout,
        stderr,
        errored: !out.status.success(),
    }
}

const CHILD_POLL_INTERVAL: Duration = Duration::from_millis(5);

#[cfg(unix)]
fn capture_with_deadline(mut child: Child, timeout: Duration) -> io::Result<Option<Output>> {
    let result = capture(&mut child, timeout);
    if !matches!(result, Ok(Some(_))) {
        terminate_child(&mut child)?;
    }
    result
}

#[cfg(unix)]
fn terminate_child(child: &mut Child) -> io::Result<()> {
    if child.try_wait()?.is_some() {
        return Ok(());
    }
    if let Err(error) = child.kill() {
        return match child.try_wait() {
            Ok(Some(_)) => Ok(()),
            _ => Err(io::Error::other(format!("terminating backend: {error}"))),
        };
    }
    child.wait()?;
    Ok(())
}

#[cfg(unix)]
fn capture(child: &mut Child, timeout: Duration) -> io::Result<Option<Output>> {
    let start = Instant::now();
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    for pipe in [
        stdout_pipe.as_ref().map(AsFd::as_fd),
        stderr_pipe.as_ref().map(AsFd::as_fd),
    ]
    .into_iter()
    .flatten()
    {
        use nix::fcntl::{FcntlArg, OFlag, fcntl};
        let flags = OFlag::from_bits_retain(fcntl(pipe, FcntlArg::F_GETFL)?);
        fcntl(pipe, FcntlArg::F_SETFL(flags | OFlag::O_NONBLOCK))?;
    }

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut status = None;
    let mut buffer = [0; 8192];
    loop {
        // Read at most one chunk from each descriptor before checking the
        // deadline, even when a writer is continuously producing output.
        let read_stdout = read_capture(&mut stdout_pipe, &mut stdout, &mut buffer)?;
        let read_stderr = read_capture(&mut stderr_pipe, &mut stderr, &mut buffer)?;
        if status.is_none() {
            status = child.try_wait()?;
        }
        if let Some(status) = status
            && stdout_pipe.is_none()
            && stderr_pipe.is_none()
        {
            return Ok(Some(Output {
                status,
                stdout,
                stderr,
            }));
        }
        // A descendant can keep either descriptor open after the direct
        // child exits. Its remaining output is subject to the same deadline.
        let remaining = timeout.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Ok(None);
        }
        if !read_stdout && !read_stderr {
            wait_for_output(
                stdout_pipe.as_ref().map(AsFd::as_fd),
                stderr_pipe.as_ref().map(AsFd::as_fd),
                remaining.min(CHILD_POLL_INTERVAL),
            )?;
        }
    }
}

#[cfg(unix)]
fn read_capture(
    pipe: &mut Option<impl Read>,
    output: &mut Vec<u8>,
    buffer: &mut [u8],
) -> io::Result<bool> {
    let Some(reader) = pipe else {
        return Ok(false);
    };
    match reader.read(buffer) {
        Ok(0) => {
            *pipe = None;
            Ok(false)
        }
        Ok(count) => {
            output.extend_from_slice(&buffer[..count]);
            Ok(true)
        }
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

#[cfg(unix)]
fn wait_for_output(
    stdout: Option<std::os::fd::BorrowedFd<'_>>,
    stderr: Option<std::os::fd::BorrowedFd<'_>>,
    delay: Duration,
) -> io::Result<()> {
    use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
    let reader = |fd| PollFd::new(fd, PollFlags::POLLIN);
    let timeout = PollTimeout::try_from(delay.as_millis().max(1))
        .expect("poll delay is at most five milliseconds");
    let result = match (stdout, stderr) {
        (Some(out), Some(err)) => poll(&mut [reader(out), reader(err)], timeout),
        (Some(fd), None) | (None, Some(fd)) => poll(&mut [reader(fd)], timeout),
        // EOF can be observed just before the process becomes waitable.
        // Recheck promptly when neither pipe can wake the poll.
        (None, None) => poll(&mut [], 1_u8),
    };
    match result {
        Ok(_) | Err(nix::errno::Errno::EINTR) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(not(unix))]
fn capture_after_exit(mut child: Child, timeout: Duration) -> io::Result<Option<Output>> {
    // The portable Child pipes do not provide cancellable reads.
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(child.wait_with_output().unwrap_or_else(|_| Output {
                status,
                stdout: Vec::new(),
                stderr: Vec::new(),
            })));
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        std::thread::sleep(CHILD_POLL_INTERVAL);
    }
}

/// Compare two backends' outcomes. When `compare_error_text` is set, a run
/// where both engines errored is additionally checked for matching stderr
/// text, surfacing [`Verdict::ErrorTextMismatch`] on a difference instead of
/// silently folding it into [`Verdict::Match`]. Off (`false`) is the
/// long-standing default behaviour: independent implementations legitimately
/// word errors differently (e.g. "wrong # args" phrasing), so only status
/// (errored or not) is compared; on, it catches the rarer, more interesting
/// case of an engine reporting the *wrong kind* of error for the same
/// failure.
#[must_use]
// The unavailable-backend and reference-timeout arms both skip, but for
// distinct reasons worth keeping as separate arms.
#[allow(clippy::match_same_arms)]
pub fn compare_outcomes(
    reference: &Outcome,
    subject: &Outcome,
    compare_error_text: bool,
) -> Verdict {
    match (reference, subject) {
        (Outcome::Signalled { .. }, _) => Verdict::ReferenceCrash,
        (Outcome::Unavailable(_), _) | (_, Outcome::Unavailable(_)) => Verdict::Skipped,
        // A reference timeout means the *script* is pathological; skip it
        // rather than blame the subject.
        (Outcome::Timeout, _) => Verdict::Skipped,
        (_, Outcome::Timeout) => Verdict::Timeout,
        (_, Outcome::Signalled { .. }) => Verdict::StatusMismatch,
        (
            Outcome::Ran {
                stdout: rs,
                stderr: rerr,
                errored: re,
            },
            Outcome::Ran {
                stdout: ss,
                stderr: serr,
                errored: se,
            },
        ) => {
            if re != se {
                Verdict::StatusMismatch
            } else if !re && rs != ss {
                // Only compare stdout when neither errored (an errored run's
                // partial stdout is not meaningfully comparable).
                Verdict::StdoutMismatch
            } else if *re && compare_error_text && rerr != serr {
                Verdict::ErrorTextMismatch
            } else {
                Verdict::Match
            }
        }
    }
}

/// Write `script` to a fresh temp file and return its path. The caller removes
/// it. The file keeps a `.tcl` suffix so a `tclsh` shebang/source works.
pub fn write_script(dir: &Path, seed: u64, script: &str) -> std::io::Result<std::path::PathBuf> {
    let path = dir.join(format!("fuzz-{seed}.tcl"));
    let mut f = std::fs::File::create(&path)?;
    f.write_all(script.as_bytes())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ran(stdout: &str, errored: bool) -> Outcome {
        ran_with_stderr(stdout, "", errored)
    }

    fn ran_with_stderr(stdout: &str, stderr: &str, errored: bool) -> Outcome {
        Outcome::Ran {
            stdout: stdout.to_owned(),
            stderr: stderr.to_owned(),
            errored,
        }
    }

    /// Default-mode comparison (error text folded to a bool) — what every
    /// campaign used before `--compare-error-text` existed.
    fn compare(reference: &Outcome, subject: &Outcome) -> Verdict {
        compare_outcomes(reference, subject, false)
    }

    #[test]
    fn identical_is_match() {
        assert_eq!(
            compare(&ran("1\n2\n", false), &ran("1\n2\n", false)),
            Verdict::Match
        );
    }

    #[test]
    fn stdout_divergence_flagged() {
        assert_eq!(
            compare(&ran("1\n", false), &ran("2\n", false)),
            Verdict::StdoutMismatch
        );
    }

    #[test]
    fn status_divergence_flagged() {
        assert_eq!(
            compare(&ran("", true), &ran("", false)),
            Verdict::StatusMismatch
        );
        // Both error → match (error messages aren't compared).
        assert_eq!(compare(&ran("x", true), &ran("y", true)), Verdict::Match);
    }

    #[cfg(unix)]
    fn run_shell(command: &str, timeout: Duration) -> Outcome {
        run_backend(
            Path::new("/bin/sh"),
            &["-c".to_owned(), command.to_owned()],
            Path::new("unused.tcl"),
            timeout,
        )
    }

    #[cfg(unix)]
    #[test]
    fn large_stdout_and_stderr_are_captured_byte_for_byte() {
        let outcome = run_shell(
            "head -c 262144 /dev/zero; printf '\n '; head -c 262145 /dev/zero >&2; printf '\n\n' >&2",
            Duration::from_secs(2),
        );
        let stdout = "\0".repeat(262_144) + "\n ";
        let stderr = "\0".repeat(262_145) + "\n\n";
        assert!(
            matches!(
                &outcome,
                Outcome::Ran { stdout: out, stderr: err, errored: false }
                    if out == &stdout && err == &stderr
            ),
            "expected complete stdout and stderr",
        );
    }

    #[cfg(unix)]
    #[test]
    fn small_output_and_nonzero_status_are_captured() {
        assert_eq!(
            run_shell(
                "printf 'out '; printf 'error\n' >&2; exit 7",
                Duration::from_secs(2)
            ),
            Outcome::Ran {
                stdout: "out ".to_owned(),
                stderr: "error\n".to_owned(),
                errored: true,
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn capture_includes_delayed_output_before_descendant_closes_pipes() {
        assert_eq!(
            run_shell(
                "(sleep 0.1; printf child >&2) & printf parent",
                Duration::from_secs(2)
            ),
            Outcome::Ran {
                stdout: "parent".to_owned(),
                stderr: "child".to_owned(),
                errored: false,
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn capture_respects_timeout_when_a_descendant_holds_the_pipes_open() {
        assert_eq!(
            run_shell("sleep 2 & exit 0", Duration::from_millis(100)),
            Outcome::Timeout
        );
    }

    #[cfg(unix)]
    #[test]
    fn capture_respects_timeout_while_the_process_is_alive() {
        assert_eq!(
            run_shell("printf starting; exec sleep 2", Duration::from_millis(100)),
            Outcome::Timeout
        );
    }

    #[cfg(unix)]
    #[test]
    fn signal_is_not_an_ordinary_exit() {
        let run = |command: &str| {
            run_backend(
                Path::new("/bin/sh"),
                &["-c".to_owned(), command.to_owned()],
                Path::new("unused.tcl"),
                Duration::from_secs(2),
            )
        };
        let success = run("exit 0");
        let failure = run("exit 1");
        // Shells may encode a signal in an ordinary exit value. Only a
        // signal reported by the OS counts as a signal termination.
        let encoded_exit = run("exit 143");
        let killed = run("kill -TERM $$");
        assert_eq!(success, ran("", false));
        assert_eq!(failure, ran("", true));
        assert_eq!(encoded_exit, failure);
        assert_ne!(killed, failure);
        assert_eq!(
            format!("{:?}", compare(&killed, &success)),
            "ReferenceCrash"
        );
        assert_eq!(
            format!("{:?}", compare(&killed, &failure)),
            "ReferenceCrash"
        );
        assert_eq!(compare(&success, &killed), Verdict::StatusMismatch);
        assert_eq!(compare(&failure, &killed), Verdict::StatusMismatch);
    }

    #[test]
    fn subject_timeout_flagged_reference_timeout_skipped() {
        assert_eq!(
            compare(&ran("", false), &Outcome::Timeout),
            Verdict::Timeout
        );
        assert_eq!(
            compare(&Outcome::Timeout, &ran("", false)),
            Verdict::Skipped
        );
    }

    #[test]
    fn unavailable_backend_skips() {
        assert_eq!(
            compare(&Outcome::Unavailable("x".into()), &ran("", false)),
            Verdict::Skipped
        );
    }

    #[test]
    fn trailing_whitespace_divergence_is_a_finding() {
        // A padding/whitespace difference (`format "%-5s"`,
        // `string repeat " "`) must surface as a StdoutMismatch, not be
        // normalised away into a false Match.
        assert_eq!(
            compare(&ran("x    \n", false), &ran("x\n", false)),
            Verdict::StdoutMismatch
        );
    }

    #[test]
    fn trailing_blank_line_divergence_is_a_finding() {
        assert_eq!(
            compare(&ran("x\n\n", false), &ran("x\n", false)),
            Verdict::StdoutMismatch
        );
    }

    #[test]
    fn byte_identical_stdout_still_matches() {
        assert_eq!(
            compare(&ran("x    \n", false), &ran("x    \n", false)),
            Verdict::Match
        );
    }

    #[test]
    fn error_text_differs_but_folded_to_match_by_default() {
        // In the default mode, two engines that both error but
        // disagree on the message text are a Match — wording legitimately
        // differs between independent implementations.
        let a = ran_with_stderr("", "wrong # args: should be \"foo x\"", true);
        let b = ran_with_stderr("", "not enough arguments", true);
        assert_eq!(compare(&a, &b), Verdict::Match);
    }

    #[test]
    fn error_text_comparison_is_opt_in() {
        let a = ran_with_stderr("", "wrong # args: should be \"foo x\"", true);
        let b = ran_with_stderr("", "not enough arguments", true);
        assert_eq!(compare_outcomes(&a, &b, true), Verdict::ErrorTextMismatch);
        // Same text, both errored, error-text comparison on → still Match.
        let c = ran_with_stderr("", "boom", true);
        let d = ran_with_stderr("", "boom", true);
        assert_eq!(compare_outcomes(&c, &d, true), Verdict::Match);
    }

    #[test]
    fn error_text_comparison_never_fires_on_a_status_mismatch() {
        // One side errored and the other didn't: that's StatusMismatch
        // regardless of the (incomparable) stderr contents.
        let a = ran_with_stderr("", "boom", true);
        let b = ran_with_stderr("ok", "", false);
        assert_eq!(compare_outcomes(&a, &b, true), Verdict::StatusMismatch);
    }
}
