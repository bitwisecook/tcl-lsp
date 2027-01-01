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

//! Commands and builtins.
//!
//! A [`Command`] is either a native builtin or a user procedure. Procs are
//! dispatched by the engine (not here) so a call pushes an activation rather
//! than recursing (steering §8b); builtins run synchronously and return a
//! completion.

use std::rc::Rc;

use tcl_cmd_core::CmdError;
use tcl_cmd_core::index::read_c_int;
use tcl_cmd_core::interp_limit::LimitType;
use tcl_dialect::TclVersion;
use tcl_registry::shipped_ensembles;
use tcl_runtime_api::completion_options::{self as shared_options, ErrorOptions, OptionValue};
use tcl_runtime_api::error_stack::{ErrorStackValueError, validate_error_stack};
use tcl_runtime_api::{Code, CommandEvaluation, Completion, NsId, OoId};
use tcl_syntax::formal_params::{has_trailing_args, parse_formal_parameters};

use crate::cmd_frames::ScriptFrame;
use crate::error::TclError;
use crate::interp::{
    IncrDispatch, Vm, canonical_ns_name, err, err_wrong_args, key_holder_and_tail_unrooted, ok,
};
use crate::value::Value;

/// A native builtin: receives argv *without* the command name (Tcl's `objv[1..]`).
pub type BuiltinFn = fn(&mut Vm, &[Value]) -> Completion<Value>;

/// A command implemented by an **embedder**, not by the VM.
///
/// [`BuiltinFn`] is a bare function pointer, so it can only implement a
/// command whose whole state is the interpreter's. An embedder registering a
/// command — a `SpecTcl` emitter verb collecting what a hook body emitted, a
/// shimmed C extension holding its `ClientData` — needs to carry state of its
/// own, which is what this trait is for: the VM stores it behind an `Rc` and
/// hands it the same `(&mut Vm, argv)` a builtin gets.
///
/// `&self` rather than `&mut self` because the VM is re-entrant (a registered
/// command can evaluate a script that calls it again), so an implementation
/// that mutates keeps its state in a `Cell`/`RefCell` and decides for itself
/// what re-entry means.
pub trait NativeCommand {
    /// Run the command. `args` excludes the command name, exactly as
    /// [`BuiltinFn`] receives it.
    fn invoke(&self, vm: &mut Vm, args: &[Value]) -> Completion<Value>;

    /// The command is gone.
    fn deleted(&self, _vm: &mut Vm) {}
}

/// A procedure parameter: a name with an optional default.
#[derive(Clone)]
pub struct Param {
    /// Parameter name.
    pub name: String,
    /// Default value, if the parameter is optional.
    pub default: Option<Value>,
}

/// A user procedure: parameters plus the pre-compiled body.
#[derive(Clone)]
pub struct ProcDef {
    /// Shared by every relocated or recompiled copy of one definition, so a
    /// running body can be matched to the command that now holds it.
    pub(crate) identity: Rc<()>,
    /// Canonical (namespace-qualified, no leading `::`) proc name.
    pub name: String,
    /// Stable namespace-table token and simple tail that bind the command.
    /// Kept separate from the body namespace because `apply`'s private proc is
    /// stored under `::tcl::apply` while its body runs in the lambda namespace.
    pub command_ns_id: tcl_core_types::NsId,
    /// Simple command-table name paired with [`Self::command_ns_id`].
    pub simple_name: String,
    /// The namespace the body executes in (canonical; `""` = global).
    pub namespace: String,
    /// That namespace's **token** — C's `procPtr->cmdPtr->nsPtr`, which is what
    /// `TclProcInterpProc` hands `Tcl_PushCallFrame`. The spelling alone is not
    /// the identity: a namespace deleted while this procedure's frame was
    /// running is retained under its old token while a wholly separate one may
    /// already answer to the same name, and the body belongs to the first.
    pub ns_id: tcl_core_types::NsId,
    /// Formal parameters in order.
    pub params: Vec<Param>,
    /// Whether the last parameter is the `args` catch-all.
    pub has_args: bool,
    /// Pre-compiled body bytecode and its VM-local provenance.
    pub(crate) body: crate::compiled::CompiledUnit,
    /// Original body source text — used by `info body`.
    pub body_src: Value,
    /// Physical file and first line of a literal definition body.
    pub(crate) body_location: Option<crate::cmd_frames::FrameOrigin>,
    /// Overrides the leading token of the `wrong # args` usage message. `None`
    /// uses the (simple) proc name; `apply` sets `"apply lambdaExpr"` so the
    /// message reads `wrong # args: should be "apply lambdaExpr …"` rather than
    /// leaking the internal temp proc name (apply-4.*).
    pub usage_name: Option<String>,
    /// Exact invocation words for proc-like adapters whose registered command
    /// is an implementation detail (`apply` lambdas and `TclOO` method bodies).
    /// Ordinary procs derive them from the dispatched head and arguments.
    pub(crate) call_identity: Option<Vec<Value>>,
    /// For an `apply` lambda, the lambda expression C names in the
    /// `(lambda term "…" line N)` errorInfo frame in place of a procedure's.
    pub(crate) lambda_term: Option<Value>,
}

/// A registered command.
#[derive(Clone)]
pub enum Command {
    /// A native Rust handler.
    Builtin(BuiltinFn),
    /// An embedder-registered handler carrying its own state
    /// ([`NativeCommand`]) — the extension-registration path, used by the
    /// `SpecTcl` hook host's emitter verbs.
    Native(Rc<dyn NativeCommand>),
    /// A user procedure (dispatched by the engine, which pushes an activation).
    Proc(Rc<ProcDef>),
    /// An `interp alias` — invoking the command evaluates these target words
    /// (the target command plus any fixed prefix arguments) with the call's own
    /// arguments appended.
    Alias(Rc<Vec<Value>>),
    /// A cross-interp `interp alias` whose target runs in a DIFFERENT
    /// interpreter (parent, child, sibling, or any node reachable through the
    /// shared engine): invoking it switches the engine to `target` and
    /// evaluates the target words there at its global frame (C's
    /// `TclAliasObjCmd` → `Tcl_EvalObjv(targetInterp, …)`).  The target interp
    /// is addressed by stable [`crate::interp::InterpId`], so it can be a
    /// child, the owning parent, or a sibling reached via the parent, and it
    /// works whether the current interp is executing at top level or is
    /// re-entered deeper on the stack.
    CrossAlias {
        /// The interpreter the target words run in.
        target: crate::interp::InterpId,
        /// Target command + fixed prefix arguments.
        words: Rc<Vec<Value>>,
    },
    /// A child interpreter addressable as a command (`$child eval …`): the id
    /// addresses the child in the engine's interp arena. Invoking it dispatches
    /// the `interp` ensemble restricted to that child.
    ChildInterp(crate::interp::InterpId),
    /// A `namespace ensemble` — invoking `cmd sub args…` resolves `sub` against
    /// the ensemble's subcommands and dispatches to the mapped target.
    Ensemble(Rc<tcl_cmd_core::ensemble::EnsembleToken<EnsembleDef, String>>),
    /// A `TclOO` object or class (`Foo create obj` / `obj method …`): the stable
    /// token keys into the interp's `oo` state (`OoState::objects`/`classes`).
    /// Invoking it dispatches `method args…` against the object (`oo_dispatch`).
    /// Analogous to [`Command::ChildInterp`] — a command backed by a Vm-side
    /// table keyed by identity rather than the mutable command name.
    Object(OoId),
}

/// A `namespace ensemble create`d command (`tclEnsemble.c`).
#[derive(Clone)]
pub struct EnsembleDef {
    /// The namespace whose exported commands form the default subcommand set and
    /// against which an unmapped subcommand `sub` resolves to `namespace::sub`.
    pub namespace: NsId,
    /// `-map`: subcommand → target command prefix (already qualified).
    ///
    /// An association list, not a hash map: C stores the map as a Tcl dict and
    /// `namespace ensemble configure -map` reads it back in **insertion
    /// order**, so the order is observable and must round-trip. (The runtime's
    /// `EnsembleMap` is the same shape for the same reason.) Ensembles have a
    /// handful of subcommands, so linear lookup is not a concern.
    pub map: Vec<(String, Vec<Value>)>,
    /// `-subcommands`: the explicit subcommand list, or `None` to use the
    /// namespace's exported commands.
    pub subcommands: Option<Vec<String>>,
    /// `-prefixes`: whether an unambiguous prefix of a subcommand resolves.
    pub prefixes: bool,
    /// `-parameters`: formal parameter names that precede the subcommand word
    /// (`ens p1 p2 sub arg…`); their values thread in after the resolved
    /// target prefix (`target p1 p2 arg…`). Empty for an ordinary ensemble.
    pub parameters: Vec<String>,
    /// `-unknown`: a handler prefix invoked when no subcommand matches.
    pub unknown: Option<Vec<Value>>,
}

impl EnsembleDef {
    /// The `-map` entry the subcommand `word` selects. `None` where nothing
    /// maps it.
    pub(crate) fn member_entry(&self, word: &str) -> Option<&(String, Vec<Value>)> {
        let names: Vec<&str> = match &self.subcommands {
            Some(list) => list.iter().map(String::as_str).collect(),
            None => self.map.iter().map(|(name, _)| name.as_str()).collect(),
        };
        let index =
            tcl_cmd_core::ensemble::resolve_subcommand(&names, word.as_bytes(), self.prefixes)?;
        self.map.iter().find(|(name, _)| name == names[index])
    }
}

/// Whether two `-map` entries give one subcommand the same command.
pub(crate) fn ensemble_entries_agree(
    (name, prefix): &(String, Vec<Value>),
    (other_name, other_prefix): &(String, Vec<Value>),
) -> bool {
    let ([target], [other_target]) = (prefix.as_slice(), other_prefix.as_slice()) else {
        return false;
    };
    name == other_name
        && target.to_str().trim_start_matches("::")
            == other_target.to_str().trim_start_matches("::")
}

/// Register the builtin set on `vm`.
pub(crate) fn register_builtins(vm: &mut Vm) {
    vm.register("set", cmd_set);
    vm.register("puts", cmd_puts);
    vm.register("source", cmd_source);
    vm.register("tcl::build-info", cmd_build_info);
    vm.register("interp", cmd_interp);
    vm.register("rename", cmd_rename);
    vm.register("eval", cmd_eval);
    vm.register("apply", cmd_apply);
    vm.register("incr", cmd_incr);
    vm.register("expr", cmd_expr);
    vm.register("proc", cmd_proc);
    vm.register("return", cmd_return_command);
    vm.register("const", cmd_const);
    vm.register("tailcall", cmd_tailcall);
    vm.register("time", cmd_time);
    vm.register("timerate", cmd_timerate);
    vm.register("::tcl::unsupported::timerate", cmd_timerate);
    vm.declare_namespace_exports("tcl::unsupported", &["*"]);
    vm.register("encoding", cmd_encoding);
    vm.register("error", cmd_error);
    vm.register("break", cmd_break);
    vm.register("continue", cmd_continue);
    vm.register("catch", cmd_catch);
    vm.register("global", cmd_global);
    vm.register("upvar", cmd_upvar);
    vm.register("uplevel", cmd_uplevel);
    vm.register("variable", cmd_variable);
    vm.register("unset", cmd_unset);
    vm.register("subst", cmd_subst);
    vm.register("auto_load", cmd_auto_load);
    vm.register("auto_import", |_, _| ok(Value::empty()));
    vm.register("exit", cmd_exit);
    crate::cmd_array::register(vm);
    crate::cmd_chan::register(vm);
    crate::cmd_clock::register(vm);
    crate::cmd_control::register(vm);
    crate::cmd_list::register(vm);
    crate::cmd_dict::register(vm);
    crate::cmd_file::register(vm);
    crate::cmd_format::register(vm);
    crate::cmd_info::register(vm);
    crate::cmd_math::register(vm);
    crate::cmd_binary::register(vm);
    crate::cmd_mathop::register(vm);
    crate::cmd_lseq::register(vm);
    crate::cmd_math::register_list_math(vm);
    crate::cmd_prefix::register(vm);
    crate::cmd_namespace::register(vm);
    crate::cmd_package::register(vm);
    crate::cmd_regexp::register(vm);
    crate::cmd_switch::register(vm);
    crate::cmd_trace::register(vm);
    crate::cmd_try::register(vm);
    crate::cmd_oo::register(vm);
    crate::cmd_coro::register(vm);
    crate::cmd_event::register(vm);
    crate::cmd_thread::register(vm);
    crate::cmd_unicode::register(vm);
    // `string` last, as the registration order has always had it.
    crate::cmd_string::register(vm);
    crate::cmd_ensemble::register(vm);
    crate::cmd_registry::select(vm);
    // With the command table complete, attach the registry's identities to the
    // builtins in it.
    vm.attach_identities();
    vm.select_release_namespaces();
}

/// `exit ?returnCode?` — request process termination with `returnCode`
/// (default 0). Matches `tclsh`: a non-integer code is an error.
///
/// The VM library never calls `std::process::exit` itself — that would kill an
/// embedding host (the debugger, `tcl-irule-test`, `f5 explain-flow
/// --simulate`) on any guest script that runs `exit`. Instead it records the
/// code on the interpreter and returns an unwinding completion; the standalone
/// `tclvm` CLI checks [`Vm::take_exit`] and performs the real process exit,
/// while embedders see a completion they can handle. Like C Tcl's `Tcl_Exit`
/// it is **not** catchable — `catch` re-propagates while an exit is pending.
fn cmd_exit(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let code = match args {
        [] => 0,
        [c] => match read_c_int(vm, c, vm.runtime_version()) {
            Ok(code) => code,
            Err(error) => return completion_from_cmd_error(error),
        },
        _ => return err("wrong # args: should be \"exit ?returnCode?\""),
    };
    vm.set_exit(code);
    // Unwind everything with an error-coded completion (so it propagates through
    // proc boundaries, unlike `return`); `catch` re-propagates while the exit is
    // pending, and the driver consumes the code before the message is surfaced.
    Completion::new(
        Code::Error,
        Value::string(format!("exit {code}")),
        Value::empty(),
    )
}

/// `set varName ?newValue?` — read or write a scalar.
pub(crate) fn cmd_set(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let compiled = vm.pending.release_compiled.take().is_some();
    match args {
        [name] => {
            let n = name.to_str();
            // `set varName` is a variable read, so it fires read traces (like
            // the `$var` opcode path) — and a trace may create the variable
            // before the read resolves (tcltest's `SafeFetch` lazily
            // initialises a constraint this way).
            match vm.read_var_traced_or_miss(&n) {
                Ok(Ok(value)) => ok(value),
                Ok(Err(miss)) => {
                    let lookup = if compiled {
                        vm.compiled_variable_lookup(&n)
                    } else {
                        tcl_cmd_core::VarLookup::Name
                    };
                    vm.traced_read_miss(&n, miss, lookup)
                }
                Err(c) => c,
            }
        }
        [name, value] => match vm.store_var_result(&name.to_str(), value.clone()) {
            Ok(stored) => ok(stored),
            Err(e) => e,
        },
        _ => err("wrong # args: should be \"set varName ?newValue?\""),
    }
}

