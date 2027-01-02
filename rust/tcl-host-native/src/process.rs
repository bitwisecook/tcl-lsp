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

//! Subprocesses and the pipelines `exec` builds of them.

use std::borrow::Cow;
use std::cell::RefCell;
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{PipeReader, PipeWriter, Read as _, Seek as _, Write as _};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use tcl_platform::{
    ChildExit, ErrorStream, ExecOutput, HostError, Pipeline, PipelineChannel, PipelineChildren,
    PipelineCommand, PipelineError, Process, RedirectMode, Stream,
};

#[cfg(windows)]
use crate::windows_command;
use crate::{NativeEnv, map_io, open_file};

/// Runs subprocesses in the host's environment: the process's own, with the
/// [`NativeEnv`] overrides applied.
pub(crate) struct NativeProcess {
    env: NativeEnv,
    /// Children nobody waits for, reaped when the next pipeline starts.
    detached: RefCell<Vec<Child>>,
}

impl Process for NativeProcess {
    fn open(&self, path: &str, mode: RedirectMode) -> Result<File, HostError> {
        let mut options = OpenOptions::new();
        match mode {
            RedirectMode::Read => options.read(true),
            RedirectMode::Write => options.write(true).create(true).truncate(true),
            RedirectMode::Append => options.append(true).create(true),
        };
        open_file(&options, path).map_err(|e| map_io(&e))
    }

    fn run(&self, pipeline: Pipeline) -> Result<ExecOutput, PipelineError> {
        let mut captured = error_file(&pipeline)?;
        let Started { children, output } = self.start(pipeline, captured.as_ref())?;
        let mut stdout = Vec::new();
        if let Some(mut output) = output {
            output.read_to_end(&mut stdout).map_err(plumbing)?;
        }
        let mut children = Children {
            children,
            captured: captured.take(),
        };
        let mut finished = children.wait().map_err(PipelineError::Plumbing)?;
        finished.stdout = stdout;
        Ok(finished)
    }

    fn detach(&self, mut pipeline: Pipeline) -> Result<Vec<u32>, PipelineError> {
        pipeline.output.get_or_insert(Stream::Stdout);
        let Started { children, .. } = self.start(pipeline, None)?;
        let pids = children.iter().map(Child::id).collect();
        self.detached.borrow_mut().extend(children);
        Ok(pids)
    }

    fn connect(
        &self,
        mut pipeline: Pipeline,
        reads: bool,
        writes: bool,
    ) -> Result<PipelineChannel, PipelineError> {
        let captured = error_file(&pipeline)?;
        let mut input = None;
        if writes && pipeline.input.is_none() {
            let (far, near) = std::io::pipe().map_err(plumbing)?;
            pipeline.input = Some(Stream::File(Rc::new(pipe_file(far))));
            input = Some(pipe_file(near));
        }
        if !reads {
            pipeline.output.get_or_insert(Stream::Stdout);
        }
        let Started { children, output } = self.start(pipeline, captured.as_ref())?;
        Ok(PipelineChannel {
            output: output.map(pipe_file),
            input,
            pids: children.iter().map(Child::id).collect(),
            children: Box::new(Children { children, captured }),
        })
    }
}

struct Children {
    children: Vec<Child>,
    /// Where their standard error went.
    captured: Option<File>,
}

impl PipelineChildren for Children {
    fn wait(&mut self) -> Result<ExecOutput, HostError> {
        let children = self
            .children
            .iter_mut()
            .map(|child| Ok((child.id(), child_exit(child.wait()?))))
            .collect::<std::io::Result<_>>()
            .map_err(|e| map_io(&e))?;
        let mut stderr = Vec::new();
        if let Some(file) = &mut self.captured {
            file.rewind()
                .and_then(|()| file.read_to_end(&mut stderr))
                .map_err(|e| map_io(&e))?;
        }
        Ok(ExecOutput {
            children,
            stdout: Vec::new(),
            stderr,
        })
    }
}

fn before_nul(text: &OsStr) -> Cow<'_, OsStr> {
    if text.as_encoded_bytes().contains(&0) {
        let text = text.to_string_lossy();
        let head = text.split('\0').next().unwrap_or_default();
        return Cow::Owned(head.into());
    }
    Cow::Borrowed(text)
}

