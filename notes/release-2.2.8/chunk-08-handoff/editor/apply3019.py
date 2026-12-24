import re,sys
R='/home/user/tcl-lsp/rust/'
def sub(path, pairs):
    s=open(R+path).read()
    for old,new,*n in pairs:
        want=n[0] if n else 1
        c=s.count(old)
        assert c==want,(path,c,old[:90])
        s=s.replace(old,new)
    open(R+path,'w').write(s)

# --- lexer
p='tcl-lexer/src/ranges.rs'
s=open(R+p).read()
s=s.replace("            invalid: None,\n            resume","            invalid: None,\n            open_command: None,\n            resume")
s=s.replace("                        invalid: None,\n                        resume","                        invalid: None,\n                        open_command: None,\n                        resume")
s=s.replace("        invalid: None,\n        resume: last_close","        invalid: None,\n        open_command: None,\n        resume: last_close")
s=s.replace("        invalid: scan.invalid,\n        resume,","        invalid: scan.invalid,\n        open_command: scan.outer_script,\n        resume,")
i=s.index("pub struct ArrayIndexScan"); j=s.index("}\n",i)
s=s[:j]+"    /// Offset of the outermost `[` still open where the input ran out.\n    pub open_command: Option<usize>,\n"+s[j:]
open(R+p,'w').write(s)

