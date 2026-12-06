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

//! The variables the callback scripts of a module write.
//!
//! A command that stores a script to run after it returns — `after`,
//! `fileevent`, `bind`, a variable trace — leaves the write in that script
//! outside the control flow of the code that registered it: `set done 0;
//! after 100 { set done 1 }; while {!$done} { update }` never sees the store
//! that ends its loop. The script runs at the global level, or in the frame
//! of whatever fires it, so a plain name in it can be a variable the
//! registering function holds.
//!
//! Supplied modules select callback operands from the original invocation's
//! descriptor under the retained availability and installer command world.
//! Missing metadata, unknown future scope and unreadable values remain opaque.
//! Explicit standalone callers use [`CommandRegistry::callback_script_indices`].
//! These source queries grant no callback entry, physical frame or store.
//! This module holds no command name. It reads each selected value as the
//! script it is, and collects every name a command of it writes, destroys or
//! binds — the variable-name roles the registry gives each command, and the
//! aliases a `global`, `upvar` or `variable` declares. In standalone mode,
//! a callback whose command is a procedure of the module (`after 100 tick`) writes what that
//! procedure writes in the global frame
//! ([`crate::cfg_builder::global_write_info`]).
//!
//! Standalone mode also reads a callback word that is one `[…]` substitution
//! of a command the registry
//! states builds a command prefix (`after 100 [list tick $n]`, `-command [list
//! set done 1]`) is read as the command it builds, and so is a command prefix
//! the registry places at a word that more words follow (`interp alias {} safe
//! {} string length` runs `string length` with the caller's words appended).
//! A callback spelled as several words, which the registry names no position
//! for (`after 100 set done 1`), is read as the one script they concatenate
//! into.
//!
//! A callback the scan cannot read may write any variable, as a trace on a
//! computed name may ([`DeferredWrites::any`]): a word the run time computes
//! (`after 100 $script`), a substitution of any other command (`after 100
//! [build]`), a `{*}` expansion, a command whose head is computed
//! (`after 100 {$cmd x}`), and a command that is neither a procedure of the
//! module nor one of the registry (`after 100 finish`, an `interp alias`),
//! whose code the module does not contain.

mod supplied;

use std::collections::HashMap;
use tcl_binding::command_binding::ir;
use tcl_registry::facts::FactView;

use tcl_lexer::LexerConfig;
use tcl_registry::frame_effect::FrameArgLayout;
use tcl_registry::{
    ArgRole, InvocationWord, InvocationWords, StateTransition, Traits, TransitionSubject,
    VariableAliasTarget,
};
use tcl_syntax::word_rules::WordValueRules;

use crate::cfg_builder::global_write_info::{
    GlobalWriteInfo, detect_global_write_procs_with_registry, own_frame_global_writes_standalone,
    own_frame_global_writes_with_metadata_context,
};
use tcl_binding::command_binding::ModuleCommandBindings;
use tcl_binding::command_binding::ir::DeferredWrites;
use tcl_binding::command_binding::ir::Module;
use tcl_binding::command_binding::ir::Script;
use tcl_binding::command_binding::ir::Statement;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_binding::ir_helpers::{
    CommandWord, evaluated_command_substitutions, tokenise_command_words,
};
use tcl_binding::registry_invocation::{EffectiveInvocationWord, InvocationMetadataContext};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::words::WordExpr;