impl NativeProcess {
    pub(crate) fn new(env: NativeEnv) -> Self {
        Self {
            env,
            detached: RefCell::default(),
        }
    }

    /// Start every command of `pipeline`. When one cannot start, the ones
    /// before it are left to run by themselves.
    fn start(&self, pipeline: Pipeline, captured: Option<&File>) -> Result<Started, PipelineError> {
        self.detached
            .borrow_mut()
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        let mut children = Vec::with_capacity(pipeline.commands.len());
        let output = self.spawn(pipeline, captured, &mut children);
        match output {
            Ok(output) => Ok(Started { children, output }),
            Err(error) => {
                self.detached.borrow_mut().extend(children);
                Err(error)
            }
        }
    }

    fn spawn(
        &self,
        pipeline: Pipeline,
        captured: Option<&File>,
        children: &mut Vec<Child>,
    ) -> Result<Option<PipeReader>, PipelineError> {
        let (output, reader) = if let Some(stream) = pipeline.output {
            (Sink::Stream(stream), None)
        } else {
            let (reader, writer) = std::io::pipe().map_err(plumbing)?;
            (Sink::Pipe(writer), Some(reader))
        };
        let error = |output: &Sink, last: &Sink| match (&pipeline.error, captured) {
            // The child's standard output takes its place before its standard
            // error does, so `2>@stdout` finds the new one, as in C.
            (ErrorStream::To(Stream::Stdout), _) => output.stdio(),
            (ErrorStream::To(stream), _) => stream_stdio(stream),
            (ErrorStream::Captured, Some(file)) => Ok(file.try_clone()?.into()),
            (ErrorStream::Captured, None) => stream_stdio(&Stream::Stderr),
            (ErrorStream::Output, _) => last.stdio(),
        };
        let mut input =
            stream_stdio(pipeline.input.as_ref().unwrap_or(&Stream::Stdin)).map_err(plumbing)?;
        let last = pipeline.commands.len().saturating_sub(1);
        for (index, command) in pipeline.commands.iter().enumerate() {
            let (next, pipe) = if index == last {
                (Stdio::null(), None)
            } else {
                let (reader, writer) = std::io::pipe().map_err(plumbing)?;
                (reader.into(), Some(Sink::Pipe(writer)))
            };
            let stdout = pipe.as_ref().unwrap_or(&output);
            let stderr = if command.joins_error && pipe.is_some() {
                stdout.stdio()
            } else {
                error(stdout, &output)
            };
            #[cfg(windows)]
            let command = &self
                .resolved(command)
                .ok_or(PipelineError::Command(index, HostError::NotFound))?;
            let child = self
                .command(command)
                .stdin(std::mem::replace(&mut input, next))
                .stdout(stdout.stdio().map_err(plumbing)?)
                .stderr(stderr.map_err(plumbing)?)
                .spawn()
                .map_err(|e| PipelineError::Command(index, map_io(&e)))?;
            children.push(child);
        }
        Ok(reader)
    }

    /// `command` with the file it runs for its name.
    #[cfg(windows)]
    fn resolved(&self, command: &PipelineCommand) -> Option<PipelineCommand> {
        let mut command = command.clone();
        let name = command.words.first_mut()?;
        let file = windows_command::program(
            &native_word(name),
            self.env.value(OsStr::new("PATH")).as_deref(),
            self.env.value(OsStr::new("SystemRoot")).as_deref(),
            self.env
                .value(OsStr::new("NoDefaultCurrentDirectoryInExePath"))
                .is_none(),
        )?;
        *name = file.to_string_lossy().into_owned().into_bytes();
        Some(command)
    }

    fn command(&self, command: &PipelineCommand) -> Command {
        let mut words = command.words.iter().map(|word| native_word(word));
        let mut process = Command::new(words.next().unwrap_or_default());
        #[cfg(not(windows))]
        process.args(words);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;

            let words: Vec<String> = words
                .map(|word| word.to_string_lossy().into_owned())
                .collect();
            for word in windows_command::quoted(words.iter().map(String::as_str)) {
                process.raw_arg(word);
            }
        }
        for (key, value) in self.env.overrides.borrow().iter() {
            // A NUL cannot reach a child's environment: C's `environ` cuts
            // there, and `Command` would refuse to spawn at all.
            if key.as_encoded_bytes().contains(&0) {
                continue;
            }
            match value {
                Some(value) => process.env(key, before_nul(value)),
                None => process.env_remove(key),
            };
        }
        process
    }
}