/// `source` — read a file and evaluate it
/// as a script in the current context.
///
/// Both runtimes use the shared source option parser and channel decoder.
/// A file read inside a selected package loader is recorded for
/// `package files` before it is decoded, unless Tcl 9's `-nopkg` is given.
fn cmd_source(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let version = vm.runtime_version();
    let parsed = match tcl_registry::commands::tcl::parse_source_args(version, args.len(), || {
        args[0].to_text().as_bytes().to_vec()
    }) {
        Ok(parsed) => parsed,
        Err(error) => return completion_from_cmd_error(error),
    };
    let filename = args[parsed.file].clone();
    let path = filename.to_str();
    // C converts the filename object before opening the file.
    let _ = vm.normalise_filename(&filename);
    let read = vm
        .host()
        .filesystem()
        .map_or(Err(tcl_platform::HostError::NotFound), |fs| fs.read(&path));
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(error) => {
            let reason = error.reason();
            let message = format!("couldn't read file \"{path}\": {reason}");
            return if let Some(code) =
                tcl_cmd_core::platform::host_posix_error_code(&error, &reason)
            {
                err_with_code(message, &code)
            } else {
                err(message)
            };
        }
    };
    if !parsed.nopkg {
        vm.note_package_file(&path);
    }
    let encoding = parsed.encoding.map(|at| args[at].to_str());
    let contents = match tcl_cmd_core::channel::decode_source_text(
        &bytes,
        &path,
        version,
        vm.system_encoding(),
        encoding.as_deref(),
    ) {
        Ok(text) => text,
        Err(error) => return completion_from_cmd_error(error),
    };
    contents.with_unicode(|text| vm.eval_sourced_file(&path, filename.clone(), text, &bytes))
}

/// `tcl::build-info ?option?` — report build-time configuration. With no
/// argument it returns the full build string; `patchlevel` / `version` /
/// `commit` return their fields and any other word queries a build flag,
/// which is absent (`0`) on this VM because it is a plain release build.
///
/// Both the string and the field split come from
/// [`tcl_dialect::build_info`] keyed by this VM's pinned release, so the
/// answer tracks `--tcl-version` instead of a hardcoded `9.0.4`, and cannot
/// disagree with `runtime/rust`. The registry gates the
/// command itself to `TCL90_PLUS`, matching `tclsh8.6`, where
/// `::tcl::build-info` is an invalid command name.
fn cmd_build_info(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let data = tcl_dialect::build_info::build_info(vm.runtime_version(), "tclvm");
    match args {
        [] => ok(Value::string(data)),
        [option] => ok(Value::string(tcl_dialect::build_info::query(
            &data,
            &option.to_str(),
        ))),
        _ => err("wrong # args: should be \"tcl::build-info ?option?\""),
    }
}

/// The script the words of an `eval` make: a sole one as it stands, several
/// concatenated.
pub(crate) fn eval_script_text(words: &[Value]) -> String {
    if let [single] = words {
        return single.to_str().to_string();
    }
    let texts: Vec<_> = words.iter().map(Value::to_str).collect();
    tcl_cmd_core::list::concat_strings(texts.iter().map(|text| &**text))
}

/// `eval arg ?arg ...?` — concatenate the arguments with spaces and evaluate the
/// result as a script in the current frame.
fn cmd_eval(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.is_empty() {
        return err("wrong # args: should be \"eval arg ?arg ...?\"");
    }
    let script = eval_script_text(args);
    // Defer the body to the *explicit* stack so a `yield` inside it stays
    // yieldable: compile it and hand it to the trampoline via
    // the pending eval request, which pushes a transparent script frame whose result
    // replaces this placeholder. The script frame adds the `("eval" body line N)`
    // errorInfo frame itself on error (eval-2.5; see `Frame::body_label`).
    // A body whose *later* commands do not parse still runs its clean prefix
    // before the error is raised (#1603): C parses one command at a time, so
    // the malformed tail is never reached until the commands ahead of it have
    // run.  `catch`/`try` already prepare their bodies this way.
    let evaluation = vm.script_evaluation_for("eval", args);
    match vm.prepare_script_commands_as(&script, evaluation) {
        Ok(prepared) => match prepared.prefix {
            Some(unit) => {
                vm.pending.eval = Some(crate::exec::EvalReq {
                    script: unit,
                    label: Some("eval"),
                    cleanup_proc: None,
                    fatal_tail: prepared.fatal_tail,
                    level: None,
                    location: vm.eval_words_frame(args, evaluation),
                });
                ok(Value::empty())
            }
            // Nothing in the body parses, so raising is all this `eval` does.
            None => prepared.fatal_tail.map_or_else(
                || ok(Value::empty()),
                |tail| vm.raise_fatal_body_tail(tail, "eval"),
            ),
        },
        Err(e) => err(e.message),
    }
}

/// Monotonic counter minting unique temporary command names for `apply`.
fn fresh_apply_name() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    // Canonical *unrooted* key form — `register_command` takes keys verbatim.
    format!("tcl::apply::lambda{n}")
}

/// Parse a lambda expression `{params body ?namespace?}` and define it as a
/// fresh internal proc, returning that proc's canonical name (`Err` with the
/// diagnostic on a malformed lambda).
///
/// Shared by `apply` and by `coroutine … apply …`. The caller owns the proc's
/// lifetime: `apply` deletes it right after the call; a coroutine keeps it alive
/// for the coroutine's life so the lambda body runs on the coroutine's *explicit
/// activation stack* (a `yield` inside it is then yieldable — the generic
/// `apply` path evaluates the body through a host-stack re-entry, which a
/// `yield` cannot cross).
pub(crate) fn build_lambda_proc(
    vm: &mut Vm,
    lambda: &Value,
    call_identity: Vec<Value>,
    location: Option<crate::cmd_frames::FrameOrigin>,
) -> Result<String, Completion<Value>> {
    let parts = match lambda.as_list() {
        Ok(p) => p,
        Err(c) => return Err(err(c.message)),
    };
    if parts.len() < 2 || parts.len() > 3 {
        return Err(err(format!(
            "can't interpret \"{}\" as a lambda expression",
            lambda.to_str()
        )));
    }
    let (params_vec, has_args) = match parse_params(&parts[0].to_str()) {
        Ok(p) => p,
        Err(e) => {
            // A malformed parameter list errors "while parsing the lambda": add
            // the `(parsing lambda expression "<lambda>")` context frame so the
            // enclosing `apply` INVOKE logs "invoked from within" (apply-2.*).
            vm.seed_error_info_frame(
                &e,
                &format!("\n    (parsing lambda expression \"{}\")", lambda.to_str()),
            );
            return Err(err(e));
        }
    };
    let body = parts[1].clone();
    // The optional third element is the namespace the body runs in (default
    // global). Resolve its written separator runs through the VM's one
    // namespace-key owner before both lookup and procedure compilation.
    let namespace = parts
        .get(2)
        .map_or_default(|v| canonical_ns_name(&v.to_str()).into_owned());
    if parts.len() == 3 && !vm.namespace_exists(&namespace) {
        // The message names the fully-qualified namespace: a relative third
        // element is resolved from the global namespace, so it is reported with a
        // leading `::` (apply-3.3 — `NONEXIST::…` → `::NONEXIST::…`).
        return Err(err(format!("namespace \"::{namespace}\" not found")));
    }
    let body_asm = vm
        .prepare_procedure_body(None, &params_vec, &namespace, &body.to_str())
        .map_err(completion_from_tcl_error)?;

    let name = fresh_apply_name();
    let ns_id = vm.definition_namespace_token(&namespace);
    let command_ns_id = vm.definition_namespace_token("tcl::apply");
    let body_location = location
        .and_then(|origin| origin.list_element(&lambda.to_str(), 1))
        .filter(|origin| origin.file.is_some())
        .map(|origin| crate::cmd_frames::FrameOrigin {
            // C finds the body's line without noting the lines it folds.
            folds: None,
            ..origin
        });
    vm.define_proc(ProcDef {
        identity: Rc::default(),
        name: name.clone(),
        command_ns_id,
        simple_name: String::from_utf8_lossy(tcl_syntax::naming::written_command_tail(
            name.as_bytes(),
        ))
        .into_owned(),
        namespace,
        ns_id,
        params: params_vec,
        has_args,
        body: body_asm,
        body_src: body,
        body_location,
        usage_name: Some("apply lambdaExpr".to_string()),
        call_identity: Some(call_identity),
        lambda_term: Some(lambda.clone()),
    });
    Ok(name)
}

/// `apply lambda ?arg ...?` — invoke an anonymous function `{params body ?ns?}`.
/// Implemented by binding the lambda to a temporary command and evaluating a
/// call, so parameter binding and `return` semantics match a normal proc.
///
/// Defers the call to the *explicit* stack via the pending eval request (like
/// `eval`/`uplevel`) rather than `Vm::eval_source`'s nested drive, so a `yield`
/// inside the lambda body stays yieldable, matching `coroutine c apply
/// {lambda}` (`cmd_coroutine` binds the lambda to an internal proc run on the
/// coroutine's own stack), including a bare `apply` called *from inside* a
/// coroutine body. `cleanup_proc` carries the temporary proc's name so it is
/// torn down once the deferred call completes, on every completion path.
fn cmd_apply(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((lambda, call_args)) = args.split_first() else {
        return err("wrong # args: should be \"apply lambdaExpr ?arg ...?\"");
    };
    let mut call_identity = Vec::with_capacity(args.len() + 1);
    call_identity.push(Value::string(vm.invoked_name().unwrap_or("apply")));
    call_identity.extend_from_slice(args);
    call_lambda(vm, lambda, call_args, call_identity)
}

/// Call `lambda` for the command whose words are `call_identity`.
pub(crate) fn call_lambda(
    vm: &mut Vm,
    lambda: &Value,
    call_args: &[Value],
    call_identity: Vec<Value>,
) -> Completion<Value> {
    let location = call_identity
        .len()
        .checked_sub(2)
        .and_then(|from_end| vm.literal_argument_location(from_end, lambda));
    let name = match build_lambda_proc(vm, lambda, call_identity, location) {
        Ok(n) => n,
        Err(c) => return c,
    };
    let mut words = Vec::with_capacity(call_args.len() + 1);
    words.push(Value::string(name.as_str()));
    words.extend_from_slice(call_args);
    let script = tcl_syntax::list::join_list(words.iter().map(Value::to_str));
    match vm.compile_script_cached(&script) {
        Ok(script) => {
            // The call receives the arguments themselves.
            script.literal_values.bind_words(words);
            vm.pending.eval = Some(crate::exec::EvalReq {
                script,
                label: None,
                cleanup_proc: Some(name),
                fatal_tail: None,
                level: None,
                location: crate::cmd_frames::ScriptFrame::Transparent,
            });
            ok(Value::empty())
        }
        Err(e) => {
            vm.take_command_unchecked(&name);
            err(e.message)
        }
    }
}

/// `rename oldName newName` — rename a command, or delete it when `newName` is
/// empty.
fn cmd_rename(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [old, new] = args else {
        return err("wrong # args: should be \"rename oldName newName\"");
    };
    let old_name = old.to_str();
    let new_name = new.to_str();
    // C's `TclRenameCommand` looks the source up first, so a missing source is
    // the error even when the destination is taken.
    let Some((cmd, mut rename)) = vm.prepare_command_rename(&old_name) else {
        // Renaming to the empty name is a delete; C words the miss accordingly.
        let verb = if new_name.is_empty() {
            "delete"
        } else {
            "rename"
        };
        let message = format!("can't {verb} \"{old_name}\": command doesn't exist");
        return if vm.runtime_version().has_rename_error_codes() {
            lookup_error(message, "COMMAND", &old_name)
        } else {
            err(message)
        };
    };
    // Tcl rejects a rename onto an existing command (leaving both intact), so
    // check the destination before removing the source.
    if !new_name.is_empty() && vm.rename_destination_exists(&new_name) {
        let message = format!("can't rename to \"{new_name}\": command already exists");
        return if vm.runtime_version().has_rename_error_codes() {
            err_with_code(message, "TCL OPERATION RENAME TARGET_EXISTS")
        } else {
            err(message)
        };
    }
    let old_key = rename.old_key().to_owned();
    // A coroutine's state travels with its command: a delete (`rename $coro {}`)
    // drops it (no `finally` runs — the frozen continuation is inert data,
    // matching C Tcl); a rename re-keys it so it keeps working under the new name.
    // The prepared transaction holds the exact key resolved by Tcl's full
    // command lookup rule (including `namespace path`), rather than the
    // spelling rooted at the caller's current namespace.
    let is_coro = crate::cmd_coro::is_coroutine(vm, &old_key);
    if new_name.is_empty() {
        let trace_handled = vm.delete_prepared_renamed_command(&rename);
        // `rename x {}` is a delete: fire the command's `delete` traces
        // (`callback ::old {} delete`, tclsh-pinned) and drop its traces.
        if !trace_handled {
            vm.on_command_removed(&old_key);
        }
    } else {
        // Reserve the exact `(namespace token, simple name)` destination.
        // Its Tcl display can collide with another legal command, so
        // every lifecycle map below uses this private injective key.
        let key = vm.note_rename_destination(&new_name);
        // Procedure provenance keeps a display projection for compatibility,
        // but it must come from the resolved destination slot. The written
        // `b::y` inside `::a` names `::a::b::y`, not a raw `b::y` key.
        let display_key = vm.command_display_key(&key).to_owned();
        if is_coro {
            crate::cmd_coro::on_command_renamed(vm, &old_key, &key);
        }
        // A proc executes in the namespace it currently lives in, so renaming
        // it across namespaces re-homes its body (C `TclRenameCommand` updates
        // the command's `nsPtr`). `namespace current` inside the body then
        // reports the destination namespace (proc-3.4). The key is canonical,
        // so the shared qualifier split yields its namespace directly.
        let cmd = match cmd {
            Command::Proc(def) => {
                let (new_ns_id, simple_name) = vm
                    .command_slot_parts(&key)
                    .expect("rename destination carries an exact command slot");
                let new_ns = tcl_runtime_api::Namespaces::name(vm, new_ns_id)
                    .strip_prefix("::")
                    .unwrap_or_default()
                    .to_owned();
                if new_ns_id == def.command_ns_id && simple_name == def.simple_name {
                    Command::Proc(def)
                } else {
                    let mut relocated = (*def).clone();
                    relocated.namespace = new_ns;
                    relocated.ns_id = new_ns_id;
                    relocated.command_ns_id = new_ns_id;
                    relocated.simple_name = simple_name;
                    relocated.name = display_key;
                    Command::Proc(Rc::new(relocated))
                }
            }
            other => other,
        };
        // C creates the destination's hash entry before `TclPreventAliasLoop`
        // and deletes it again on a refusal, so the resize that transient entry
        // triggers outlives the rejected rename.
        let is_alias = matches!(&cmd, Command::Alias(_) | Command::CrossAlias { .. });
        // C's `TclPreventAliasLoop` guards *rename* too: moving an alias onto
        // a name its own target chain resolves back to is refused, with the
        // command left untouched (tclsh-pinned: `interp alias {} a {} b;
        // rename a b` errors, `a` survives, `b` stays free).  This logical
        // check must precede registration: a hidden destination can carry
        // delete callbacks and trace/deoptimisation state that cannot be
        // rolled back after `register_command` observes an overwrite.
        if is_alias && vm.alias_chain_loops_for_rename(&key, &cmd) {
            let tail = vm
                .command_slot_parts(&key)
                .map_or_else(String::new, |(_, tail)| tail);
            vm.forget_rename_destination(&key);
            return err(format!(
                "cannot define or rename alias \"{tail}\": would create a loop"
            ));
        }
        vm.install_renamed_command(&mut rename, &key, cmd);
        vm.commit_renamed_command(&rename);
        let key = rename.new_key().to_owned();
        // The rename happened: move every trace to the new key so it keeps
        // firing under the new name, then fire the command's `rename` traces
        // (`callback ::old ::new rename`, both fully qualified — tclsh-pinned).
        // The source is still registered here, matching C's window between
        // creating the destination entry and `Tcl_DeleteHashEntry(oldHPtr)`:
        // a callback resolves *both* names, and reaches the one trace list
        // through either (tclsh-pinned on 8.6.16 and 9.0.4).
        vm.on_command_renamed_traces(&old_key, &key);
        vm.retire_renamed_command_source(&rename);
    }
    ok(Value::empty())
}