# --- scope.rs
sub('tcl-compiler/src/analyser/scope.rs',[
("""/// The complete command substitutions written in a `$name(index)` token, as
/// `Cmd` tokens whose `end` is the closing bracket (the #527 convention).
///
/// The structural scan is the lexer's own; a scan that is unterminated,
/// rejects an index byte, or ends anywhere but the token's end yields none.
fn array_index_substitutions(
    source: &str,
    var: Token,
    config: tcl_lexer::LexerConfig,
) -> Vec<Token> {
    let bytes = source.as_bytes();
""","""/// The command substitutions written in a `$name(index)` token, as `Cmd`
/// tokens whose `end` is the closing bracket (the #527 convention), or the
/// region's end for one still being written.
///
/// The structural scan is the lexer's own; a scan that rejects an index byte
/// or ends anywhere but the token's end yields none.
fn array_index_substitutions(
    source: &str,
    region_end: usize,
    var: Token,
    config: tcl_lexer::LexerConfig,
) -> Vec<Token> {
    let Some(bytes) = source.as_bytes().get(..region_end) else {
        return Vec::new();
    };
"""),
("""    if scan.invalid.is_some()
        || scan.end != tcl_lexer::ArrayIndexEnd::Closed(var.span.end() as usize)
    {
        return Vec::new();
    }
    substitutions
""","""    let token_end = var.span.end() as usize;
    let reaches_token_end = match scan.end {
        tcl_lexer::ArrayIndexEnd::Closed(end) => end == token_end,
        tcl_lexer::ArrayIndexEnd::Unterminated => region_end == token_end,
    };
    if scan.invalid.is_some() || !reaches_token_end {
        return Vec::new();
    }
    if let Some(open) = scan.open_command.and_then(|open| u32::try_from(open).ok()) {
        substitutions.push(Token::with_content_offset(
            TokenType::Cmd,
            Span::new(open, var.span.end()),
            1,
        ));
    }
    substitutions
"""),
("""/// Capture the substitutions written in an array index. The capture walk is
/// the only one that looks there, so the variable reads it finds are
/// discarded (an analysis that captures records the same facts as one that
/// does not) and an iRules runtime eval it finds withdraws the capture
/// instead of changing the analysis.
fn capture_array_index_substitutions(
    source: &str,
    var: Token,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    mut capture: EventSubstitutionCapture<'_>,
    runtime_eval: Option<bool>,
) {
    let mut index_eval = runtime_eval.map(|_| false);
    for substitution in array_index_substitutions(source, var, lexer_config) {
        collect_cmd_subst_reads(
            source,
            substitution,
            registry,
            lexer_config,
            &mut Vec::new(),
            Some(capture.reborrow()),
            &mut index_eval,
        );
    }
    if index_eval == Some(true) {
        *capture.revoked = true;
    }
}
""","""/// Capture substitutions the ordinary walk does not reach in this position.
/// The variable reads found here are discarded (an analysis that captures
/// records the same facts as one that does not) and an iRules runtime eval
/// withdraws the capture instead of changing the analysis.
fn capture_substitutions(
    source: &str,
    substitutions: Vec<Token>,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    mut capture: EventSubstitutionCapture<'_>,
    runtime_eval: Option<bool>,
) {
    let mut capture_eval = runtime_eval.map(|_| false);
    for substitution in substitutions {
        collect_cmd_subst_reads(
            source,
            substitution,
            registry,
            lexer_config,
            &mut Vec::new(),
            Some(capture.reborrow()),
            &mut capture_eval,
        );
    }
    if capture_eval == Some(true) {
        *capture.revoked = true;
    }
}

fn capture_array_index_substitutions(
    source: &str,
    var: Token,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    capture: EventSubstitutionCapture<'_>,
    runtime_eval: Option<bool>,
) {
    let substitutions = array_index_substitutions(source, capture.region_end, var, lexer_config);
    capture_substitutions(
        source,
        substitutions,
        registry,
        lexer_config,
        capture,
        runtime_eval,
    );
}

/// Capture the substitutions a braced expression operand evaluates, including
/// those in its array indices and quoted strings. `owner` is the written head
/// of the command that evaluates it.
fn capture_expr_substitutions(
    source: &str,
    expr_tok: Token,
    owner: Option<Span>,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    mut capture: EventSubstitutionCapture<'_>,
    runtime_eval: Option<bool>,
) {
    let Some(owner) = owner.filter(|_| is_closed_braced_word(source, expr_tok)) else {
        return;
    };
    let Some((inner, base)) = inner_of(source, expr_tok) else {
        return;
    };
    let Some(capture) = capture.for_body(expr_tok.span.end() as usize, owner) else {
        return;
    };
    let profile = registry
        .profile()
        .unwrap_or_else(tcl_dialect::DialectProfile::plain_tcl);
    let substitutions =
        tcl_syntax::expr::command_substitution_spans(inner, profile, lexer_config, |_| true)
            .into_iter()
            .map(|span| {
                Token::with_content_offset(
                    TokenType::Cmd,
                    Span::new(span.start() + base, span.end() + base - 1),
                    1,
                )
            })
            .collect();
    capture_substitutions(
        source,
        substitutions,
        registry,
        lexer_config,
        capture,
        runtime_eval,
    );
}

/// Capture the substitutions of a bracketed command's script that runs in
/// another frame (an `uplevel` body or an `apply` lambda body).
fn capture_foreign_frame_body(
    source: &str,
    command: &crate::segmenter::SegmentedCommand,
    args: &[&str],
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    mut capture: EventSubstitutionCapture<'_>,
    runtime_eval: Option<bool>,
) {
    let Some(owner) = written_control_head(source, command) else {
        return;
    };
    let word = |index: usize| {
        (command.single_token_word.get(index + 1) == Some(&true))
            .then(|| command.argv.get(index + 1).copied())
            .flatten()
            .filter(|token| is_closed_braced_word(source, *token))
    };
    let body = shifted_frame_script(registry, command.name(), args)
        .and_then(word)
        .or_else(|| {
            let index = lambda_word(registry, command.name(), args)?;
            let elements = lambda_elements(args.get(index)?, word(index)?, lexer_config);
            written_lambda_body(source, &elements)
        });
    let Some((body, (inner, base))) = body.and_then(|body| Some((body, inner_of(source, body)?)))
    else {
        return;
    };
    let Some(mut capture) = capture.for_body(body.span.end() as usize, owner) else {
        return;
    };
    let mut capture_eval = runtime_eval.map(|_| false);
    for nested in crate::segmenter::segment_commands_with_offset_and_config(inner, base, lexer_config)
    {
        collect_script_command_reads(
            source,
            &nested,
            registry,
            lexer_config,
            &mut Vec::new(),
            Some(capture.reborrow()),
            &mut capture_eval,
        );
    }
    if capture_eval == Some(true) {
        *capture.revoked = true;
    }
}

/// The argument index of the one script word a shifted-frame command
/// evaluates; `None` when it concatenates several.
pub(super) fn shifted_frame_script(
    registry: &tcl_registry::CommandRegistry,
    name: &str,
    args: &[&str],
) -> Option<usize> {
    let shifted = tcl_registry::Traits::EVALUATES_IN_SHIFTED_FRAME;
    registry
        .get(name)
        .filter(|spec| spec.traits.contains(shifted))?;
    let [index] = registry.arg_indices_for_role(name, args, tcl_registry::ArgRole::Body)[..] else {
        return None;
    };
    (index + 1 == args.len()).then_some(index)
}

fn lambda_word(
    registry: &tcl_registry::CommandRegistry,
    name: &str,
    args: &[&str],
) -> Option<usize> {
    registry
        .arg_indices_for_role(name, args, tcl_registry::ArgRole::LambdaLiteral)
        .first()
        .copied()
}

/// Split a braced lambda literal into its list elements. Re-segmenting the
/// content at its absolute offset yields words carrying absolute-span tokens;
/// flattening across commands keeps params and body paired when a multi-line
/// lambda puts them on separate lines (a newline splits *commands*, not
/// *list elements*).
pub(super) fn lambda_elements(
    text: &str,
    lambda: Token,
    lexer_config: tcl_lexer::LexerConfig,
) -> Vec<(Token, String)> {
    let base = lambda.span.start() + u32::from(lambda.content_offset);
    crate::segmenter::segment_commands_with_offset_and_config(text, base, lexer_config)
        .iter()
        .flat_map(|command| {
            command
                .argv
                .iter()
                .copied()
                .zip(command.texts.iter().cloned())
        })
        .collect()
}

/// The body word of a well-formed lambda, when its text is written source.
pub(super) fn written_lambda_body(source: &str, elements: &[(Token, String)]) -> Option<Token> {
    let (body, text) = match elements {
        [_, body] => body,
        [_, body, (_, namespace)] if !crate::naming::is_dynamic_word(namespace) => body,
        _ => return None,
    };
    (is_closed_braced_word(source, *body)
        && inner_of(source, *body).is_some_and(|(inner, _)| inner == text))
    .then_some(*body)
}

pub(super) fn is_closed_braced_word(source: &str, word: Token) -> bool {
    word.kind == TokenType::Str
        && word.content_offset == 1
        && source.as_bytes().get(word.span.start() as usize) == Some(&b'{')
        && tcl_lexer::word_closer_offset_at(source, word.span).is_some()
}
"""),
("""            collect_expr_reads(source, *arg, registry, lexer_config, out, runtime_eval);
""","""            collect_expr_reads(source, *arg, registry, lexer_config, out, runtime_eval);
            if let Some(capture) = event_sites.as_mut() {
                capture_expr_substitutions(
                    source,
                    *arg,
                    written_control_head(source, cmd),
                    registry,
                    lexer_config,
                    capture.reborrow(),
                    *runtime_eval,
                );
            }
"""),
("""    let structural = registry
        .get(cmd_name)
        .is_some_and(|s| s.body_kind == tcl_registry::BodyKind::Structural);
""","""    let structural = registry
        .get(cmd_name)
        .is_some_and(|s| s.body_kind == tcl_registry::BodyKind::Structural);
    if let Some(capture) = event_sites.as_mut() {
        capture_foreign_frame_body(
            source,
            cmd,
            &post,
            registry,
            lexer_config,
            capture.reborrow(),
            *runtime_eval,
        );
    }
"""),
("""            for tok in &cmd.all_tokens {
                let event_sites = event_region_end
                    .filter(|_| matches!(tok.kind, TokenType::Cmd | TokenType::Var))
                    .map(|region_end| EventSubstitutionCapture {
                        region_end,
                        remaining_depth: crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.0,
                        owners: control_body_owners.cloned(),
                        sites: &mut self.result.event_substitution_commands,
                        revoked: &mut capture_revoked,
                    });
""","""            let mut capture = event_region_end.map(|region_end| EventSubstitutionCapture {
                region_end,
                remaining_depth: crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.0,
                owners: control_body_owners.cloned(),
                sites: &mut self.result.event_substitution_commands,
                revoked: &mut capture_revoked,
            });
            for tok in &cmd.all_tokens {
                let event_sites = capture
                    .as_mut()
                    .filter(|_| matches!(tok.kind, TokenType::Cmd | TokenType::Var))
                    .map(EventSubstitutionCapture::reborrow);
"""),
("""                        &mut extra,
                        &mut runtime_eval,
                    );
                }
            }
            // Registry `VarRead`-role""","""                        &mut extra,
                        &mut runtime_eval,
                    );
                    if let Some(capture) = capture.as_mut() {
                        capture_expr_substitutions(
                            &self.source,
                            *arg,
                            written_control_head(&self.source, cmd),
                            registry,
                            lexer_config,
                            capture.reborrow(),
                            runtime_eval,
                        );
                    }
                }
            }
            // Registry `VarRead`-role"""),
])