struct Started {
    children: Vec<Child>,
    /// The end to read the captured output from.
    output: Option<PipeReader>,
}

/// Where a command writes.
enum Sink {
    Stream(Stream),
    Pipe(PipeWriter),
}

impl Sink {
    fn stdio(&self) -> std::io::Result<Stdio> {
        match self {
            Self::Stream(stream) => stream_stdio(stream),
            Self::Pipe(writer) => Ok(writer.try_clone()?.into()),
        }
    }
}

fn stream_stdio(stream: &Stream) -> std::io::Result<Stdio> {
    Ok(match stream {
        // Only an input is ever `Stdin`.
        Stream::Stdin => Stdio::inherit(),
        Stream::Stdout => std::io::stdout().into(),
        Stream::Stderr => std::io::stderr().into(),
        Stream::File(file) => file.try_clone()?.into(),
        Stream::Data(bytes) => {
            let mut file = scratch_file()?;
            file.write_all(bytes)?;
            file.rewind()?;
            file.into()
        }
    })
}

/// The file `pipeline`'s standard error is captured into, if it is.
fn error_file(pipeline: &Pipeline) -> Result<Option<File>, PipelineError> {
    match pipeline.error {
        ErrorStream::Captured => scratch_file().map(Some).map_err(plumbing),
        _ => Ok(None),
    }
}

#[cfg(unix)]
fn pipe_file(end: impl Into<std::os::fd::OwnedFd>) -> File {
    end.into().into()
}

/// No other platform makes pipes: [`std::io::pipe`] fails there.
#[cfg(not(any(unix, windows)))]
fn pipe_file<End>(_: End) -> File {
    unreachable!("a pipe on a platform without pipes")
}

#[cfg(windows)]
fn pipe_file(end: impl Into<std::os::windows::io::OwnedHandle>) -> File {
    end.into().into()
}

#[expect(clippy::needless_pass_by_value, reason = "passed to `map_err`")]
fn plumbing(error: std::io::Error) -> PipelineError {
    PipelineError::Plumbing(map_io(&error))
}

/// A temporary file that goes away with its last handle.
fn scratch_file() -> std::io::Result<File> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    loop {
        let serial = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("tcl{}_{serial}", std::process::id()));
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        #[cfg(windows)]
        {
            const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
            std::os::windows::fs::OpenOptionsExt::custom_flags(
                &mut options,
                FILE_FLAG_DELETE_ON_CLOSE,
            );
        }
        match options.open(&path) {
            Ok(file) => {
                #[cfg(unix)]
                std::fs::remove_file(&path)?;
                return Ok(file);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

/// A word as C's `execvp` takes it: it ends at the first NUL.
fn native_word(word: &[u8]) -> std::ffi::OsString {
    let word = word.split(|&byte| byte == 0).next().unwrap_or_default();
    #[cfg(unix)]
    {
        std::os::unix::ffi::OsStringExt::from_vec(word.to_vec())
    }
    #[cfg(not(unix))]
    {
        String::from_utf8_lossy(word).into_owned().into()
    }
}

#[cfg(unix)]
fn child_exit(status: std::process::ExitStatus) -> ChildExit {
    use std::os::unix::process::ExitStatusExt as _;
    match status.signal() {
        Some(signal) => ChildExit::Killed {
            signal,
            name: nix::sys::signal::Signal::try_from(signal)
                .ok()
                .map(nix::sys::signal::Signal::as_str),
        },
        None => ChildExit::Exited(status.code().unwrap_or(-1)),
    }
}

#[cfg(windows)]
fn child_exit(status: std::process::ExitStatus) -> ChildExit {
    windows_command::child_exit(status.code().unwrap_or(-1))
}

#[cfg(not(any(unix, windows)))]
fn child_exit(status: std::process::ExitStatus) -> ChildExit {
    ChildExit::Exited(status.code().unwrap_or(-1))
}