/// The names the callback scripts of `module` write, destroy or bind.
///
/// Read over every statement of the top-level script, every procedure, every
/// method and every `namespace eval` / `apply` body, and over each `[…]`
/// substitution one of their words carries: a callback registered as
/// `set id [after 100 { … }]` is as real as a bare one.
#[must_use]
pub(crate) fn scan_module(module: &Module, registry: FactView<'_>) -> DeferredWrites {
    if module.source_metadata_input.is_some()
        || !module.source_entry().metadata_context.is_standalone()
    {
        let mut effects = supplied::scan_module(module, registry);
        include_original_callback_procedure_writes(module, registry, &mut effects);
        return effects;
    }
    let mut scan = Scan {
        module,
        registry,
        config: module.lexer_config,
        procedure_writes: None,
        bindings: None,
        out: DeferredWrites::default(),
    };
    let procedures = module.procedures.values().map(|proc| &proc.body);
    let methods = module.methods.values().map(|method| &method.body);
    let units = module.body_lowerings().map(|(_, unit)| &unit.body);
    for script in std::iter::once(&module.top_level)
        .chain(procedures)
        .chain(methods)
        .chain(units)
    {
        scan.registrations(script);
    }
    include_original_callback_procedure_writes(module, registry, &mut scan.out);
    scan.out
}

/// Conditional original registration targets contribute MAY writes without
/// selecting a reached callback or removing unknown future-table residuals.
fn include_original_callback_procedure_writes(
    module: &Module,
    registry: FactView<'_>,
    effects: &mut DeferredWrites,
) {
    let Some(input) = module.source_metadata_input.as_ref() else {
        return;
    };
    let Some(realm) = tcl_binding::realm::document_realm_bindings_for_module(module, registry)
    else {
        return;
    };
    let mut writes = None;
    let mut pending = vec![&module.top_level];
    pending.extend(module.procedures.values().map(|procedure| &procedure.body));
    pending.extend(module.methods.values().map(|method| &method.body));
    pending.extend(module.body_lowerings().map(|(_, body)| &body.body));
    while let Some(script) = pending.pop() {
        for statement in &script.statements {
            pending.extend(statement.child_scripts());
            let Some(tokens) = script.retained_source_tokens_for_statement(statement) else {
                continue;
            };
            let Some(rows) = realm.original_source_callback_targets_for_tokens(input, tokens)
            else {
                continue;
            };
            for row in rows {
                if row.prefix().scope() != Some(tcl_registry::ScriptLookupScope::GlobalFrame) {
                    continue;
                }
                let Some(target) = row.target() else {
                    continue;
                };
                let Some(declaration) = target.declaration() else {
                    continue;
                };
                let Some(id) = target.original_ir_procedure_id(&module.procedures) else {
                    continue;
                };
                let Some(procedure) = module.procedures.get(&id) else {
                    continue;
                };
                if !module.procedure_ids.owns(id)
                    || procedure.declaration_site.as_ref() != Some(declaration.site())
                    || !module
                        .facts
                        .retained_source_bindings
                        .as_ref()
                        .is_some_and(|owner| {
                            owner.matches_original_procedure_summary(id, procedure)
                        })
                {
                    continue;
                }
                let summaries = writes.get_or_insert_with(|| {
                    detect_global_write_procs_with_registry(module, registry)
                });
                // Raised here, `any` names no site: every statement may.
                let Some(summary) = summaries.get(&id) else {
                    effects.any = true;
                    effects.any_sites.clear();
                    continue;
                };
                if summary.opaque_global_frame {
                    effects.any = true;
                    effects.any_sites.clear();
                }
                for name in &summary.names {
                    Scan::note_name(effects, name);
                }
            }
        }
    }
}

/// One word of an invocation, as far as the scan can read it.
#[derive(Clone)]
enum Arg {
    /// A word whose value is this text.
    Literal(String),
    /// A word that is one `[…]` substitution, holding the command it runs.
    Substitution(String),
    /// One word the run time computes.
    Dynamic,
}

/// The text of each word that has one, and nothing for the rest.
fn spellings_of(args: &[Arg]) -> Vec<&str> {
    args.iter()
        .map(|arg| arg.literal().unwrap_or_default())
        .collect()
}