# --- handlers.rs
sub('tcl-compiler/src/analyser/handlers.rs',[
("""    /// Root definitions and definitions in a captured namespace script have
    /// a source-mapped command frame for completion.
""","""    /// Root definitions, and definitions in a captured namespace script or
    /// procedure body, have a source-mapped command frame for completion. A
    /// procedure defined under a method has the receiver's namespace, which
    /// the source does not name.
"""),
("""            super::scope::scope_at(&self.result.global_scope, path)
                .is_some_and(|scope| scope.kind == super::types::ScopeKind::Namespace)
        }""","""            use super::types::ScopeKind;
            let kind_at = |depth: usize| {
                super::scope::scope_at(&self.result.global_scope, &path[..depth])
                    .map(|scope| scope.kind)
            };
            match kind_at(path.len()) {
                Some(ScopeKind::Namespace) => true,
                Some(ScopeKind::Proc) => (1..path.len())
                    .all(|depth| {
                        matches!(kind_at(depth), Some(ScopeKind::Namespace | ScopeKind::Proc))
                    }),
                _ => false,
            }
        }"""),
("""        // Split the lambda literal into its list elements. Re-segmenting the
        // brace-stripped content (`args[0]`) at the lambda's absolute content
        // offset yields the elements as command words carrying absolute-span
        // tokens; flattening across commands keeps params / body paired even
        // when a multi-line lambda puts them on separate lines (a newline
        // splits *commands*, not *list elements*).
        let base = lambda_tok.span.start() + u32::from(lambda_tok.content_offset);
        let segmented = crate::segmenter::segment_commands_with_offset_and_config(
            &args[0],
            base,
            self.lexer_config(),
        );
        Some(
            segmented
                .iter()
                .flat_map(|c| c.argv.iter().copied().zip(c.texts.iter().cloned()))
                .collect(),
        )
""","""        Some(super::scope::lambda_elements(
            &args[0],
            lambda_tok,
            self.lexer_config(),
        ))
"""),
("""        arg_tokens: &[Token],
        scope_path: &[usize],
    ) -> bool {
        // A literal braced lambda parses directly; a dynamic one""","""        arg_tokens: &[Token],
        scope_path: &[usize],
        completion_owner: Option<Span>,
    ) -> bool {
        // A literal braced lambda parses directly; a dynamic one"""),
("""        let elements = if let Some(elements) = self.parse_apply_lambda_elements(args, arg_tokens) {
            elements
        } else {""","""        let mut completion_owners = None;
        let elements = if let Some(elements) = self.parse_apply_lambda_elements(args, arg_tokens) {
            completion_owners = super::scope::written_lambda_body(&self.source, &elements)
                .filter(|_| super::scope::is_closed_braced_word(&self.source, arg_tokens[0]))
                .and_then(|body| self.written_body_completion_owners(completion_owner, body));
            elements
        } else {"""),
("""                scope_name,
                params,
                completion_owner: None,
                seeded_variables: Vec::new(),
                // Attached later by `fill_deferred_bodies` for bodies with a
                // fold candidate.
                command_trust: None,
                ensemble_targets: Vec::new(),
                prefixless_ensembles: Vec::new(),
                oo_defining_class: None,
                safe_interp_ctx,
            });
        } else {
            self.analyse_body(&body_text, body_tok, &child_path);
        }
        self.last_comment = saved_comment;""","""                scope_name,
                params,
                completion_owner: completion_owners,
                seeded_variables: Vec::new(),
                // Attached later by `fill_deferred_bodies` for bodies with a
                // fold candidate.
                command_trust: None,
                ensemble_targets: Vec::new(),
                prefixless_ensembles: Vec::new(),
                oo_defining_class: None,
                safe_interp_ctx,
            });
        } else {
            let enclosing = self.replace_event_control_body(body_tok, completion_owners);
            self.analyse_body(&body_text, body_tok, &child_path);
            self.event_control_body = enclosing;
        }
        self.last_comment = saved_comment;"""),
])