/// `interp create`'s option words (`createOptions[]`, `tclInterp.c`), resolved
/// with `Tcl_GetIndexFromObj(…, "option", 0)`: `-s` abbreviates `-safe` and the
/// lone `-` — a prefix of both entries — is `ambiguous option "-"`. Only a word
/// starting with `-` reaches the table, so the empty word is a path, not a miss.
const CREATE_OPTIONS: tcl_cmd_core::prefix::OptionTable<'static> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("option", &["-safe", "--"]);

/// `interp create ?-safe? ?--? ?path?` — make a child interpreter.
fn interp_create_cmd(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    // C's "weird historical rule": `-safe` is accepted anywhere before `--`
    // (`interp create a -safe` is valid), and the path is the lone non-option
    // word — so scan all args rather than stopping at the first non-flag.
    let mut safe = false;
    let mut last = false;
    let mut name: Option<Value> = None;
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i].to_str();
        if !last && a.starts_with('-') {
            match CREATE_OPTIONS.index_of_str(&a) {
                Ok(0) => {
                    safe = true;
                    i += 1;
                    continue;
                }
                Ok(_) => {
                    i += 1;
                    last = true;
                }
                Err(error) => return vm.cmd_error(error),
            }
        }
        if name.is_some() {
            return err("wrong # args: should be \"interp create ?-safe? ?--? ?path?\"");
        }
        if let Some(n) = rest.get(i) {
            name = Some(n.clone());
        }
        i += 1;
    }
    let Some(path) = name else {
        return match vm.create_child(None, safe) {
            Ok(name) => ok(Value::string(name)),
            Err(completion) => completion,
        };
    };
    // C (`CreateChild`, `tclInterp.c`) creates the last path element beneath
    // the interpreter its leading elements name, but a one-element path names
    // the child by the whole word, so `[list {a b}]` creates `{a b}`.
    let elements = match path.as_list() {
        Ok(elements) => elements,
        Err(e) => return completion_from_tcl_error(e),
    };
    let (parent, leaf) = match elements.split_last() {
        Some((leaf, parents)) if !parents.is_empty() => {
            let parent_path = Value::list(parents.to_vec());
            match vm.resolve_interp_path(&parent_path.to_str()) {
                Ok(id) => (id, leaf.to_str().to_string()),
                Err(completion) => return completion,
            }
        }
        _ => (vm.cur_interp(), path.to_str().to_string()),
    };
    let created = vm.in_interp(parent, |vm| {
        if vm.child_exists(&leaf) {
            return Err(err(format!(
                "interpreter named \"{leaf}\" already exists, cannot create"
            )));
        }
        vm.create_child(Some(leaf), safe)
    });
    match created {
        Ok(_) => ok(path),
        Err(completion) => completion,
    }
}

/// `interp recursionlimit path ?newlimit?` — get/set a (possibly child) interp's
/// recursion bound.
fn interp_recursionlimit_cmd(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    let ([path] | [path, _]) = rest else {
        return err_wrong_args("interp recursionlimit path ?newlimit?");
    };
    match vm.resolve_interp_path(&path.to_str()) {
        Ok(id) => vm.recursion_limit_by_caller(id, rest.get(1)),
        Err(completion) => completion,
    }
}

/// `interp limit path limitType ?-option value ...?` — query/configure the
/// `commands` or `time` limit on a child interp.
fn interp_limit_cmd(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    let [path, ltype, options @ ..] = rest else {
        return err_wrong_args(&format!(
            "interp limit path {}",
            tcl_cmd_core::interp::limit_operands(vm.runtime_version())
        ));
    };
    let id = match vm.resolve_interp_path(&path.to_str()) {
        Ok(id) => id,
        Err(c) => return c,
    };
    let limit = match LimitType::from_word(ltype.to_str().as_bytes()) {
        Ok(limit) => limit,
        Err(error) => return vm.cmd_error(error),
    };
    let words = ["interp", "limit", &path.to_str(), &ltype.to_str()].map(str::to_owned);
    vm.limit_by_caller(id, limit, words.to_vec(), options)
}

/// `interp eval path arg ?arg ...?` — empty path evaluates like `eval`; a
/// named path (possibly multi-word, addressing a grandchild) routes into
/// that interpreter.
fn interp_eval_cmd(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    let [path, scripts @ ..] = rest else {
        return err("wrong # args: should be \"interp eval path arg ?arg ...?\"");
    };
    if scripts.is_empty() {
        return err("wrong # args: should be \"interp eval path arg ?arg ...?\"");
    }
    let p = path.to_str();
    let script = eval_script_text(scripts);
    let evaluation = vm.script_evaluation(scripts);
    let location = vm.interp_eval_frame(scripts, evaluation);
    if p.is_empty() {
        vm.reset_idle_descendant_cancellations();
        return vm
            .eval_source_at(&script, evaluation, location)
            .unwrap_or_else(|e| err(e.message));
    }
    match vm.resolve_interp_path(&p) {
        Ok(id) => vm.eval_in_interp(id, &script, evaluation, location),
        Err(c) => c,
    }
}

fn interp_cancel_cmd(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    let words: Vec<_> = rest.iter().map(Value::to_str).collect();
    let (unwind, args) =
        match tcl_cmd_core::interp::cancel_arguments(&words, |word| word.as_bytes()) {
            Ok(parsed) => parsed,
            Err(error) => return completion_from_cmd_error(error),
        };
    let path = args.first().map_or("", AsRef::as_ref);
    let id = match vm.resolve_interp_path(path) {
        Ok(id) => id,
        Err(completion) => return completion,
    };
    let message = args
        .get(1)
        .map_or_else(Vec::new, |word| word.as_bytes().to_vec());
    vm.cancel_interpreter(id, unwind, message)
}

/// `interp delete ?path ...?` — destroy each named interpreter.
fn interp_delete_cmd(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    for path in rest {
        let p = path.to_str();
        if p.is_empty() {
            return completion_from_cmd_error(tcl_cmd_core::interp::delete_self());
        }
        match vm.resolve_interp_path(&p) {
            Ok(id) if !vm.delete_interp(id) => {
                return interp_not_found(&p);
            }
            Ok(_) => {}
            Err(c) => return c,
        }
    }
    ok(Value::empty())
}

/// `interp children ?path?` — children of the current or named interp.
fn interp_children_cmd(vm: &Vm, sub: &str, rest: &[Value]) -> Completion<Value> {
    at_optional_path(vm, sub, rest, |vm, id| Value::list(vm.child_names(id)))
}

/// `interp sub ?path?` for a query of the current or named interp.
fn at_optional_path(
    vm: &Vm,
    sub: &str,
    rest: &[Value],
    query: impl FnOnce(&Vm, crate::interp::InterpId) -> Value,
) -> Completion<Value> {
    let path = match rest {
        [] => Ok(vm.cur_interp()),
        [path] => vm.resolve_interp_path(&path.to_str()),
        _ => return err_wrong_args(&format!("interp {sub} ?path?")),
    };
    match path {
        Ok(id) => ok(query(vm, id)),
        Err(completion) => completion,
    }
}

/// `interp target path alias` — the path to the interpreter the alias runs in.
fn interp_target_cmd(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    let [path, alias] = rest else {
        return err_wrong_args("interp target path alias");
    };
    let (path, alias) = (path.to_str(), alias.to_str());
    let src = match vm.resolve_interp_path(&path) {
        Ok(id) => id,
        Err(completion) => return completion,
    };
    match vm.alias_target_path(src, &alias) {
        Ok(target) => ok(target),
        Err(true) => {
            completion_from_cmd_error(tcl_cmd_core::interp::target_alias_not_found(&alias, &path))
        }
        Err(false) => {
            completion_from_cmd_error(tcl_cmd_core::interp::target_not_descendant(&alias, &path))
        }
    }
}

/// `interp share|transfer srcPath channelId destPath`.
fn interp_pass_channel_cmd(vm: &mut Vm, sub: &str, rest: &[Value]) -> Completion<Value> {
    let [from, channel, to] = rest else {
        return err_wrong_args(&format!(
            "interp {sub} {}",
            tcl_cmd_core::interp::pass_channel_operands(vm.runtime_version())
        ));
    };
    let from = match vm.resolve_interp_path(&from.to_str()) {
        Ok(id) => id,
        Err(completion) => return completion,
    };
    let channel = channel.to_str();
    if !vm.interp_has_channel(from, &channel) {
        return completion_from_cmd_error(tcl_cmd_core::channel::channel_not_found(&channel));
    }
    let to = match vm.resolve_interp_path(&to.to_str()) {
        Ok(id) => id,
        Err(completion) => return completion,
    };
    vm.pass_channel(from, &channel, to, sub == "transfer");
    ok(Value::empty())
}

/// `interp bgerror path ?cmdPrefix?` — get/set the background-error handler.
fn interp_bgerror_cmd(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    let (path, bargs) = match rest {
        [path] | [path, _] => (path.to_str(), &rest[1..]),
        _ => return err("wrong # args: should be \"interp bgerror path ?cmdPrefix?\""),
    };
    match vm.resolve_interp_path(&path) {
        Ok(id) => vm.in_interp(id, |target| target.bgerror_apply(bargs)),
        Err(c) => c,
    }
}

/// `interp debug path ?-frame ?bool??` — the per-interp frame-debug switch.
fn interp_debug_cmd(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    const USAGE: &str = "interp debug path ?-frame ?bool??";
    let Some((path, dargs)) = rest.split_first() else {
        return err_wrong_args(USAGE);
    };
    if dargs.len() > 2 {
        return err_wrong_args(USAGE);
    }
    match vm.resolve_interp_path(&path.to_str()) {
        Ok(id) => {
            let dargs = dargs.to_vec();
            vm.in_interp(id, |vm| vm.debug_apply(&dargs, USAGE))
        }
        Err(completion) => completion,
    }
}

/// `interp hide|expose path cmd` — move a command between the (current or
/// child) interp's visible and hidden tables.
fn interp_hidectl_cmd(vm: &mut Vm, hide: bool, rest: &[Value]) -> Completion<Value> {
    // `interp hide   path cmdName     ?hiddenCmdName?`
    // `interp expose path hiddenName  ?cmdName?`
    let (path, cmd, token) = match rest {
        [path, cmd] => (path, cmd, cmd),
        [path, cmd, token] => (path, cmd, token),
        _ if hide => return err_wrong_args("interp hide path cmdName ?hiddenCmdName?"),
        _ => return err_wrong_args("interp expose path hiddenCmdName ?cmdName?"),
    };
    match vm.resolve_interp_path(&path.to_str()) {
        Ok(id) => vm.hide_or_expose(id, cmd, token, hide),
        Err(completion) => completion,
    }
}

/// The command words and optional namespace selected by the last invocation option.
pub(crate) struct HiddenInvocation<'a> {
    pub(crate) command_words: &'a [Value],
    pub(crate) namespace: Option<Rc<str>>,
}