/// `concat`: each word trimmed of surrounding white space, the empty ones
/// dropped, the rest joined with one space.
fn concat_words(words: &[&str]) -> String {
    words
        .iter()
        .map(|word| word.trim_matches([' ', '\t', '\n', '\u{b}', '\u{c}', '\r']))
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

impl Arg {
    fn literal(&self) -> Option<&str> {
        match self {
            Self::Literal(text) => Some(text),
            Self::Substitution(_) | Self::Dynamic => None,
        }
    }

    fn registry_word(&self) -> InvocationWord<'_> {
        match self {
            Self::Literal(text) => InvocationWord::Literal(text),
            Self::Substitution(_) | Self::Dynamic => InvocationWord::Dynamic,
        }
    }
}

struct Scan<'r> {
    module: &'r Module,
    registry: FactView<'r>,
    config: LexerConfig,
    /// What each procedure of the module writes in the global frame, taken
    /// the first time a callback names one.
    procedure_writes: Option<HashMap<ir::ProcedureId, GlobalWriteInfo>>,
    /// What the module binds each command name to, taken the first time a
    /// callback command that is no procedure of the module needs placing.
    bindings: Option<ModuleCommandBindings>,
    out: DeferredWrites,
}

impl Scan<'_> {
    /// Every command `script` runs, its nested bodies and substitutions
    /// included, for the callback words among its own.
    fn registrations(&mut self, script: &Script) {
        ir::for_each_statement(script, &mut |stmt| self.statement(stmt));
    }

    fn statement(&mut self, stmt: &Statement) {
        if matches!(stmt, Statement::NativeCall { .. }) {
            // Ordinary dispatch may register an unmodelled future write.
            // Original words do not select a catalogue callback descriptor.
            self.out.any = true;
            return;
        }
        if let Statement::Call {
            command,
            canonical_command,
            args,
            tokens,
            ..
        }
        | Statement::Barrier {
            command,
            canonical_command,
            args,
            tokens,
            ..
        } = stmt
            && tokens
                .as_ref()
                .is_none_or(|tokens| tokens.synthetic.is_none())
        {
            let head = canonical_command.as_deref().unwrap_or(command.as_str());
            let words: Vec<Option<Arg>> = match tokens {
                Some(tokens) if tokens.words_align_with_argv_text() => tokens
                    .words()
                    .iter()
                    .skip(1)
                    .map(|word| self.source_word(word))
                    .collect(),
                _ => args
                    .iter()
                    .map(|arg| Some(Arg::Literal(arg.clone())))
                    .collect(),
            };
            self.registration(head, &words);
        }
        for words in evaluated_command_substitutions(stmt, self.registry).all_commands() {
            self.embedded(words);
        }
    }

    /// One word of a statement as written: its value when the source states
    /// one, the command a lone `[…]` substitution runs, and `None` for a `{*}`
    /// expansion or a word the token snapshot does not represent.
    fn source_word(&self, word: &WordExpr) -> Option<Arg> {
        if let WordExpr::CommandSubstitution { spelling, .. } = word {
            return Some(Arg::Substitution(
                spelling
                    .strip_prefix('[')
                    .map_or(spelling.as_str(), |rest| {
                        rest.strip_suffix(']').unwrap_or(rest)
                    })
                    .to_owned(),
            ));
        }
        match tcl_binding::registry_invocation::effective_invocation_word(
            word,
            self.config.escapes,
            WordValueRules::from_config(&self.config),
        ) {
            EffectiveInvocationWord::Literal(text) => Some(Arg::Literal(text)),
            EffectiveInvocationWord::Dynamic
            | EffectiveInvocationWord::ArrayElementName { .. }
            | EffectiveInvocationWord::ByteLiteral(_) => Some(Arg::Dynamic),
            EffectiveInvocationWord::Expanded
            | EffectiveInvocationWord::KnownExpansion(_)
            | EffectiveInvocationWord::KnownByteExpansion(_)
            | EffectiveInvocationWord::Opaque => None,
        }
    }

    /// A command a `[…]` substitution of a statement runs.
    fn embedded(&mut self, words: &[CommandWord]) {
        let Some(head) = words.first().and_then(CommandWord::literal) else {
            return;
        };
        let args: Vec<Option<Arg>> = words
            .iter()
            .skip(1)
            .map(|word| self.substitution_word(word))
            .collect();
        self.registration(head, &args);
    }

    /// One word of a command read from a script's text, as [`Self::source_word`]
    /// reads one of a statement.
    fn substitution_word(&self, word: &CommandWord) -> Option<Arg> {
        if word.expanded {
            return None;
        }
        if let Some(text) = word.literal() {
            return Some(Arg::Literal(text.to_owned()));
        }
        // The word's written span stops at the last character inside a
        // delimiter, so its closing bracket may be absent.
        if let Some(rest) = word.raw.trim().strip_prefix('[') {
            let inner = rest.strip_suffix(']').unwrap_or(rest);
            let texts = tcl_binding::var_refs::command_subst_texts_with_config(
                &format!("[{inner}]"),
                self.config,
            );
            if texts.len() == 1 && texts[0] == inner {
                return Some(Arg::Substitution(inner.to_owned()));
            }
        }
        Some(Arg::Dynamic)
    }

    /// The callback words of one invocation, read as the scripts they are.
    /// A `None` word is a `{*}` expansion, whose argument count is unknown, so
    /// no position of the invocation can be told from another.
    fn registration(&mut self, head: &str, words: &[Option<Arg>]) {
        let Some(args) = words.iter().cloned().collect::<Option<Vec<Arg>>>() else {
            self.expanded_registration(head, words);
            return;
        };
        self.callbacks(head, &args, 0);
    }

    /// The callbacks the invocation `head args` stores, read, and the
    /// positions they sit at. A word the run time computes is a callback the
    /// scan cannot read.
    fn callbacks(&mut self, head: &str, args: &[Arg], depth: u32) -> Vec<usize> {
        let spellings = spellings_of(args);
        let indices = self.registry.callback_script_indices(
            head,
            &spellings,
            self.registry.own_surface_query(),
        );
        let prefixes = self.registry.command_prefixes(head, &spellings);
        for &index in &indices {
            let rest = args.get(index + 1..).unwrap_or_default();
            let builds_command = !rest.is_empty()
                && prefixes.iter().any(|&(at, _)| at == index)
                && !self.is_option_value(head, &spellings, index);
            match args.get(index) {
                Some(Arg::Literal(text)) if builds_command => {
                    self.prefix_command(text, rest, depth);
                }
                Some(Arg::Literal(text)) => self.script(text, depth),
                Some(Arg::Substitution(inner)) => self.command_prefix(inner, depth),
                Some(Arg::Dynamic) => self.out.any = true,
                None => {}
            }
        }
        if indices.is_empty() {
            self.concatenated_callback(head, args, &spellings, depth);
        }
        indices
    }

    /// An invocation with a `{*}` expansion stores any script it is given when
    /// its command can store one at all: which word is which is unknown.
    fn expanded_registration(&mut self, head: &str, words: &[Option<Arg>]) {
        let known: Vec<Arg> = words.iter().map_while(Option::clone).collect();
        let spellings = spellings_of(&known);
        let Some(call) =
            self.registry
                .resolve_call(head, &spellings, self.registry.own_surface_query())
        else {
            return;
        };
        let stores = |traits: Traits| {
            traits.contains(Traits::DEFERS_BODY) && !traits.contains(Traits::BODY_RUNS_IN_OWN_FRAME)
        };
        let may_store = match call.sub {
            Some(sub) => stores(call.spec.traits | sub.traits),
            None => {
                stores(call.spec.traits)
                    || call
                        .spec
                        .subcommands
                        .iter()
                        .any(|sub| stores(call.spec.traits | sub.traits))
            }
        };
        self.out.any |= may_store;
    }

    /// A script a command stores spelled as several words, which it joins as
    /// `concat` does (`after 100 set done 1`), has no position of its own in
    /// the registry, which names the callback of the form that has one word for
    /// it. The words from the first position at which that form names one are
    /// joined and read as that word is. No such position, and the invocation
    /// stores nothing (`after cancel …`, `after info`, a delay alone).
    fn concatenated_callback(&mut self, head: &str, args: &[Arg], spellings: &[&str], depth: u32) {
        let traits =
            self.registry
                .invocation_traits(head, spellings, self.registry.own_surface_query());
        if !traits.contains(Traits::DEFERS_BODY) || traits.contains(Traits::BODY_RUNS_IN_OWN_FRAME)
        {
            return;
        }
        for first in 0..args.len() {
            let words: Option<Vec<&str>> = args[first..].iter().map(Arg::literal).collect();
            let joined = words.as_deref().map_or_default(concat_words);
            let mut probe = spellings[..first].to_vec();
            probe.push(&joined);
            if !self
                .registry
                .callback_script_indices(head, &probe, self.registry.own_surface_query())
                .contains(&first)
            {
                continue;
            }
            if words.is_some() {
                self.script(&joined, depth);
            } else {
                self.out.any = true;
            }
            return;
        }
    }

    /// A command prefix at a word that more words follow: Tcl runs the command
    /// those words make, with the caller's own words appended (`interp alias {}
    /// safe {} string length` makes `safe x` the call `string length x`), so the
    /// first is its command and the rest are its words, read as
    /// [`Self::command_prefix`] reads the command a `[list …]` word builds.
    fn prefix_command(&mut self, head: &str, rest: &[Arg], depth: u32) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            self.out.any = true;
            return;
        }
        self.invocation(head, rest, depth);
    }

    /// Whether word `index` of `head`'s invocation is the value of one of its
    /// options (`-command {.t yview} -orient vertical`), a prefix that is one
    /// word whatever follows it.
    fn is_option_value(&self, head: &str, spellings: &[&str], index: usize) -> bool {
        let Some(option) = index.checked_sub(1).and_then(|at| spellings.get(at)) else {
            return false;
        };
        let Some(call) =
            self.registry
                .resolve_call(head, spellings, self.registry.own_surface_query())
        else {
            return false;
        };
        let options = call.sub.map_or(call.spec.options, |sub| sub.options);
        tcl_registry::spec::resolve_option_prefix(options, option)
            .is_some_and(tcl_registry::hover::OptionSpec::takes_value)
    }

    /// A callback word that is `[cmd …]` holds the command `cmd` builds when the
    /// registry states it builds a command prefix (`[list tick $n]`): the
    /// words after `cmd` are that command.
    fn command_prefix(&mut self, text: &str, depth: u32) {
        let commands = tokenise_command_words(text, self.config);
        let [words] = commands.as_slice() else {
            self.out.any = true;
            return;
        };
        let Some(builder) = words.first().and_then(CommandWord::literal) else {
            self.out.any = true;
            return;
        };
        let spellings: Vec<&str> = words
            .iter()
            .skip(1)
            .map(|word| word.literal().unwrap_or_default())
            .collect();
        if words.iter().skip(1).any(|word| word.expanded)
            || !self
                .registry
                .invocation_traits(builder, &spellings, self.registry.own_surface_query())
                .contains(Traits::BUILDS_COMMAND_PREFIX)
        {
            self.out.any = true;
            return;
        }
        self.command(&words[1..], depth);
    }

    /// The names every command of `text`, run as a script, writes.
    fn script(&mut self, text: &str, depth: u32) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            self.out.any = true;
            return;
        }
        for words in tokenise_command_words(text, self.config) {
            self.command(&words, depth);
        }
    }

    /// The names one command of a callback script writes, destroys or binds,
    /// and the scripts and substitutions its words carry.
    fn command(&mut self, words: &[CommandWord], depth: u32) {
        // A substitution runs whatever the command is, the head's included.
        for word in words.iter().filter(|word| word.substituted) {
            for inner in
                tcl_binding::var_refs::command_subst_texts_with_config(&word.raw, self.config)
            {
                self.script(&inner, depth + 1);
            }
        }
        let Some(head) = words.first().and_then(CommandWord::literal) else {
            // A computed command is any command at all.
            self.out.any = true;
            return;
        };
        if words.iter().skip(1).any(|word| word.expanded) {
            self.procedure(head);
            // Which word is which is unknown, so any variable may be written.
            self.out.any = true;
            return;
        }
        let args: Vec<Arg> = words
            .iter()
            .skip(1)
            .map(|word| self.substitution_word(word).unwrap_or(Arg::Dynamic))
            .collect();
        self.invocation(head, &args, depth);
    }

    /// The names the command `head args` writes, destroys or binds, and the
    /// scripts its words carry.
    fn invocation(&mut self, head: &str, args: &[Arg], depth: u32) {
        self.procedure(head);
        self.frame_reach(head);
        let spellings = spellings_of(args);
        let inputs: Vec<InvocationWord<'_>> = args.iter().map(Arg::registry_word).collect();
        self.variable_targets(head, args, &spellings, &inputs);
        self.aliases(head, &inputs);
        // A definition's body runs in a frame of its own, whose plain names
        // are its locals; anything else in this script runs where it does, and
        // a callback it stores runs later, read as a registration is.
        let invocation =
            self.registry
                .invocation_traits(head, &spellings, self.registry.own_surface_query());
        if !invocation.contains(Traits::BODY_RUNS_IN_OWN_FRAME) {
            let stored = self.callbacks(head, args, depth + 1);
            for index in self
                .registry
                .arg_indices_for_role(head, &spellings, ArgRole::Body)
            {
                if stored.contains(&index) {
                    continue;
                }
                match args.get(index) {
                    Some(Arg::Literal(body)) => self.script(body, depth + 1),
                    Some(Arg::Substitution(_) | Arg::Dynamic) => self.out.any = true,
                    None => {}
                }
            }
        }
        for index in self
            .registry
            .arg_indices_for_role(head, &spellings, ArgRole::LambdaLiteral)
        {
            match args.get(index) {
                Some(Arg::Literal(lambda)) => self.lambda(lambda, depth + 1),
                Some(Arg::Substitution(_) | Arg::Dynamic) => self.out.any = true,
                None => {}
            }
        }
    }

    /// A lambda a callback applies runs its body in a frame of its own, as a
    /// procedure runs its body, so it writes in the global frame what a
    /// procedure with that body would: the names its `global`, `variable`,
    /// `upvar #0` and qualified spellings reach, and what the procedures it
    /// calls write there ([`own_frame_global_writes_with_metadata_context`]);
    /// and the callbacks the body registers are callbacks too. `apply` reads the lambda as a list of
    /// its parameters, its body and the namespace the body runs in; a word that
    /// is no such list raises before the body runs.
    fn lambda(&mut self, text: &str, depth: u32) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            self.out.any = true;
            return;
        }
        let Ok(elements) = WordValueRules::from_config(&self.config).split_list(text) else {
            return;
        };
        let (Some(body), 2..=3) = (elements.get(1), elements.len()) else {
            return;
        };
        let namespace = elements.get(2).map_or_else(
            || "::".to_owned(),
            |namespace| tcl_syntax::naming::qualify("::", namespace),
        );
        let metadata = InvocationMetadataContext::for_module(self.registry, self.module);
        if metadata.is_none()
            && (self.module.source_metadata_input.is_some()
                || !self.module.source_entry().metadata_context.is_standalone())
        {
            self.out.any = true;
            return;
        }
        let config = self.config.nested().normalized();
        let lowerer = crate::lowering::Lowerer::with_config(self.registry, config);
        let mut lowerer = match metadata.and_then(InvocationMetadataContext::source_analysis_input)
        {
            Some(input) => lowerer.with_resolved_analysis_input(input.for_nested_source()),
            None => lowerer.with_dialect(self.module.dialect_profile),
        };
        lowerer.lower(body);
        // This scan walks the body's registrations itself, so the body's own
        // observer facts would only repeat it, once per enclosing lambda.
        let lambda_module = lowerer.finish_module_for_command_trust(body);
        let procedures = self.procedure_writes.get_or_insert_with(|| {
            detect_global_write_procs_with_registry(self.module, self.registry)
        });
        let bindings = self
            .bindings
            .get_or_insert_with(|| ModuleCommandBindings::analyse(self.module, self.registry));
        let mut frames = vec![(&lambda_module.top_level, namespace)];
        for (id, unit) in &lambda_module.body_units {
            if !lambda_module.lambda_body_units.contains(id) {
                continue;
            }
            let Some(namespace) = unit
                .body
                .namespace_context
                .as_deref()
                .and_then(tcl_names::namespace::SourceNamespaceKey::advisory_key)
            else {
                self.out.any = true;
                continue;
            };
            frames.push((&unit.body, namespace));
        }
        let mut names = Vec::new();
        for (body, namespace) in frames {
            let info = match metadata {
                Some(metadata) => own_frame_global_writes_with_metadata_context(
                    body,
                    self.registry,
                    bindings,
                    &namespace,
                    procedures,
                    &crate::cfg_builder::OriginalProcedureSummaryOwners::for_module(
                        self.module,
                        self.registry,
                    ),
                    (Some(metadata), config),
                ),
                None => own_frame_global_writes_standalone(
                    body,
                    self.registry,
                    bindings,
                    &namespace,
                    procedures,
                    &crate::cfg_builder::OriginalProcedureSummaryOwners::for_module(
                        self.module,
                        self.registry,
                    ),
                    config,
                ),
            };
            self.out.any |= info.opaque_global_frame;
            names.extend(info.names);
        }
        for name in &names {
            self.note(name);
        }
        self.registrations(&lambda_module.top_level);
        for (name, unit) in &lambda_module.body_units {
            if lambda_module.lambda_body_units.contains(name) {
                self.registrations(&unit.body);
            }
        }
    }

    /// A command that reaches the frame it runs in under names nothing states
    /// — `argparse`, or a command the document declares `-frame caller`
    /// ([`FrameArgLayout::OpaqueCallerVars`]) — writes, run as a callback,
    /// any name of the global frame. The frame effect is the catalogue's, or
    /// the one the document's declaration of a plain call states where the
    /// catalogue holds no command of that name
    /// ([`Module::declared_frame_effects`]).
    fn frame_reach(&mut self, head: &str) {
        let effect = self.registry.frame_effect(head).or_else(|| {
            tcl_binding::declared_frame_effects::declared_frame_effect_for_metadata(
                &self.module.declared_frame_effects,
                head,
            )
        });
        if effect.is_some_and(|effect| effect.layout == FrameArgLayout::OpaqueCallerVars) {
            self.out.any = true;
        }
    }

    /// A callback whose command is a procedure of the module runs its body:
    /// what the body writes in the global frame changes when the callback
    /// fires.
    fn procedure(&mut self, head: &str) {
        // A materialized callback head carries no original future lookup.
        // It cannot select a body summary from a name or reporting label.
        let unbound = self.is_unbound_registry_command(head);
        self.out.any |= !unbound;
    }

    /// Whether `head`, run at the global level, is a command of the registry
    /// the module leaves as it ships: the one target its bindings give it is
    /// the registry's own descriptor of that spelling, with no argument an
    /// `interp alias` prepends.
    fn is_unbound_registry_command(&mut self, head: &str) -> bool {
        let bindings = self
            .bindings
            .get_or_insert_with(|| ModuleCommandBindings::analyse(self.module, self.registry));
        if bindings.target_resolution_may_be_unknown(head, "::") {
            return false;
        }
        let mut targets = bindings.targets(head, "::").into_iter();
        let (Some(target), None) = (targets.next(), targets.next()) else {
            return false;
        };
        target.registry_backed
            && target.prepended.is_empty()
            && self.registry.get(head).is_some_and(|spec| {
                tcl_registry::command_descriptor_labels_match(
                    &target.command,
                    spec.descriptor_key().label(),
                )
            })
    }

    /// The variables the registry says a command writes, destroys, binds or
    /// iterates: every word in a variable-name role, and the value writes its
    /// resolution states.
    fn variable_targets(
        &mut self,
        head: &str,
        args: &[Arg],
        spellings: &[&str],
        inputs: &[InvocationWord<'_>],
    ) {
        for index in self
            .registry
            .arg_indices_for_role(head, spellings, ArgRole::VarWrite)
        {
            match args.get(index) {
                Some(Arg::Literal(name)) => self.note(name),
                Some(Arg::Dynamic | Arg::Substitution(_)) => self.out.any = true,
                None => {}
            }
        }
        let projection = self
            .registry
            .variable_write_projection(InvocationWords::structured(
                InvocationWord::Literal(head),
                inputs,
            ));
        for name in &projection.literal_names {
            self.note(name);
        }
        self.out.any |= projection.opaque_variable_frame;
        for index in self
            .registry
            .arg_indices_for_role(head, spellings, ArgRole::LoopVarList)
        {
            match args.get(index) {
                Some(Arg::Literal(list)) => {
                    let rules =
                        tcl_syntax::word_rules::WordValueRules::of_profile(self.registry.profile());
                    match rules.split_list(list) {
                        Ok(names) => names.iter().for_each(|name| self.note(name)),
                        Err(_) => self.out.any = true,
                    }
                }
                Some(Arg::Dynamic | Arg::Substitution(_)) => self.out.any = true,
                None => {}
            }
        }
    }

    /// The local and the cell of each alias a command declares (`global`,
    /// `upvar`, `variable`, `namespace upvar`): a write through the local is a
    /// write of the cell.
    fn aliases(&mut self, head: &str, inputs: &[InvocationWord<'_>]) {
        let words = InvocationWords::structured(InvocationWord::Literal(head), inputs);
        let Some(resolved) = self
            .registry
            .resolve_structured_invocation(words, self.registry.own_surface_query())
            .resolved()
        else {
            return;
        };
        for fact in resolved.state_transitions().facts() {
            let StateTransition::VariableCellAlias(alias) = &fact.transition else {
                continue;
            };
            self.subject(&alias.local);
            match &alias.target {
                VariableAliasTarget::Global { variable }
                | VariableAliasTarget::CurrentNamespace { variable }
                | VariableAliasTarget::CallerSelectedFrame { variable, .. }
                | VariableAliasTarget::Namespace { variable, .. } => self.subject(variable),
            }
        }
    }

    fn subject(&mut self, subject: &TransitionSubject) {
        match subject {
            TransitionSubject::Literal(name)
            | TransitionSubject::LocatedLiteral { value: name, .. } => self.note(name),
            TransitionSubject::LocatedNativeBytes { .. } | TransitionSubject::Unknown { .. } => {
                self.out.any = true;
            }
        }
    }

    /// Record a name: without a leading `::`, and with an element's array.
    fn note(&mut self, name: &str) {
        Self::note_name(&mut self.out, name);
    }

    fn note_name(out: &mut DeferredWrites, name: &str) {
        tcl_binding::command_binding::trace_registrations::record_possible_write_name(
            &mut out.names,
            name,
            tcl_binding::command_binding::trace_registrations::WriteNamePolicy::DeferredGlobal,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deferred_write_names_preserve_empty_literal_and_array_protection() {
        let mut writes = DeferredWrites::default();
        for name in ["", "$counter", "::n::array(key)"] {
            Scan::note_name(&mut writes, name);
        }
        assert!(writes.names.contains(""));
        assert!(writes.names.contains("$counter"));
        assert!(!writes.names.contains("counter"));
        assert!(writes.names.contains("n::array(key)"));
        assert!(writes.names.contains("n::array"));
        assert!(!writes.names.contains("array"));
        assert!(!writes.any);
    }
}