# --- commands.rs
sub('tcl-compiler/src/analyser/commands.rs',[
("            self.handle_apply_command(rest_args, rest_tokens, scope_path);","            self.handle_apply_command(rest_args, rest_tokens, scope_path, None);"),
("                    self.handle_apply_command(args, arg_tokens, scope_path);","                    self.handle_apply_command(args, arg_tokens, scope_path, None);"),
("            Hook::Apply => self.handle_apply_command(args, arg_tokens, scope_path),","""            Hook::Apply => self.handle_apply_command(
                args,
                arg_tokens,
                scope_path,
                self.written_completion_head(cmd_tok, cmd_name),
            ),"""),
("            Hook::Uplevel => self.handle_uplevel_command(args, arg_tokens, scope_path),","""            Hook::Uplevel => {
                let owner = self.written_completion_head(cmd_tok, cmd_name);
                let body = self.shifted_frame_body(owner, cmd_name, args, arg_tokens, arg_single);
                let enclosing = body.map(|body| self.set_event_control_body(owner, body));
                let handled = self.handle_uplevel_command(args, arg_tokens, scope_path);
                if let Some(enclosing) = enclosing {
                    self.event_control_body = enclosing;
                }
                handled
            }"""),
("""    pub(super) fn set_event_control_body(
""","""    fn shifted_frame_body(
        &self,
        owner: Option<Span>,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
    ) -> Option<Token> {
        owner?;
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let index =
            super::scope::shifted_frame_script(self.registry.as_deref()?, cmd_name, &words)?;
        arg_tokens
            .get(index)
            .copied()
            .filter(|_| arg_single.get(index) == Some(&true))
    }

    pub(super) fn set_event_control_body(
"""),
("""        body.kind == TokenType::Str
            && body.content_offset == 1
            && self.source.as_bytes().get(body.span.start() as usize) == Some(&b'{')
            && tcl_lexer::word_closer_offset_at(&self.source, body.span).is_some()
""","""        super::scope::is_closed_braced_word(&self.source, body)
"""),
])