pub(crate) fn parse_hidden_options(
    tail: &[Value],
    release: TclVersion,
) -> Result<HiddenInvocation<'_>, CmdError> {
    let names = tcl_registry::commands::tcl::interp_invokehidden_option_names(release);
    let options = tcl_cmd_core::prefix::OptionTable::abbreviating("option", names);
    let mut namespace = None;
    let mut index = 0;
    while index < tail.len() {
        let word = tail[index].to_str();
        if !word.starts_with('-') {
            break;
        }
        index += 1;
        match options.index_of_str(&word).map(|position| names[position]) {
            Ok("-global") => namespace = Some(Rc::from("::")),
            Ok("-namespace") => {
                let Some(target) = tail.get(index) else {
                    break;
                };
                namespace = Some(target.to_str());
                index += 1;
            }
            Ok("--") => break,
            Ok(_) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(HiddenInvocation {
        command_words: &tail[index..],
        namespace,
    })
}

/// `interp invokehidden path ?-namespace ns? ?-global? ?--? cmd ?arg ...?` —
/// invoke a hidden command in the named child.
fn interp_invokehidden_cmd(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    let usage = format!(
        "interp invokehidden path {}",
        tcl_cmd_core::interp::invokehidden_operands(vm.runtime_version())
    );
    let [path, words @ ..] = rest else {
        return err_wrong_args(&usage);
    };
    let path = path.to_str();
    vm.invoke_hidden_by_caller(words, &usage, |vm| vm.resolve_interp_path(&path))
}

/// `interp`'s subcommand words, in C table order (`options[]`, `tclInterp.c`).
/// C resolves them with `Tcl_GetIndexFromObj(…, "option", 0)`, so `cr`
/// abbreviates `create` and the empty word — a prefix of every entry — is
/// `ambiguous option ""`.
///
/// `slaves` is 8.x's deprecated spelling of `children`: it still resolves at
/// 9.0 (as it does in C, whose `options[]` keeps it) but [`interp_option_choices`] drops it from the enumeration.
///
/// tclsh 9.0.4, for contrast:
///   bad option "x": must be alias, aliases, bgerror, cancel, children,
///   create, debug, delete, eval, exists, expose, hide, hidden, issafe,
///   invokehidden, limit, marktrusted, recursionlimit, share, target, or
///   transfer
pub(crate) const INTERP_OPTIONS: &[&str] = &[
    "alias",
    "aliases",
    "bgerror",
    "cancel",
    "children",
    "create",
    "debug",
    "delete",
    "eval",
    "exists",
    "expose",
    "hide",
    "hidden",
    "issafe",
    "invokehidden",
    "limit",
    "marktrusted",
    "recursionlimit",
    "set",
    "slaves",
    "share",
    "target",
    "transfer",
];

/// The `interp` subcommands the miss message enumerates for the emulated
/// release: 9.0 retired `slaves` from the advertised list (C reports the miss
/// against its own `optionsNoSlaves[]`) while still dispatching it.
fn interp_option_choices(vm: &Vm, dispatch: &[&'static str]) -> Vec<&'static str> {
    dispatch
        .iter()
        .copied()
        .filter(|name| *name != "slaves" || vm.runtime_version() < tcl_dialect::TclVersion::V9_0)
        .collect()
}

/// Resolve an `interp`-family subcommand word through the shared owner:
/// `dispatch` is the table the word may resolve against, `advertised` the
/// (possibly shorter) table the miss message enumerates — C splits the two the
/// same way for `slaves`.
pub(crate) fn resolve_interp_option(
    dispatch: &[&'static str],
    advertised: &[&'static str],
    word: &str,
) -> Result<&'static str, CmdError> {
    match tcl_cmd_core::prefix::scan(dispatch, word.as_bytes(), false) {
        tcl_cmd_core::prefix::Resolution::Exact(i)
        | tcl_cmd_core::prefix::Resolution::UniquePrefix(i) => Ok(dispatch[i]),
        miss => {
            let message = tcl_cmd_core::prefix::bad_key_message(
                advertised,
                b"option",
                word.as_bytes(),
                matches!(miss, tcl_cmd_core::prefix::Resolution::Ambiguous),
            );
            Err(CmdError::lookup_index(
                String::from_utf8_lossy(&message).into_owned(),
                "option",
                word,
            ))
        }
    }
}

fn interp_alias_cmd(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let usage = tcl_cmd_core::alias::interp_alias_usage(vm.runtime_version());
    let [path, token, rest @ ..] = args else {
        return err_wrong_args(usage);
    };
    let path = path.to_str();
    let token = token.to_str();
    match rest {
        [] => vm.interp_alias_describe(&path, &token),
        [target_path] if target_path.to_str().is_empty() => vm.interp_alias_delete(&path, &token),
        [target_path, target, prefix @ ..] => {
            if vm.runtime_version() < tcl_dialect::TclVersion::V8_6 && target.to_str().is_empty() {
                if prefix.is_empty() {
                    return vm.interp_alias_delete(&path, &token);
                }
                return err_wrong_args(usage);
            }
            vm.interp_alias_create(&path, &token, &target_path.to_str(), rest[1..].to_vec())
        }
        _ => err_wrong_args(usage),
    }
}

/// `interp` — child-interpreter creation, evaluation, and the single-interp
/// alias form. A child is a full `Vm` sharing the parent's output and compile
/// service (see [`Vm::create_child`]); `interp eval`/`delete`/`issafe`/… address
/// the current interp (empty path) or a named child.
fn cmd_interp(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((sub, rest)) = args.split_first() else {
        return err("wrong # args: should be \"interp cmd ?arg ...?\"");
    };
    let dispatch = crate::interp::interp_options(vm, INTERP_OPTIONS);
    let choices = interp_option_choices(vm, dispatch);
    let sub = match resolve_interp_option(dispatch, &choices, &sub.to_str()) {
        Ok(name) => name,
        Err(error) => return vm.cmd_error(error),
    };
    match sub {
        "cancel" => interp_cancel_cmd(vm, rest),
        "create" => interp_create_cmd(vm, rest),
        "alias" => interp_alias_cmd(vm, rest),
        "aliases" => match rest {
            [] => vm.interp_aliases(""),
            [path] => vm.interp_aliases(&path.to_str()),
            _ => err_wrong_args("interp aliases ?path?"),
        },
        "exists" => match rest {
            [] => ok(Value::int(1)),
            [path] => {
                let p = path.to_str();
                ok(Value::bool(vm.resolve_interp_path(&p).is_ok()))
            }
            _ => err("wrong # args: should be \"interp exists ?path?\""),
        },
        // interp eval path arg ?arg ...? — empty path is the current interp
        // (evaluate like `eval`); a named path routes into that child.
        "eval" => interp_eval_cmd(vm, rest),
        "set" => match rest {
            [path, args @ ..] if matches!(args.len(), 1 | 2) => {
                match vm.resolve_interp_path(&path.to_str()) {
                    Ok(id) => vm.in_interp(id, |target| cmd_set(target, args)),
                    Err(completion) => completion,
                }
            }
            _ => err_wrong_args("interp set path varName ?value?"),
        },
        // interp delete ?path ...?
        "delete" => interp_delete_cmd(vm, rest),
        "issafe" => at_optional_path(vm, sub, rest, |vm, id| Value::bool(vm.interp_is_safe(id))),
        "slaves" | "children" => interp_children_cmd(vm, sub, rest),
        "recursionlimit" => interp_recursionlimit_cmd(vm, rest),
        // interp hide path cmd / interp expose path cmd
        "hide" | "expose" => interp_hidectl_cmd(vm, sub == "hide", rest),
        "hidden" => at_optional_path(vm, sub, rest, Vm::interp_hidden_names),
        "invokehidden" => interp_invokehidden_cmd(vm, rest),
        "debug" => interp_debug_cmd(vm, rest),
        "bgerror" => interp_bgerror_cmd(vm, rest),
        "limit" => interp_limit_cmd(vm, rest),
        // `interp marktrusted path` — clear a child's safe flag. A safe
        // interpreter may not mark anything trusted (checked on the executor).
        "marktrusted" => match rest {
            [path] => match vm.resolve_interp_path(&path.to_str()) {
                Ok(id) => vm.mark_trusted_by_caller(id),
                Err(completion) => completion,
            },
            _ => err_wrong_args("interp marktrusted path"),
        },
        "share" | "transfer" => interp_pass_channel_cmd(vm, sub, rest),
        "target" => interp_target_cmd(vm, rest),
        // Unreachable: every name in `INTERP_OPTIONS` has an arm above.
        other => err(format!(
            "bad option \"{other}\": must be {}",
            tcl_cmd_core::prefix::choice_list(&choices)
        )),
    }
}

/// `auto_load command` — there is no on-disk autoloader, but a few standard
/// library procs are provided on demand (so e.g. `info body ::parray` works).
/// Returns 1 if the command was made available, 0 otherwise.
fn cmd_auto_load(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let name = args.first().map_or_default(|v| v.to_str().to_string());
    // The shared `namespace tail` op (separator-run-aware, matching C).
    let simple = std::str::from_utf8(tcl_cmd_core::namespace::tail(name.as_bytes()))
        .expect("subslice of valid UTF-8");
    let version = vm.runtime_version();
    let Some(src) = tcl_cmd_core::script_library::load_script(version, simple) else {
        return ok(Value::int(0));
    };
    match vm.eval_source(&src) {
        Ok(c) if c.code.is_ok() => ok(Value::int(1)),
        Ok(c) => c,
        Err(e) => err(e.message),
    }
}

/// Perform backslash, command and variable substitution on a string.
fn cmd_subst(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let version = vm.runtime_version();
    let Some((string, opts)) = args.split_last() else {
        return err_wrong_args(tcl_cmd_core::subst::usage(version));
    };
    let flags = tcl_cmd_core::subst::options(
        version,
        opts.iter().map(|value| value.to_str().as_bytes().to_vec()),
    );
    let tcl_cmd_core::subst::Options {
        backslashes,
        commands,
        variables,
    } = match flags {
        Ok(flags) => flags,
        Err(message) => return err(String::from_utf8_lossy(&message).into_owned()),
    };
    // Defer to the *explicit* stack so a `yield` inside a `[…]` stays yieldable:
    // park the template + switches in the pending subst request, drained by
    // the trampoline into a scanner-driven subst frame (mirrors `cmd_catch`'s
    // the pending catch request). The frame's accumulated result replaces this builtin's
    // placeholder; on the native `invoke_command` fallback it runs via a nested
    // drive (not yieldable, as before).
    let first_line = vm.compiled_template_line(args.len() + 1);
    vm.pending.subst = Some(crate::exec::SubstReq {
        first_line,
        template: string.to_text(),
        backslashes,
        commands,
        variables,
    });
    ok(Value::empty())
}

/// `puts ?-nonewline? ?channelId? string` — write to the VM's output sink.
pub(crate) fn cmd_puts(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let mut rest = args;
    let mut newline = true;
    if let Some(first) = rest.first()
        && &*first.to_str() == "-nonewline"
    {
        newline = false;
        rest = &rest[1..];
    }
    let (channel, text) = match rest {
        [string] => ("stdout".to_string(), string.to_text()),
        // `puts ?-nonewline? channelId string`
        [channel, string] => (channel.to_str().to_string(), string.to_text()),
        _ => {
            return err("wrong # args: should be \"puts ?-nonewline? ?channelId? string\"");
        }
    };
    match crate::cmd_chan::chan_puts(vm, &channel, &text, newline) {
        Ok(()) => ok(Value::empty()),
        Err(error) => completion_from_cmd_error(error),
    }
}

/// `incr varName ?increment?` — add to an integer variable (default 1; missing
/// variable starts at 0 where allowed). The dispatch identifies Tcl's command path even
/// when the caller reaches this handler from compiled code.
fn cmd_incr(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let evaluation = if vm.pending.release_compiled.take().is_some() {
        CommandEvaluation::Compiled
    } else {
        CommandEvaluation::Direct
    };
    let (name, amount) = match args {
        [name] => (name.to_str(), Value::int(1)),
        [name, inc] => (name.to_str(), inc.clone()),
        _ => return err("wrong # args: should be \"incr varName ?increment?\""),
    };
    match vm.incr_by(&name, &amount, IncrDispatch::of_command(evaluation)) {
        Ok(stored) => ok(stored),
        Err(e) => e,
    }
}

/// `expr arg ?arg ...?` — concatenate the args and evaluate as an expression.
fn cmd_expr(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.is_empty() {
        return err("wrong # args: should be \"expr arg ?arg ...?\"");
    }
    let joined = args
        .iter()
        .map(|v| v.to_str().to_string())
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(expression) = vm.expression_activation(&joined) {
        vm.pending.activation = Some(expression);
        return ok(Value::empty());
    }
    match vm.eval_command_expr(&joined) {
        Ok(v) => ok(v),
        Err(e) => completion_from_tcl_error(e),
    }
}

/// Resolve a Tcl index spec against a length, returning a possibly out-of-range
/// signed index (callers clamp/empty as needed). Delegates to the canonical
/// `tcl_cmd_core::index` parser so the inline `lindex`/`string index` opcodes
/// accept every form the commands do — including the arithmetic
/// `integer?[+-]integer?` (`2+0`, `end-1+2`), which a bare `parse::<isize>` does
/// not (the inline `LIST_INDEX` opcode otherwise returned the empty string for
/// `lindex $l $i+1`).
pub(crate) fn resolve_index(spec: &str, len: usize) -> Option<isize> {
    tcl_cmd_core::index::resolve_opt(spec, len).and_then(|i| isize::try_from(i).ok())
}

/// Parse a proc parameter spec (`"a b {c 1} args"`) into params + `has_args`.
pub(crate) fn parse_params(spec: &str) -> Result<(Vec<Param>, bool), String> {
    let parsed = parse_formal_parameters(spec).map_err(|error| error.message())?;
    let has_args = has_trailing_args(&parsed);
    let params = parsed
        .into_iter()
        .map(|parameter| Param {
            name: parameter.name,
            default: parameter.default.map(Value::string),
        })
        .collect();
    Ok((params, has_args))
}

/// `proc name params body` — define a procedure. An exact-provenance module
/// body is admitted when available; dynamic definitions compile through the
/// typed procedure target so locals, namespace, profile, and dispatch mode are
/// never inferred from a top-level script artifact.
fn cmd_proc(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [name, params, body_text] = args else {
        return err("wrong # args: should be \"proc name args body\"");
    };
    let name_s = name.to_str();
    // The registration / activation name is qualified with the *current*
    // namespace (so `namespace eval foo { proc bar … }` defines `foo::bar`).
    let reg_name = vm.qualify_name(&name_s);
    // The pre-compiled body cache is keyed by the *runtime-qualified* command
    // key, with no leading `::`. A bare proc name resolves against the current
    // namespace, so two procs that share an unqualified name in different
    // namespaces (`::a::p` vs `::b::p`) must not collide on one cached body —
    // keying by `reg_name` (`a::p` vs `b::p`, or just `p` globally) keeps them
    // distinct. Compiler analysis keys may remain rooted (`::p`); when no
    // matching provenance exists, the body is compiled through the shared
    // procedure-body owner instead of guessing that the rooted key belongs to
    // the current namespace.
    let body_key = reg_name.clone();
    // `reg_name` is an already-constructed unrooted key. Invert it through the
    // key owner rather than parsing it again as a written word: a literal `:`
    // namespace begins with colons but is not a root separator.
    let namespace = if tcl_syntax::naming::is_qualified(name_s.as_bytes()) {
        key_holder_and_tail_unrooted(&reg_name).0
    } else {
        vm.current_ns().to_owned()
    };
    // A namespace-qualified proc name requires its namespace to already exist
    // (C's `TclGetNamespaceForQualName` → `nsPtr == NULL`). An unqualified name
    // lands in the current namespace, which always exists (proc-1.2).
    if name_s.contains("::") && !vm.namespace_accepts_command_definition(&namespace) {
        return completion_from_cmd_error(tcl_cmd_core::namespace::unknown_procedure_namespace(
            &name_s,
            "TCL VALUE COMMAND",
        ));
    }
    let (params_vec, has_args) = match parse_params(&params.to_str()) {
        Ok(p) => p,
        Err(e) => return err(e),
    };
    let body_str = body_text.to_str();
    let needs_clock_script = if reg_name == "clock" {
        shipped_ensembles::makes_clock_loaders(&body_str)
    } else {
        shipped_ensembles::is_clock_library_member(&reg_name, &body_str)
    };
    if needs_clock_script && vm.command_is_shipped(&reg_name) {
        return ok(Value::empty());
    }
    let body = match vm.define_procedure_body(
        (&body_key, &params.to_str()),
        &params_vec,
        &namespace,
        &body_str,
    ) {
        Ok(body) => body,
        Err(error) => return completion_from_tcl_error(error),
    };
    let ns_id = if tcl_syntax::naming::is_qualified(name_s.as_bytes()) {
        vm.procedure_definition_namespace_token(&namespace, name_s.starts_with("::"))
    } else {
        tcl_runtime_api::Namespaces::current(vm)
    };
    vm.define_proc(ProcDef {
        identity: Rc::default(),
        name: reg_name,
        command_ns_id: ns_id,
        simple_name: String::from_utf8_lossy(tcl_syntax::naming::written_command_tail(
            name_s.as_bytes(),
        ))
        .into_owned(),
        namespace,
        ns_id,
        params: params_vec,
        has_args,
        body,
        body_src: body_text.clone(),
        body_location: vm.definition_location(body_text),
        usage_name: None,
        call_identity: None,
        lambda_term: None,
    });
    ok(Value::empty())
}

/// Read a `return -code` word as `TclGetCompletionCodeFromObj` does: a named
/// code (`ok`/`error`/`return`/`break`/`continue`) or a C `int`.
fn parse_code(word: &Value, release: tcl_dialect::TclVersion) -> Result<Code, Completion<Value>> {
    match &*word.to_str() {
        "ok" => return Ok(Code::Ok),
        "error" => return Ok(Code::Error),
        "return" => return Ok(Code::Return),
        "break" => return Ok(Code::Break),
        "continue" => return Ok(Code::Continue),
        _ => {}
    }
    word.as_c_int().map(Code::from_int).map_err(|_| {
        return_option_error(
            release,
            format!(
                "bad completion code \"{}\": must be ok, error, return, break, continue, \
                 or an integer",
                word.to_str()
            ),
            "TCL RESULT ILLEGAL_CODE",
        )
    })
}

/// One of `return`'s own option errors, with its `TCL RESULT …` errorCode
/// from the release that sets one.
fn return_option_error(
    release: tcl_dialect::TclVersion,
    message: String,
    code: &str,
) -> Completion<Value> {
    if release.has_return_option_error_codes() {
        err_with_code(message, code)
    } else {
        err(message)
    }
}

/// The merged `-code` and `-level` words, each validated as C does.
/// `-code return` is a normal completion one level further out
/// (`TclMergeReturnOptions`).
fn return_code_and_level(
    code_word: Option<&Value>,
    level_word: Option<&Value>,
    release: tcl_dialect::TclVersion,
) -> Result<(Code, i64), Completion<Value>> {
    let code = code_word.map_or(Ok(Code::Ok), |word| parse_code(word, release))?;
    let level = level_word.map_or(Ok(1), |word| parse_return_level(word, release))?;
    // `return -code return` is a plain return from one level further out.
    if code == Code::Return {
        return Ok((Code::Ok, level.saturating_add(1)));
    }
    Ok((code, level))
}

/// Read a `return -level` word: a C `int` that is not negative.
fn parse_return_level(
    word: &Value,
    release: tcl_dialect::TclVersion,
) -> Result<i64, Completion<Value>> {
    match word.as_c_int() {
        Ok(level) if level >= 0 => Ok(i64::from(level)),
        _ => Err(return_option_error(
            release,
            format!(
                "bad -level value: expected non-negative integer but got \"{}\"",
                word.to_str()
            ),
            "TCL RESULT ILLEGAL_LEVEL",
        )),
    }
}

/// Build an options dict value `-code N -level L [-errorcode ..] [-errorinfo ..]`.
pub(crate) fn options_dict(code: Code, level: i64, extra: &[(&str, Value)]) -> Value {
    let mut items = vec![
        Value::string("-code"),
        Value::int(code.as_int()),
        Value::string("-level"),
        Value::int(level),
    ];
    for (k, v) in extra {
        items.push(Value::string(*k));
        items.push(v.clone());
    }
    Value::list(items)
}

/// The pairs a script gave `options`, which stand before its `-code`; what
/// stands after is the engine's own error metadata.
pub(crate) fn carried_options(options: &Value) -> Vec<Value> {
    let Ok(items) = options.as_list() else {
        return Vec::new();
    };
    items
        .as_slice()
        .as_chunks::<2>()
        .0
        .iter()
        .take_while(|[key, _]| &*key.to_str() != "-code")
        .flatten()
        .cloned()
        .collect()
}

/// `options` behind the pairs `carried`, less the keys those already have.
pub(crate) fn with_carried(mut carried: Vec<Value>, options: &Value) -> Value {
    if let Ok(items) = options.as_list() {
        for [key, value] in items.as_slice().as_chunks::<2>().0 {
            let own = carried
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .find(|[own, _]| *own.to_str() == *key.to_str());
            match own {
                Some([_, own]) => *own = value.clone(),
                None => carried.extend([key.clone(), value.clone()]),
            }
        }
    }
    Value::list(carried)
}

/// `extra` as the pairs of an options list.
fn option_pairs(extra: &[(&str, Value)]) -> Vec<Value> {
    extra
        .iter()
        .flat_map(|(key, value)| [Value::string(*key), value.clone()])
        .collect()
}

/// An `ERROR` completion carrying an `-errorcode` (e.g. `TCL BINARY DECODE
/// INVALID`), so `$errorCode` is set when the error propagates.
pub(crate) fn err_with_code(message: impl Into<String>, code: &str) -> Completion<Value> {
    if !release_sets_error_code(code) {
        return err(message);
    }
    let options = options_dict(Code::Error, 0, &[("-errorcode", Value::string(code))]);
    Completion::new(Code::Error, Value::string(message.into()), options)
}

impl Vm {
    /// A command core's error as this VM's completion, its error code the one
    /// the emulated release sets ([`TclVersion::release_error_code`]).
    pub(crate) fn cmd_error(&self, error: CmdError) -> Completion<Value> {
        let release = self.runtime_version();
        let (message, code, info, line) = error.into_details();
        let code = code.map(|code| {
            String::from_utf8_lossy(release.release_error_code(code.as_bytes())).into_owned()
        });
        completion_from_error_details(message, code, info, line)
    }
}

/// A failed interpreter path lookup (`could not find interpreter "…"`).
pub(crate) fn interp_not_found(path: &str) -> Completion<Value> {
    completion_from_cmd_error(CmdError::interp_not_found(path))
}

/// Convert a portable command-layer error without losing its Tcl identity.
pub(crate) fn completion_from_cmd_error(error: CmdError) -> Completion<Value> {
    let (message, code, info, line) = error.into_details();
    completion_from_error_details(message, code, info, line)
}

/// The error completion of a message, error code, `errorInfo` and line.
fn completion_from_error_details(
    message: String,
    code: Option<String>,
    info: Option<Vec<u8>>,
    line: Option<i64>,
) -> Completion<Value> {
    if info.is_none() && line.is_none() {
        return match code {
            Some(code) => err_with_code(message, &code),
            None => err(message),
        };
    }
    let mut extra = Vec::with_capacity(3);
    if let Some(code) = code {
        extra.push(("-errorcode", Value::string(code)));
    }
    if let Some(info) = info {
        extra.push(("-errorinfo", Value::string(String::from_utf8_lossy(&info))));
    }
    if let Some(line) = line {
        extra.push(("-errorline", Value::int(line)));
    }
    Completion::new(
        Code::Error,
        Value::string(message),
        options_dict(Code::Error, 0, &extra),
    )
}

/// An `ERROR` completion carrying a structured Tcl lookup error code.
///
/// Error codes are Tcl lists, not space-delimited diagnostic strings: a
/// command or subcommand name may itself contain whitespace or list syntax.
/// Keep the encoding here, at the completion-construction boundary, and use
/// the shared list owner for quoting each element.
pub(crate) fn lookup_error(
    message: impl Into<String>,
    lookup_kind: &str,
    name: &str,
) -> Completion<Value> {
    let code = tcl_syntax::list::join_list(["TCL", "LOOKUP", lookup_kind, name]);
    err_with_code(message, &code)
}

/// An interpreter without `unknown` reads no `tclIndex`. Of every release's,
/// one entry needs no library file, and it is made good here: 8.6 imports
/// `timerate` when it is first called.
pub(crate) fn import_indexed_command(vm: &mut Vm, name: &str) -> bool {
    vm.runtime_version() == tcl_dialect::TclVersion::V8_6
        && !vm.is_safe()
        && name.strip_prefix("::").unwrap_or(name) == "timerate"
        && cmd_auto_load(vm, &[Value::string("timerate")]).is_ok()
        && vm.lookup_command("::timerate").is_some()
}

/// The canonical error completion for a failed Tcl command lookup.
///
/// Attach this at lookup-producing sites instead of inferring identity from an
/// arbitrary error message later: a user is allowed to raise the same message
/// with the ordinary `NONE` error code.
pub(crate) fn command_lookup_error(name: &str) -> Completion<Value> {
    lookup_error(format!("invalid command name \"{name}\""), "COMMAND", name)
}

/// Convert an internal expression/helper failure into its Tcl completion
/// without losing either a propagating control code or an explicit
/// `-errorcode` supplied by the registry or command implementation.
pub(crate) fn completion_from_tcl_error(error: TclError) -> Completion<Value> {
    if error.code.is_some() || error.options.is_some() {
        return Completion::new(
            error.code.unwrap_or(Code::Error),
            Value::string(error.message),
            error.options.unwrap_or_else(Value::empty),
        );
    }
    match error.error_code {
        Some(code) => err_with_code(error.message, &code),
        None => err(error.message),
    }
}

/// The options dict a completion exposes to `catch`/`try` (`Tcl_GetReturnOptions`):
/// the carried dict when it has one, otherwise a faithful one built from the
/// code — every completion reads back at least `-code N -level 0`, so an OK body
/// yields `-code 0 -level 0` (not the empty value the bare completion carries).
pub(crate) fn completion_options(comp: &Completion<Value>) -> Value {
    let empty = comp.options.as_list().map_or(true, |l| l.is_empty());
    if empty {
        options_dict(comp.code, 0, &[])
    } else {
        comp.options.clone()
    }
}

/// Settle an adapter-owned control completion under the shared option policy.
///
/// A native completion's empty `options` value normally means “this command did
/// not replace the surrounding carried options”. Fresh control activations need
/// to distinguish that from an explicitly empty option set, so a successful
/// fresh/settled completion materialises the standard `-code 0 -level 0` dict.
/// The dispatcher can then replace the prior state without command-name logic.
pub(crate) fn settle_control_options(
    mut completion: Completion<Value>,
    policy: tcl_runtime_api::completion_options::ControlOptionPolicy,
) -> Completion<Value> {
    if completion.code != Code::Ok {
        return completion;
    }
    let empty = completion
        .options
        .as_list()
        .is_ok_and(|options| options.is_empty());
    if policy.settles_success() || (policy.begins_fresh() && empty) {
        completion.options = options_dict(Code::Ok, 0, &[]);
    }
    completion
}

/// Resolve the `-errorcode` an error completion publishes to `$errorCode`.
///
/// An explicit `-errorcode` in the completion's options wins (set by
/// `error` / `throw` / `return -errorcode`, even when it is the literal
/// `NONE`). A bare builtin error (`err(...)`, which carries no options) defaults
/// to `NONE` — except, from 8.6, a "wrong # args" usage error, which C's
/// `Tcl_WrongNumArgs` tags `TCL WRONGARGS`. Matching that lets the many
/// `… errors` tests (join-2.1, split-2.1, …) see the right `$errorCode` without
/// retagging every wrong-args call site.
pub(crate) fn resolved_error_code(comp: &Completion<Value>, release: TclVersion) -> Value {
    if let Some(ec) = opt_get(&comp.options, "-errorcode") {
        return ec;
    }
    Value::string(default_error_code(&comp.result.to_str(), release))
}

/// Whether the emulated release's builtins set errorCode `code`
/// ([`TclVersion::sets_error_code`]).
fn release_sets_error_code(code: &str) -> bool {
    tcl_syntax::number::runtime_release()
        .is_none_or(|release| release.sets_error_code(code.as_bytes()))
}

/// `Tcl_FindCommand`'s report of a command that does not exist.
pub(crate) fn unknown_command(name: &str) -> Completion<Value> {
    find_command_error(format!("unknown command \"{name}\""), name)
}

/// A lookup failure whose code [`TclVersion::tags_find_command_errors`] dates.
pub(crate) fn find_command_error(message: String, name: &str) -> Completion<Value> {
    if tcl_syntax::number::runtime_release().is_some_and(|r| !r.tags_find_command_errors()) {
        return err(message);
    }
    let code = tcl_syntax::list::join_list(["TCL", "LOOKUP", "COMMAND", name]);
    let options = options_dict(Code::Error, 0, &[("-errorcode", Value::string(code))]);
    Completion::new(Code::Error, Value::string(message), options)
}

/// The `errorCode` a bare builtin error (no carried `-errorcode`) defaults to,
/// keyed off its message — the codes C's `Tcl_WrongNumArgs` / list parser
/// (`tclUtil.c`) attach, where the release sets them
/// ([`TclVersion::sets_error_code`]). Only consulted when the completion
/// carries no explicit `-errorcode`, so a user `error msg` (which sets
/// `-errorcode NONE`) is never reclassified. Anything unrecognised is `NONE`.
fn default_error_code(message: &str, release: TclVersion) -> String {
    let code = default_error_code_of(message);
    if release.sets_error_code(code.as_bytes()) {
        code
    } else {
        "NONE".to_owned()
    }
}

fn default_error_code_of(message: &str) -> String {
    // An ensemble's miss names the word it could not resolve.
    let subcommand = message
        .strip_prefix("unknown or ambiguous subcommand \"")
        .or_else(|| message.strip_prefix("unknown subcommand \""))
        .and_then(|rest| rest.split_once("\": "));
    if let Some((word, _)) = subcommand {
        return tcl_syntax::list::join_list(["TCL", "LOOKUP", "SUBCOMMAND", word]);
    }
    if message.starts_with("wrong # args:") {
        "TCL WRONGARGS"
    } else if message == "unmatched open brace in list" {
        "TCL VALUE LIST BRACE"
    } else if message == "unmatched open quote in list" {
        "TCL VALUE LIST QUOTE"
    } else if message.starts_with("list element in braces followed by")
        || message.starts_with("list element in quotes followed by")
    {
        "TCL VALUE LIST JUNK"
    } else {
        "NONE"
    }
    .to_owned()
}

/// Rebuild a return-options dict with its `-level` replaced — the proc-boundary
/// countdown for `return -level N`. Every other key (`-code`
/// and any user options) is preserved; a missing `-level` is appended.
pub(crate) fn with_return_level(options: &Value, new_level: i64) -> Value {
    let mut items = Vec::new();
    let mut have_level = false;
    if let Ok(list) = options.as_list() {
        let mut i = 0;
        while i + 1 < list.len() {
            if &*list[i].to_str() == "-level" {
                items.push(Value::string("-level"));
                items.push(Value::int(new_level));
                have_level = true;
            } else {
                items.push(list[i].clone());
                items.push(list[i + 1].clone());
            }
            i += 2;
        }
    }
    if !have_level {
        items.push(Value::string("-level"));
        items.push(Value::int(new_level));
    }
    Value::list(items)
}

/// Rebuild a return-options dict with one key replaced, preserving every
/// unrelated option. A missing key is appended.
pub(crate) fn with_return_option(options: &Value, key: &str, value: Value) -> Value {
    let mut items = Vec::new();
    let mut replaced = false;
    if let Ok(list) = options.as_list() {
        let mut i = 0;
        while i + 1 < list.len() {
            items.push(list[i].clone());
            if &*list[i].to_str() == key {
                items.push(value.clone());
                replaced = true;
            } else {
                items.push(list[i + 1].clone());
            }
            i += 2;
        }
    }
    if !replaced {
        items.push(Value::string(key));
        items.push(value);
    }
    Value::list(items)
}

/// Look up a key in an options-dict value, returning the following element.
pub(crate) fn opt_get(options: &Value, key: &str) -> Option<Value> {
    let items = options.as_list().ok()?;
    let mut i = 0;
    while i + 1 < items.len() {
        if &*items[i].to_str() == key {
            return Some(items[i + 1].clone());
        }
        i += 2;
    }
    None
}

/// `return ?-code c? ?-level l? ?-errorcode ec? ?-errorinfo ei? ?value?`.
/// Shared with the `returnStk` opcode (C `INST_RETURN_STK` →
/// `Tcl_SetReturnOptions`), which behaves exactly like
/// `return -options $opts $result`.
/// `return` as a command. Before TIP 90 (8.4) the words are read as
/// `-code`/`-errorinfo`/`-errorcode` pairs while two remain, any other name
/// is rejected, and a last word alone is the result; those options then
/// mean what they do from 8.5.
pub(crate) fn cmd_return_command(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let release = vm.runtime_version();
    for pair in args.as_chunks::<2>().0 {
        let name = pair[0].to_str();
        if let Some(message) = tcl_cmd_core::error::return_option_error(name.as_bytes(), release) {
            return err(message);
        }
    }
    cmd_return(vm, args)
}

/// `return`'s words: option pairs merged as C's `TclMergeReturnOptions` does,
/// and the result.
struct ReturnWords {
    value: Value,
    code_word: Option<Value>,
    level_word: Option<Value>,
    extra: Vec<(String, Value)>,
}

impl ReturnWords {
    /// Read the words: while two remain they are an option, named by any word,
    /// and its value; a last word alone is the result.
    fn parse(release: tcl_dialect::TclVersion, args: &[Value]) -> Result<Self, Completion<Value>> {
        let mut words = Self {
            value: Value::empty(),
            code_word: None,
            level_word: None,
            extra: Vec::new(),
        };
        let (pairs, rest) = args.as_chunks::<2>();
        for pair in pairs {
            let key = pair[0].to_str();
            if &*key == "-options" {
                // A later explicit option overrides the merged dict. 8.5
                // merges an odd list's complete pairs; 8.6 rejects it.
                let dict = &pair[1];
                let options = match dict.as_list() {
                    Ok(p) if p.len() % 2 == 0 || !release.rejects_odd_return_options() => p,
                    _ => {
                        return Err(return_option_error(
                            release,
                            format!("expected dict but got \"{}\"", dict.to_str()),
                            "TCL RESULT ILLEGAL_OPTIONS",
                        ));
                    }
                };
                for option in options.as_chunks::<2>().0 {
                    words.apply(&option[0].to_str(), &option[1]);
                }
            } else {
                words.apply(&key, &pair[1]);
            }
        }
        if let [value] = rest {
            words.value = value.clone();
        }
        Ok(words)
    }

    /// `-code`/`-level` drive the completion and are validated once merged;
    /// every other key is kept in the options dict, a later occurrence
    /// overriding an earlier one.
    fn apply(&mut self, key: &str, val: &Value) {
        match key {
            "-code" => self.code_word = Some(val.clone()),
            "-level" => self.level_word = Some(val.clone()),
            _ => match self.extra.iter_mut().find(|(k, _)| k == key) {
                Some(slot) => slot.1 = val.clone(),
                None => self.extra.push((key.to_string(), val.clone())),
            },
        }
    }
}

/// `return`'s completion from option words — also how the `returnImm` and
/// `returnStk` opcodes build theirs from an options dictionary.
pub(crate) fn cmd_return(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let ReturnWords {
        value,
        code_word,
        level_word,
        extra,
    } = match ReturnWords::parse(vm.runtime_version(), args) {
        Ok(words) => words,
        Err(bad) => return bad,
    };
    let release = vm.runtime_version();
    let (ret_code, level) =
        match return_code_and_level(code_word.as_ref(), level_word.as_ref(), release) {
            Ok(merged) => merged,
            Err(bad) => return bad,
        };
    let extra_refs: Vec<(&str, Value)> =
        extra.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    if vm.supports_error_stack()
        && let Some((_, stack)) = extra.iter().find(|(key, _)| key == "-errorstack")
    {
        let parts = match validate_error_stack(stack.as_list().map(|parts| parts.as_ref().clone()))
        {
            Ok(parts) => parts,
            Err(ErrorStackValueError::NonList) => {
                return err_with_code(
                    format!(
                        "bad -errorstack value: expected a list but got \"{}\"",
                        stack.to_str()
                    ),
                    "TCL RESULT NONLIST_ERRORSTACK",
                );
            }
            Err(ErrorStackValueError::OddSized) => {
                return err_with_code(
                    format!(
                        "forbidden odd-sized list for -errorstack: \"{}\"",
                        stack.to_str()
                    ),
                    "TCL RESULT ODDSIZEDLIST_ERRORSTACK",
                );
            }
        };
        if ret_code == Code::Error {
            vm.seed_error_stack_parts(parts);
        }
    }
    if ret_code == Code::Error
        && let Some((_, info)) = extra.iter().find(|(key, _)| key == "-errorinfo")
    {
        vm.seed_error_info(info.to_str().to_string());
    }
    let options = with_carried(
        option_pairs(&extra_refs),
        &options_dict(ret_code, level, &[]),
    );
    // `-level 0` makes the requested `-code` take effect *immediately* (the
    // completion IS that code, including `ok` — `return -level 0 -code N` is how
    // `try`/`catch` produce an arbitrary return code). A positive level raises
    // TCL_RETURN carrying `-code`/`-level` in its options; each proc boundary
    // decrements the level and only applies `-code` once it reaches 0, so
    // `return -level 2 -code error` is seen as TCL_RETURN one level up, not an
    // immediate error (the countdown lives at the proc boundary
    // in `exec.rs`).
    let final_code = if level == 0 { ret_code } else { Code::Return };
    Completion::new(final_code, value, options)
}

/// `const varName value` — define an immutable scalar (TIP 677). Re-declaring an
/// existing constant with any value is a silent no-op; declaring over a normal
/// variable or an array (element) is an error. The value is written through the
/// normal scalar path (so write traces fire) and only then flagged constant, so
/// a trace that vetoes the write leaves no constant (var-26.14).
///
/// Shared with the `constImm`/`constStk` opcodes (C's `doConst` block), which
/// pass the name from their LVT slot / the stack.
pub(crate) fn cmd_const(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [name_v, value] = args else {
        return err("wrong # args: should be \"const varName value\"");
    };
    let name = name_v.to_str();
    let bad = |reason: &str| {
        err_with_code(
            format!("can't make constant \"{name}\": {reason}"),
            "TCL LOOKUP CONST",
        )
    };
    if !vm.var_parent_exists(&name) {
        return missing_parent_ns("const", &name);
    }
    // Through the one element-reference owner, not a local re-spelling of its
    // predicate: the two must agree, and a local copy is exactly the kind of
    // thing that drifts later.
    if looks_like_element(&name) {
        return bad("name refers to an element in an array");
    }
    if vm.var_is_array(&name) {
        return bad("variable is array");
    }
    if vm.exists_var(&name) {
        // A constant re-`const` is a no-op; a normal variable is an error.
        return if vm.is_constant(&name) {
            ok(Value::empty())
        } else {
            bad("variable already exists")
        };
    }
    if let Err(e) = vm.set_var(&name, value.clone()) {
        return e;
    }
    vm.mark_constant(&name);
    ok(Value::empty())
}

/// `tailcall ?command ?arg …??` — the runtime fallback for forms the codegen
/// does not specialise into the `TAILCALL` opcode (an empty `tailcall`, one in
/// a `catch` body, or a dynamically-built one reached via the generic invoke).
/// As C's `TclNRTailcallObjCmd`, the command is scheduled on the current
/// procedure frame and `TCL_RETURN` returned; it runs in that procedure's place
/// once the procedure completes `ok`. No command cancels one already scheduled.
fn cmd_tailcall(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if !vm.current_frame_is_proc() {
        return err("tailcall can only be called from a proc, lambda or method");
    }
    let namespace = vm.current_ns().to_owned();
    if let Some(scheduled) = vm.current_frame_tailcall() {
        *scheduled = (!args.is_empty()).then(|| (namespace, args.to_vec()));
    }
    Completion::new(Code::Return, Value::empty(), Value::empty())
}

/// `time command ?count?` — evaluate `command` (in the current frame) `count`
/// times (default 1) and report the average duration as a 4-element list
/// `N microseconds per iteration` (C Tcl `Tcl_TimeObjCmd`). `N` is an integer for
/// `count <= 1` and a double otherwise; a body that does not complete `OK`
/// (error / break / continue / return) propagates.
// Averaging elapsed µs over the iteration count intentionally goes through f64
// and narrows back to i64, matching C Tcl's `Tcl_TimeObjCmd` arithmetic.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn cmd_time(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.is_empty() || args.len() > 2 {
        return err("wrong # args: should be \"time command ?count?\"");
    }
    // C reads the count as a C `int`, so `4294967295` is -1 iterations.
    let count = if args.len() == 2 {
        match read_c_int(vm, &args[1], vm.runtime_version()) {
            Ok(n) => i64::from(n),
            Err(error) => return completion_from_cmd_error(error),
        }
    } else {
        1
    };
    let script = args[0].to_str().to_string();
    let start = vm.host_rc().clock().now_micros();
    let mut i = count;
    while i > 0 {
        match vm.eval_source(&script) {
            Ok(c) if c.code.is_ok() => {}
            result => {
                // The script is a level of its own, whether or not it parses.
                vm.clear_error_logged();
                return result.unwrap_or_else(|e| err(e.message));
            }
        }
        i -= 1;
    }
    let total = (vm.host_rc().clock().now_micros() - start) as f64;
    let num = if count <= 1 {
        Value::int(if count <= 0 { 0 } else { total as i64 })
    } else {
        Value::double(total / count as f64)
    };
    settle_control_options(
        ok(Value::list(vec![
            num,
            Value::string("microseconds"),
            Value::string("per"),
            Value::string("iteration"),
        ])),
        tcl_runtime_api::completion_options::ControlOptionPolicy::FRESH_SETTLED,
    )
}

/// `timerate ?options? command ?time ?max-count??`, measured by
/// [`tcl_cmd_core::timerate`]. The script runs in the current frame; `break`
/// ends the measurement, and an error or `return` propagates.
fn cmd_timerate(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    use tcl_cmd_core::timerate::{Iteration, ParseError, USAGE, parse, run};

    let texts: Vec<_> = args.iter().map(|word| word.to_str().to_string()).collect();
    let request = match parse(
        &texts,
        |index| {
            args[index]
                .command_double()
                .map_err(|error| completion_from_cmd_error(error.into()))
        },
        |index| args[index].as_int().map_err(completion_from_tcl_error),
    ) {
        Ok(request) => request,
        Err(ParseError::Usage) => {
            let called = vm.invoked_name().unwrap_or("timerate");
            return err_wrong_args(&format!("{called} {USAGE}"));
        }
        Err(ParseError::Number(refused)) => return refused,
    };
    let script = &texts[request.script];
    let host = vm.host_rc();
    let measured = run(
        &request,
        || host.clock().now_micros(),
        || match vm.eval_source(script) {
            Ok(c) if matches!(c.code, Code::Ok | Code::Continue) => Ok(Iteration::Done),
            Ok(c) if c.code == Code::Break => Ok(Iteration::Break),
            Ok(c) => Err(c),
            Err(error) => Err(err(error.message)),
        },
    );
    match measured {
        Ok(words) => settle_control_options(
            ok(Value::list(words.into_iter().map(Value::string).collect())),
            tcl_runtime_api::completion_options::ControlOptionPolicy::FRESH_SETTLED,
        ),
        Err(completion) => completion,
    }
}

/// `encoding subcommand ?arg …?` — matches the tree-walking runtime
/// (`runtime/rust`): `convertto`/`convertfrom` convert through
/// `tcl_cmd_core::encoding` for the encodings `names` lists, `system` reports
/// the host's typed locale fact, and `dirs` keeps its list (no encoding-file
/// search).
///
/// `encoding`'s subcommand set, alphabetical as `TclMakeEnsemble` sorts it.
/// `dirs` arrives in 8.5, `profiles` and `user` in 9.0.
const ENCODING_SUBS: &[&str] = &[
    "convertfrom",
    "convertto",
    "dirs",
    "names",
    "profiles",
    "system",
    "user",
];

fn cmd_encoding(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(sub) = args.first() else {
        return err("wrong # args: should be \"encoding subcommand ?arg ...?\"");
    };
    let subs = crate::environment::release_subcommands(
        vm.command_surface_profile(),
        vm.runtime_version(),
        "encoding",
        ENCODING_SUBS,
    );
    let canon =
        match tcl_cmd_core::ensemble::resolve_subcommand(subs, sub.to_str().as_bytes(), true) {
            Some(index) => subs[index],
            None => {
                return crate::command::completion_from_cmd_error(
                    tcl_cmd_core::ensemble::shipped_subcommand_error(
                        "encoding",
                        subs,
                        sub.to_str().as_bytes(),
                        vm.runtime_version(),
                    ),
                );
            }
        };
    match canon {
        "dirs" if args.len() > 2 => err_wrong_args("encoding dirs ?dirList?"),
        "names" | "profiles" if args.len() > 1 => err_wrong_args(&format!("encoding {canon}")),
        "dirs" => {
            let release = vm.runtime_version();
            match tcl_cmd_core::encoding::directories(vm, args.get(1), release) {
                Ok(dirs) => ok(dirs),
                Err(error) => vm.cmd_error(error),
            }
        }
        "system" => match args {
            [_] => ok(Value::string(vm.system_encoding().name())),
            [_, value] => match tcl_cmd_core::channel::resolve_system_encoding(
                vm.runtime_version(),
                &value.to_str(),
            ) {
                Ok(encoding) => {
                    vm.set_system_encoding(encoding);
                    ok(Value::empty())
                }
                Err(error) => completion_from_cmd_error(error),
            },
            _ => err_wrong_args("encoding system ?encoding?"),
        },
        // C declares an empty argument name here.
        "user" if args.len() != 1 => err_wrong_args("encoding user "),
        "profiles" => ok(Value::string(tcl_cmd_core::encoding::PROFILES)),
        "user" => ok(Value::string(
            tcl_cmd_core::encoding::user_encoding(vm.runtime_version(), vm.host()).name(),
        )),
        "names" => ok(Value::string(tcl_cmd_core::encoding::names(
            vm.runtime_version(),
        ))),
        "convertfrom" => encoding_convert(vm, tcl_cmd_core::encoding::Direction::From, &args[1..]),
        _ => encoding_convert(vm, tcl_cmd_core::encoding::Direction::To, &args[1..]),
    }
}

/// `encoding convertfrom|convertto ?options? ?encoding? data`.
fn encoding_convert(
    vm: &mut Vm,
    direction: tcl_cmd_core::encoding::Direction,
    args: &[Value],
) -> Completion<Value> {
    use tcl_cmd_core::encoding;
    let version = vm.runtime_version();
    let words: Vec<_> = args.iter().map(Value::to_str).collect();
    let words: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
    let parsed = match encoding::parse_convert_args(version, direction, &words) {
        Ok(parsed) => parsed,
        Err(error) => return completion_from_cmd_error(error),
    };
    let name = parsed.encoding.unwrap_or_else(|| vm.system_encoding());
    let data = words[parsed.data];
    let (value, failure) = match direction {
        encoding::Direction::From => {
            let bytes = match encoding::text_bytes(data, version.byte_string_encoding()) {
                Ok(bytes) => bytes,
                Err(error) => return completion_from_cmd_error(error.into()),
            };
            let converted = encoding::convert_text_from(&bytes, name, version, parsed.profile);
            (Value::text(converted.value), converted.failure)
        }
        encoding::Direction::To => {
            let converted = encoding::convert_text_to(
                &args[parsed.data].to_text(),
                name,
                version,
                parsed.profile,
            );
            (Value::byte_array(&converted.value), converted.failure)
        }
    };
    match (parsed.fail_var, failure) {
        (None, Some(failure)) => completion_from_cmd_error(failure.error),
        (None, None) => ok(value),
        (Some(var), failure) => {
            let index = failure.map_or(-1, |failure| {
                i64::try_from(failure.index).unwrap_or(i64::MAX)
            });
            match vm.var_set(words[var], Value::int(index)) {
                Ok(()) => ok(value),
                Err(completion) => completion,
            }
        }
    }
}

/// `error message ?info? ?code?`.
fn cmd_error(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.is_empty() || args.len() > 3 {
        return err("wrong # args: should be \"error message ?errorInfo? ?errorCode?\"");
    }
    let msg = &args[0];
    let ecode = args
        .get(2)
        .cloned()
        .unwrap_or_else(|| Value::string("NONE"));
    // A *non-empty* `info` argument *is* the errorInfo trace: seed it directly and
    // suppress the `error` command's own `while executing` frame (C's
    // `ERR_ALREADY_LOGGED`). An empty (or absent) `info` is treated as absent —
    // the trace seeds from the message and the invoke site logs the frame as for
    // any other command error (error-4.2/4.3).
    let info = args.get(1).map(|v| v.to_str().to_string());
    let info_nonempty = info.as_deref().is_some_and(|s| !s.is_empty());
    if info_nonempty {
        vm.seed_error_info(info.clone().unwrap_or_default());
    }
    let einfo = if info_nonempty {
        info.unwrap_or_default()
    } else {
        msg.to_str().to_string()
    };
    let mut given = Vec::with_capacity(2);
    if args.len() > 1 {
        given.push(("-errorinfo", Value::string(einfo.clone())));
    }
    if args.len() > 2 {
        given.push(("-errorcode", ecode.clone()));
    }
    let settled = options_dict(
        Code::Error,
        0,
        &[("-errorcode", ecode), ("-errorinfo", Value::string(einfo))],
    );
    let options = with_carried(option_pairs(&given), &settled);
    Completion::new(Code::Error, msg.clone(), options)
}

/// `break`.
fn cmd_break(_vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if !args.is_empty() {
        return err("wrong # args: should be \"break\"");
    }
    Completion::new(Code::Break, Value::empty(), Value::empty())
}

/// `continue`.
fn cmd_continue(_vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if !args.is_empty() {
        return err("wrong # args: should be \"continue\"");
    }
    Completion::new(Code::Continue, Value::empty(), Value::empty())
}

/// `catch script ?resultVarName? ?optionsVarName?`.
fn cmd_catch(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    // A compiled `catch` whose script is not a literal evaluates it as a
    // word inside its catch range (C's `INST_EVAL_STK`).
    let compiled = vm.pending.release_compiled.take();
    let evaluates_word = compiled.is_some_and(|compiled| compiled.script_word.is_some());
    let arity = tcl_registry::default_registry()
        .get("catch")
        .map_or(tcl_registry::Arity::new(1, 3), |spec| {
            spec.arity_at(Some(vm.runtime_version().version_string()))
        });
    let (script, resvar, optvar) = match args {
        _ if !arity.accepts(u16::try_from(args.len()).unwrap_or(u16::MAX)) => {
            // 8.4's `Tcl_CatchObjCmd` names the words of its narrower form.
            return err(if arity.max < 3 {
                "wrong # args: should be \"catch command ?varName?\""
            } else {
                "wrong # args: should be \"catch script ?resultVarName? ?optionVarName?\""
            });
        }
        [s] => (s, None, None),
        [s, r] => (s, Some(r), None),
        [s, r, o] => (s, Some(r), Some(o)),
        _ => unreachable!("every release's catch takes one to three words"),
    };
    // Defer the body to the *explicit* stack so a `yield` inside it stays
    // yieldable: compile it and hand it to the trampoline via
    // the pending catch request. A catch frame runs the body and its completion — of any
    // code — is absorbed by `finish_catch` (which binds the result/options vars
    // and yields the status code). Mirrors `cmd_eval`'s pending request, but
    // catch's completion is caught rather than propagated.
    let evaluation = vm.script_evaluation(std::slice::from_ref(script));
    let error_line = vm.error_line();
    let prepared = vm
        .prepare_script_commands_as(&script.to_str(), evaluation)
        .and_then(|mut prepared| {
            // The frame of a compiled `catch` logs it for a fault in its first
            // command as well.
            if compiled.is_some() && prepared.prefix.is_none() {
                prepared.prefix = Some(vm.compile_script_cached_as("", evaluation)?);
            }
            Ok(prepared)
        });
    match prepared {
        Ok(prepared) if prepared.prefix.is_some() => {
            // A literal script was compiled with the code that holds it, and
            // only compiling a script of its own resets the line.
            if compiled.is_some() && !evaluates_word {
                vm.set_error_line(error_line);
            }
            vm.pending.catch = Some(crate::exec::CatchReq {
                script: prepared.prefix.expect("checked above"),
                resvar: resvar.map(|v| (*v).clone()),
                optvar: optvar.map(|v| (*v).clone()),
                fatal_tail: prepared.fatal_tail,
                compiled: compiled.is_some(),
                evaluates_word,
                location: if evaluates_word {
                    ScriptFrame::Eval
                } else {
                    vm.command_body_frame(args, 0, compiled.is_some())
                },
            });
            ok(Value::empty())
        }
        Ok(prepared) => {
            let comp = prepared
                .fatal_tail
                .map_or_else(|| ok(Value::empty()), |tail| vm.raise_fatal_tail(tail));
            vm.finish_catch(comp, resvar, optvar)
        }
        // A body that fails to *parse* is itself a catchable error: run the
        // epilogue directly with the parse-error completion (no body to execute).
        Err(e) => {
            let comp = Completion::new(Code::Error, Value::string(e.message), Value::empty());
            vm.finish_catch(comp, resvar, optvar)
        }
    }
}

impl Vm {
    /// Snapshot a completion through the shared standard-options planner.
    /// `catch`, compiled catch ranges, and `try` all use this adapter, so live
    /// error metadata and carried return options cannot drift between them.
    pub(crate) fn completion_options_snapshot(&self, comp: &Completion<Value>) -> Value {
        self.options_snapshot(comp, None)
    }

    /// The options of an event callback's completion once `frame` has been
    /// added to its trace, which every code but `ok` then carries.
    pub(crate) fn traced_options_snapshot(&self, comp: &Completion<Value>, frame: &str) -> Value {
        self.options_snapshot(comp, Some(frame))
    }

    fn options_snapshot(&self, comp: &Completion<Value>, frame: Option<&str>) -> Value {
        // An error's own metadata, behind its `-code`, is live state.
        let given = if comp.code == Code::Error {
            carried_options(&comp.options)
        } else {
            comp.options
                .as_list()
                .map_or_else(|_| Vec::new(), |items| items.to_vec())
        };
        let carried: Vec<_> = given
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[key, value]| (key.to_str().as_bytes().to_vec(), value.clone()))
            .collect();
        let (code, level) = if comp.code == Code::Return {
            let code = opt_get(&comp.options, "-code")
                .and_then(|value| value.as_int().ok())
                .and_then(|value| i32::try_from(value).ok())
                .map_or(Code::Ok, Code::from_int);
            let level = opt_get(&comp.options, "-level")
                .and_then(|value| value.as_int().ok())
                .unwrap_or(1);
            (code, level)
        } else {
            (comp.code, 0)
        };
        let active_error = code == Code::Error && comp.code == Code::Error && level == 0;
        let error = (code == Code::Error).then(|| ErrorOptions {
            error_code: Some(resolved_error_code(comp, self.runtime_version())),
            error_info: active_error.then(|| {
                self.error_info_value().map_or_else(
                    || opt_get(&comp.options, "-errorinfo").unwrap_or_else(|| comp.result.clone()),
                    Value::string,
                )
            }),
            error_stack: active_error
                .then(|| self.error_stack_for_completion(opt_get(&comp.options, "-errorstack"))),
            // A `return -errorinfo` sets the trace, and with it the line.
            error_line: (active_error
                || opt_get(&comp.options, "-errorinfo")
                    .is_some_and(|info| !info.to_str().is_empty()))
            .then(|| i64::from(self.error_line())),
            during: None,
        });
        let version = self.runtime_version();
        let rows = if let Some(frame) = frame {
            // 8.4 keeps no options for a `return` nothing has settled.
            let option = |name| {
                (comp.code == Code::Error || version.has_return_options_dictionary())
                    .then(|| opt_get(&comp.options, name))
                    .flatten()
            };
            let mut trace = error.unwrap_or(ErrorOptions {
                error_code: None,
                error_info: None,
                error_stack: None,
                error_line: None,
                during: None,
            });
            let info = trace
                .error_info
                .take()
                .or_else(|| option("-errorinfo"))
                .unwrap_or_else(|| comp.result.clone());
            trace.error_info = Some(Value::string(format!("{}\n    ({frame})", info.to_str())));
            if comp.code != Code::Error {
                trace.error_code =
                    Some(option("-errorcode").unwrap_or_else(|| Value::string("NONE")));
            }
            trace.error_line = Some(i64::from(self.error_line()));
            shared_options::plan_traced(version, code, level, &carried, &trace)
        } else {
            shared_options::plan(version, code, level, &carried, error.as_ref())
        };
        Value::list(
            rows.into_iter()
                .flat_map(|(key, value)| {
                    let value = match value {
                        OptionValue::Integer(value) => Value::int(value),
                        OptionValue::Value(value) => value,
                    };
                    [Value::string(String::from_utf8_lossy(&key)), value]
                })
                .collect(),
        )
    }

    /// Restore a frozen error completion after a successful `finally` body so
    /// subsequent procedure unwinding extends the original stack.
    pub(crate) fn restore_completion_error_state(&mut self, comp: &Completion<Value>) {
        if comp.code != Code::Error {
            return;
        }
        let info = opt_get(&comp.options, "-errorinfo")
            .unwrap_or_else(|| comp.result.clone())
            .to_str()
            .to_string();
        self.seed_error_info(info);
        if let Some(stack) = opt_get(&comp.options, "-errorstack") {
            self.seed_error_stack(&stack);
        }
        if let Some(line) = opt_get(&comp.options, "-errorline")
            .and_then(|value| value.as_int().ok())
            .and_then(|value| u32::try_from(value).ok())
        {
            self.set_error_line(line);
        }
    }

    /// The `catch` epilogue, shared by the explicit-stack catch frame
    /// ([`crate::exec`]'s `unwind`) and the `invoke_command` / parse-error
    /// fallbacks: from the body's completion `comp`, bind the result and options
    /// variables and return the status code as an integer (this `catch` command's
    /// result). An uncatchable `exit` unwind passes straight through; a failure to
    /// write a bind variable propagates as this catch's own error.
    ///
    /// `take_error_info` consumes the accumulated trace, so the same values feed
    /// both the options dict and the `$errorInfo`/`$errorCode` globals; a
    /// non-error completion still clears any in-flight trace so the next error
    /// starts fresh.
    pub(crate) fn finish_catch(
        &mut self,
        comp: Completion<Value>,
        resvar: Option<&Value>,
        optvar: Option<&Value>,
    ) -> Completion<Value> {
        if self.exit_pending() {
            return comp;
        }
        let opts = self.completion_options_snapshot(&comp);
        let error_meta = (comp.code == Code::Error).then(|| {
            let einfo = opt_get(&opts, "-errorinfo").map_or_else(
                || comp.result.to_str().to_string(),
                |value| value.to_str().to_string(),
            );
            let ecode = opt_get(&opts, "-errorcode")
                .unwrap_or_else(|| resolved_error_code(&comp, self.runtime_version()));
            (einfo, ecode)
        });
        let _ = self.take_error_info();
        // 8.4 and 8.5 replace a failed store's message with their own.
        if let Some(r) = resvar
            && let Err(e) = self.set_var(&r.to_str(), comp.result.clone())
        {
            return self.catch_store_failed(e, 0);
        }
        if let Some(o) = optvar
            && let Err(e) = self.set_var(&o.to_str(), opts)
        {
            return self.catch_store_failed(e, 1);
        }
        if let Some((einfo, ecode)) = &error_meta {
            self.publish_error(einfo, ecode);
        }
        self.poll_cancellation()
            .unwrap_or_else(|| ok(Value::int(comp.code.as_int())))
    }

    /// The error `catch` raises when it cannot store into its result or
    /// options variable.
    fn catch_store_failed(
        &mut self,
        failed: Completion<Value>,
        position: usize,
    ) -> Completion<Value> {
        match tcl_cmd_core::var::catch_store_failure(position, self.runtime_version()) {
            Some(message) => self.replaced_error(message),
            None => failed,
        }
    }

    /// `message` as a new error, without the trace of the one it replaces.
    fn replaced_error(&mut self, message: impl Into<String>) -> Completion<Value> {
        let _ = self.take_error_info();
        err(message)
    }

    /// The error of a loop that could not store into its variable `name`.
    pub(crate) fn loop_store_failed(
        &mut self,
        failed: Completion<Value>,
        (command, position, name): (&str, usize, &str),
        compiled: bool,
    ) -> Completion<Value> {
        use tcl_cmd_core::var::{LoopStoreFailure, loop_store_failure};
        match loop_store_failure(command, position, name, self.runtime_version(), compiled) {
            LoopStoreFailure::Replaced(message) => self.replaced_error(message),
            LoopStoreFailure::Traced(frame) => {
                self.with_error_info_frame(failed, &format!("\n    ({frame})"))
            }
            LoopStoreFailure::Plain => failed,
        }
    }

    /// The options dict a *compiled* catch range records when it absorbs
    /// `comp` — the same digestion [`Vm::finish_catch`] performs (consume the
    /// accumulated `errorInfo` trace, resolve the error code and line, publish
    /// the `$errorInfo`/`$errorCode` globals) minus the variable binding,
    /// which the bytecode epilogue does itself from
    /// `PUSH_RESULT`/`PUSH_RETURN_CODE`/`PUSH_RETURN_OPTS`.
    pub(crate) fn digest_catch_options(&mut self, comp: &Completion<Value>) -> Value {
        if comp.code == Code::Error {
            let opts = self.completion_options_snapshot(comp);
            let einfo = opt_get(&opts, "-errorinfo").map_or_else(
                || comp.result.to_str().to_string(),
                |value| value.to_str().to_string(),
            );
            let ecode = opt_get(&opts, "-errorcode")
                .unwrap_or_else(|| resolved_error_code(comp, self.runtime_version()));
            let _ = self.take_error_info();
            self.publish_error(&einfo, &ecode);
            opts
        } else {
            let opts = self.completion_options_snapshot(comp);
            let _ = self.take_error_info();
            opts
        }
    }
}

/// `unset ?-nocomplain? ?--? name ...` — remove variables / array elements.
fn cmd_unset(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let compiled = vm.pending.release_compiled.take().is_some();
    let is = |word: Option<&Value>, option: &str| word.is_some_and(|w| &*w.to_str() == option);
    // Each option is read once, in this order: any other word is a name.
    let nocomplain = is(args.first(), "-nocomplain");
    let rest = &args[usize::from(nocomplain)..];
    let rest = &rest[usize::from(is(rest.first(), "--"))..];
    for n in rest {
        let name = n.to_str();
        let lookup = if compiled && looks_like_element(&name) {
            vm.compiled_variable_lookup(&name)
        } else {
            tcl_cmd_core::VarLookup::Name
        };
        if let Err(c) = vm.unset_one_as(&name, !nocomplain, lookup) {
            return c;
        }
    }
    ok(Value::empty())
}

/// Whether `name` looks like an array element (`arr(k)`, `(k)`) — the test C's
/// `TclObjLookupVarEx` applies, through the one shared owner.
fn looks_like_element(name: &str) -> bool {
    tcl_syntax::naming::split_element_ref(name).is_some()
}

/// The unqualified tail of a possibly `::`-qualified variable name, splitting
/// at the last `::` **anywhere** in the name.
///
/// This is `global`'s rule, and the `::` genuinely may sit inside what looks
/// like an array index: `global v(x::y)` splits to the tail `y)`, which is not
/// an element, so C accepts it — while `global ::x::a(b)` splits to `a(b)` and
/// is refused. Both verified on 8.6.16 and 9.0.4.
fn name_tail(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// The tail `variable` checks — qualifier scanning stops at the **first `(`**,
/// so a `::` inside an array index never splits the name.
///
/// `variable` and `global` really do differ here, which is why they cannot
/// share [`name_tail`]: `variable v(x::y)` is `can't define ...: name refers to
/// an element in an array` (the whole word is one element reference, index
/// `x::y`), whereas the identical `global v(x::y)` is accepted because its
/// scan splits at the `::` and lands on the non-element tail `y)`. Splitting
/// `variable` the same way would make all five `::`-in-index spellings
/// silently succeed instead of erroring.
fn variable_name_tail(name: &str) -> &str {
    let scan_end = name.find('(').unwrap_or(name.len());
    match name[..scan_end].rfind("::") {
        Some(i) => &name[i + 2..],
        None => name,
    }
}

/// C's refusal when a qualified variable name's parent namespace is absent —
/// `TclObjLookupVar`'s `TCL_LEAVE_ERR_MSG` path, which takes the operation
/// word (`define` for `variable`, `access` for `global`) and reports the name
/// **as written**, with `errorCode` `TCL LOOKUP VARNAME`.
///
/// This check runs *before* the element-name guard: `variable ::nosuch::v(k)`
/// is a missing-namespace error, not an element error, on 8.6.16 and 9.0.4
/// alike. `upvar`'s own parent-namespace surface is a separate, uncovered
/// case.
fn missing_parent_ns(op: &str, name: &str) -> Completion<Value> {
    err_with_code(
        format!("can't {op} \"{name}\": parent namespace doesn't exist"),
        &lookup_var_error_code(name),
    )
}

/// C's `TCL LOOKUP VARNAME` detail is the scalar/array **base**, while the
/// human-readable message retains the name exactly as written. Keep that
/// split at the command adapter boundary so `variable`, `global`, and `upvar`
/// cannot drift (`::missing::v(k)` reports detail `::missing::v`).
fn lookup_var_error_code(name: &str) -> String {
    let base = tcl_syntax::naming::split_element_ref(name).map_or(name, |(base, _)| base);
    tcl_syntax::list::join_list(["TCL", "LOOKUP", "VARNAME", base])
}

/// C's `MakeUpvar` refusal for a link *target name* that looks like an array
/// element — a link is always to a scalar cell, so `upvar 0 zz (v)` and
/// `global a(b)` are hard errors rather than silent mislinks.
fn bad_link_name(name: &str) -> Completion<Value> {
    err_with_code(
        format!(
            "bad variable name \"{name}\": can't create a scalar variable that looks like an array element"
        ),
        "TCL UPVAR LOCAL_ELEMENT",
    )
}

/// Render the typed variable-resolver failure from [`Vm::link_upvar`].
pub(crate) fn upvar_link_error(
    error: crate::interp::UpvarLinkError,
    other: &str,
    local: &str,
) -> Completion<Value> {
    match error {
        crate::interp::UpvarLinkError::TargetNamespace => err_with_code(
            format!("can't access \"{other}\": parent namespace doesn't exist"),
            &lookup_var_error_code(other),
        ),
        crate::interp::UpvarLinkError::TargetNotArray => err_with_code(
            format!("can't access \"{other}\": variable isn't array"),
            &lookup_var_error_code(other),
        ),
        crate::interp::UpvarLinkError::Inverted => err_with_code(
            format!(
                "bad variable name \"{local}\": can't create namespace variable that refers to procedure variable"
            ),
            "TCL UPVAR INVERTED",
        ),
        crate::interp::UpvarLinkError::LocalElement => bad_link_name(local),
        crate::interp::UpvarLinkError::LocalNamespace => err_with_code(
            format!("can't create \"{local}\": parent namespace doesn't exist"),
            &lookup_var_error_code(local),
        ),
        crate::interp::UpvarLinkError::SelfLink => {
            err_with_code("can't upvar from variable to itself", "TCL UPVAR SELF")
        }
        crate::interp::UpvarLinkError::Exists => err_with_code(
            format!("variable \"{local}\" already exists"),
            "TCL UPVAR EXISTS",
        ),
        crate::interp::UpvarLinkError::Traced => err_with_code(
            format!("variable \"{local}\" has traces: can't use for upvar"),
            "TCL UPVAR TRACED",
        ),
    }
}

/// `global name ?name ...?` — link names to the global frame.
///
/// Outside a procedure `global` is a documented no-op: `Tcl_GlobalObjCmd`
/// returns `TCL_OK` before touching its arguments when the current frame *is*
/// the global frame. So the element-name guard below is reached only from a
/// proc — at top level and inside `namespace eval`, even `global (x)` and
/// `global a(b)` are accepted. Verified on 8.6.16 and 9.0.4, which agree.
fn cmd_global(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.is_empty() && vm.runtime_version() < TclVersion::V8_6 {
        return err("wrong # args: should be \"global varName ?varName ...?\"");
    }
    let in_proc = vm.in_proc_frame();
    if !in_proc {
        return ok(Value::empty());
    }
    for n in args {
        let nm = n.to_str();
        // Namespace resolution comes first: `global ::nosuch::v(k)` is a
        // missing-namespace error, not an element one.
        // The name is looked up from the global namespace.
        if !vm.var_parent_exists(&format!("::{nm}")) {
            return missing_parent_ns("access", &nm);
        }
        // C links under the *tail* and reports the tail: `global ::x::a(b)`
        // says `bad variable name "a(b)"`. Verified on 8.6.16 and 9.0.4.
        let tail = name_tail(&nm);
        // 8.4 makes a variable whose whole name is `a(b)`, which no element
        // access reaches.
        if looks_like_element(tail) && vm.runtime_version() >= TclVersion::V8_5 {
            if let Err(error) = vm.link_target_from(&nm, 0) {
                return upvar_link_error(error, &nm, tail);
            }
            return bad_link_name(tail);
        }
        if let Err(error) = vm.add_link(tail, 0, &nm) {
            return upvar_link_error(error, &nm, tail);
        }
    }
    ok(Value::empty())
}

/// `upvar ?level? otherVar localVar ?otherVar localVar ...?`.
fn cmd_upvar(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.len() < 2 {
        return err(
            "wrong # args: should be \"upvar ?level? otherVar localVar ?otherVar localVar ...?\"",
        );
    }
    // `Tcl_UpvarObjCmd`: an odd argument count leads with the level, which
    // must then be one; an even count takes the default.
    let level_word = (args.len() % 2 == 1).then(|| &args[0]);
    let rest = if level_word.is_some() {
        &args[1..]
    } else {
        args
    };
    let target = match frame_level(vm, level_word) {
        Ok(tcl_cmd_core::frame::FrameLevel::Named(level)) => level,
        Ok(tcl_cmd_core::frame::FrameLevel::Default(level)) if level_word.is_none() => level,
        Ok(tcl_cmd_core::frame::FrameLevel::Default(_)) => {
            let spec = args[0].to_str();
            return completion_from_cmd_error(tcl_cmd_core::frame::bad_level(&spec));
        }
        Err(bad) => return bad,
    };
    let mut i = 0;
    while i + 1 < rest.len() {
        let other = rest[i].to_str();
        let local = rest[i + 1].to_str();
        if let Err(error) = vm.link_upvar(target, &other, &local) {
            return upvar_link_error(error, &other, &local);
        }
        i += 2;
    }
    ok(Value::empty())
}

/// Resolve a `?level?` word as C's `TclObjGetFrame` does, or the `bad level`
/// completion (`TCL LOOKUP LEVEL`) when it names no frame.
fn frame_level(
    vm: &mut Vm,
    word: Option<&Value>,
) -> Result<tcl_cmd_core::frame::FrameLevel, Completion<Value>> {
    let current = vm.current_level();
    tcl_cmd_core::frame::frame_level(vm, word, current).map_err(|bad| {
        let spec = match (bad, word) {
            (tcl_cmd_core::frame::BadLevel::Word, Some(word)) => word.to_str().to_string(),
            _ => "1".to_string(),
        };
        completion_from_cmd_error(tcl_cmd_core::frame::bad_level(&spec))
    })
}

/// `uplevel ?level? arg ?arg ...?` — evaluate the concatenated args as a script
/// in the call frame `level` up (default 1, the caller). `#N` selects an
/// absolute level.
fn cmd_uplevel(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(first) = args.first() else {
        return err("wrong # args: should be \"uplevel ?level? command ?arg ...?\"");
    };
    let cur = vm.current_level();
    // A word that is no level is the command, run one level up.
    let (target, rest) = match frame_level(vm, Some(first)) {
        Ok(tcl_cmd_core::frame::FrameLevel::Named(level)) => (level, &args[1..]),
        Ok(tcl_cmd_core::frame::FrameLevel::Default(level)) => (level, args),
        Err(bad) => return bad,
    };
    if rest.is_empty() {
        return err("wrong # args: should be \"uplevel ?level? command ?arg ...?\"");
    }
    let script = if let [single] = rest {
        single.to_str().to_string()
    } else {
        let texts: Vec<_> = rest.iter().map(Value::to_str).collect();
        tcl_cmd_core::list::concat_strings(texts.iter().map(|text| &**text))
    };
    // The body runs on the explicit stack (yieldable), like `eval`
    // (coroutine-1.7/1.8/1.12). Any other level than the current one runs in
    // that frame's namespace, the frames above it carried on the activation
    // until it completes. As with `eval`, the clean prefix of a body whose
    // later commands do not parse runs before the parse error (#1603).
    let evaluation = vm.script_evaluation_for("uplevel", rest);
    let namespace = vm.namespace_at_level(target);
    match vm.prepare_script_commands_in_namespace_as(&script, &namespace, evaluation) {
        Ok(prepared) => match prepared.prefix {
            Some(unit) => {
                vm.pending.eval = Some(crate::exec::EvalReq {
                    script: unit,
                    label: Some("uplevel"),
                    cleanup_proc: None,
                    fatal_tail: prepared.fatal_tail,
                    level: (target != cur).then_some(target),
                    location: crate::cmd_frames::ScriptFrame::Uplevel(vm.uplevel_location(rest)),
                });
                ok(Value::empty())
            }
            None => prepared.fatal_tail.map_or_else(
                || ok(Value::empty()),
                |tail| vm.raise_fatal_body_tail(tail, "uplevel"),
            ),
        },
        Err(e) => err(e.message),
    }
}

/// `variable ?name value ...? name ?value?` — namespace variables (currently global).
pub(crate) fn cmd_variable(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.is_empty() && vm.runtime_version() < TclVersion::V8_6 {
        return err("wrong # args: should be \"variable ?name value...? name ?value?\"");
    }
    let mut i = 0;
    while i < args.len() {
        let name = args[i].to_str();
        // Alias the unqualified local spelling to the stable namespace cell.
        let local = name_tail(&name).to_owned();
        // C's `TclNRVariableObjCmd` rejects an element-looking target, checking
        // the tail but naming the *given* spelling: `variable ::x::v(k)` says
        // `can't define "::x::v(k)"`. Verified on 8.6.16 and 9.0.4.
        //
        // The check uses `variable`'s own tail rule, NOT the link tail above:
        // qualifier scanning stops at the first `(`, so `v(x::y)` stays one
        // element reference. Only the *check* uses it — the link name keeps its
        // existing derivation, so a name that passes the check links exactly as
        // before.
        //
        // Namespace resolution runs first, so `variable ::nosuch::v(k)` is a
        // missing-namespace error rather than an element one.
        if !vm.var_parent_exists(&name) {
            return missing_parent_ns("define", &name);
        }
        if looks_like_element(variable_name_tail(&name)) {
            return err_with_code(
                format!("can't define \"{name}\": name refers to an element in an array"),
                "TCL UPVAR LOCAL_ELEMENT",
            );
        }
        // Only a procedure gets a link.
        let in_proc = vm.in_proc_frame();
        let linked = if in_proc {
            vm.link_namespace_variable(&local, &name)
        } else {
            vm.declare_variable(&name).map(|_| ())
        };
        if let Err(error) = linked {
            return upvar_link_error(error, &name, &local);
        }
        if i + 1 < args.len() {
            // `set_var` follows the alias just installed to the real cell.
            let written = if in_proc { &*local } else { &*name };
            if let Err(e) = vm.set_var(written, args[i + 1].clone()) {
                return e;
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    ok(Value::empty())
}

#[cfg(test)]
mod tests {
    use super::parse_params;

    #[test]
    fn shared_proc_parameter_parser_adapts_to_vm_values() {
        let (params, has_args) = parse_params("a {b {hello world}} args").unwrap();
        assert!(has_args);
        assert_eq!(params[1].name, "b");
        let default = params[1].default.as_ref().unwrap().to_str();
        assert_eq!(&*default, "hello world");
        assert_eq!(
            parse_params("{{} default}").err().unwrap(),
            "argument with no name"
        );
        assert_eq!(
            parse_params("{ns::name}").err().unwrap(),
            "formal parameter \"ns::name\" is not a simple name"
        );
    }
}