# --- command_binding.rs
sub('tcl-compiler/src/command_binding.rs',[
("""    /// The named rebindings touch only math functions.""","""    /// Whether a command named `tail` may be bound in a namespace other than
    /// the global one: the question for a body whose namespace the caller
    /// cannot name.
    #[must_use]
    pub fn may_bind_in_some_namespace(&self, tail: &str) -> bool {
        !self.opaque_namespaces.is_empty()
            || self
                .names
                .iter()
                .chain(&self.rebound)
                .any(|name| crate::naming::key_tail(&nqn(name)) == tail)
    }

    /// The named rebindings touch only math functions."""),
])

# --- db
sub('tcl-lsp-db/src/lib.rs',[
("""            unit,
            registry.generation(),
            profile.is_irules(),
            &result,""","""            unit,
            registry,
            profile.is_irules(),
            &result,"""),
("""    registry_generation: u64,
    is_irules: bool,
    analysis: &AnalysisResult,""","""    registry: &CommandRegistry,
    is_irules: bool,
    analysis: &AnalysisResult,"""),
("""        let owners_are_builtins = site.control_body_owners.as_deref().is_none_or(|owners| {
            owners.iter().all(|owner| {
                *owner_trust
                    .entry((*owner, method.is_some()))
                    .or_insert_with(|| {
                        text.get(owner.as_range()).is_some_and(|head| {
                            completion_head_is_builtin(unit, analysis, head, owner.start(), trust)
                        })
                    })
            })
        });
""","""        let mut named_frame = true;
        let owners_are_builtins = site.control_body_owners.as_deref().is_none_or(|owners| {
            owners.iter().all(|owner| {
                let head = text.get(owner.as_range()).unwrap_or_default();
                let trusted = *owner_trust
                    .entry((*owner, method.is_some()))
                    .or_insert_with(|| {
                        completion_head_is_builtin(
                            unit,
                            analysis,
                            head,
                            named_frame.then_some(owner.start()),
                            trust,
                        )
                    });
                named_frame &= !runs_body_in_foreign_frame(registry, head);
                trusted
            })
        });
"""),
("completion_head_is_builtin(unit, analysis, head, offset, trust)","completion_head_is_builtin(\n                        unit,\n                        analysis,\n                        head,\n                        named_frame.then_some(offset),\n                        trust,\n                    )"),
("EventSubstitutionSites(registry_generation, sites.into())","EventSubstitutionSites(registry.generation(), sites.into())"),
("""/// A written head can use the global registry grammar only while closer
/// command bindings in its scope or `TclOO` namespace path cannot shadow it.
""","""/// Whether the command evaluates its script in a namespace other than the one
/// it is written in: a caller's frame, or the namespace a lambda names.
fn runs_body_in_foreign_frame(registry: &CommandRegistry, head: &str) -> bool {
    registry.get(head).is_some_and(|spec| {
        spec.traits
            .contains(tcl_registry::Traits::EVALUATES_IN_SHIFTED_FRAME)
            || spec
                .arg_roles
                .iter()
                .any(|(_, role)| *role == tcl_registry::ArgRole::LambdaLiteral)
    })
}

/// A written head can use the global registry grammar only while closer
/// command bindings in its scope or `TclOO` namespace path cannot shadow it.
/// With no `offset` the namespace is not known, so a binding in any namespace
/// can.
"""),
("""    head: &str,
    offset: u32,
    trust: tcl_compiler::sccp::FoldTrust,
""","""    head: &str,
    offset: Option<u32>,
    trust: tcl_compiler::sccp::FoldTrust,
"""),
("""    use tcl_compiler::naming::qualify;

    let unchanged""","""    use tcl_compiler::naming::{key_tail, qualify};

    let unchanged"""),
("""    unchanged("::")
        && (head.starts_with("::")
            || (unchanged(&command_resolution_namespace_at(
                &analysis.global_scope,
                offset,
            )) && implicit_command_namespace_path_at(&analysis.global_scope, offset)
                .iter()
                .all(|namespace| unchanged(namespace))))
""","""    if !unchanged("::") {
        return false;
    }
    if head.starts_with("::") {
        return true;
    }
    let Some(offset) = offset else {
        let global = qualify("::", head);
        let tail = key_tail(&global);
        return !unit.command_mutations.may_bind_in_some_namespace(tail)
            && !analysis
                .all_procs
                .keys()
                .chain(analysis.destroyed_commands.keys())
                .any(|name| key_tail(name) == tail);
    };
    unchanged(&command_resolution_namespace_at(
        &analysis.global_scope,
        offset,
    )) && implicit_command_namespace_path_at(&analysis.global_scope, offset)
        .iter()
        .all(|namespace| unchanged(namespace))
"""),
])
