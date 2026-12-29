# Shared-utility contracts (Rust workspace)

The low-level logic every crate must share rather than reimplement, and why.
Behaviour drifts between the Rust crates because equivalent low-level
logic (namespace-name splitting, number parsing, unique-prefix option
matching, canonical error texts, backslash decoding, list codec) is
reimplemented locally. The drifts are subtle and user-visible: a naive
`rsplit("::")` mishandles colon *runs* (`namespace tail foo:::` must be
`""`, and `foo:::bar` must dispatch `foo::bar` — tclsh-verified), a
hand-rolled integer parser accepts `--5` or misses the 9.0 `0d`/`_`
forms, and a local prefix matcher resolves `""` against a one-entry
table where `Tcl_GetIndexFromObj` errors.

## Operational context

The Rust workspace splits shared logic by dependency altitude: the
grammar crates (`tcl-lexer`, `tcl-syntax`) at the bottom, the portable
command cores (`tcl-cmd-core`) above them, and the two runtimes
(`rust/tcl-vm`, `runtime/rust`), the compiler, and the LSP server as
consumers. Each utility below has exactly **one** owner; every other
crate calls it, wraps it, or (for `&str`/byte-slice duality) adapts it —
never re-derives it.

## Owners

The machine-checked manifest below is the canonical source-to-owner map. An
owner row names the source files that implement the owner, the public entry
points consumers use, the semantic axis that must be threaded, and the drift
gate (if one exists). `cargo xtask owner-resolution` fails when a listed file,
entry point, or gate moves without this contract being updated.

<!-- owner-resolution-manifest -->
| Surface | Owner source paths | Public entry points | Dialect/release axis | Drift gate |
| --- | --- | --- | --- | --- |
| names / namespaces | `rust/tcl-syntax/src/naming.rs`; `rust/tcl-cmd-core/src/namespace.rs` | `qualifier_segments`; `command_resolution_candidates`; `qualifiers`; `tail`; `exists`; `exists_bytes`; `parent`; `parent_bytes`; `children`; `children_bytes`; `which_request`; `which_command`; `which_command_bytes`; `which_variable`; `variable_fqn`; `variable_fqn_bytes`; `import_pattern`; `origin`; `origin_bytes`; `TclStringHashOrder`; `TclStringHashOrder::statistics` | invariant, except `which_variable`'s alternate (global) candidate, which 9.0 drops; absolute-marker contract from #1493 | `xtask-resolution-drift` |
| runtime command-table identity | `rust/tcl-core-types/src/lib.rs`; `rust/tcl-runtime-api/src/command_identity.rs` | `CommandSlot`; `StaticNamespacePath`; `StaticCommandSlot`; `display_namespace`; `display_command`; `encode_command_slot`; `CommandId`; `NsId`; `OoId` | invariant; written-name parsing remains selected at ingress by the document/runtime dialect | none |
| lists | `rust/tcl-syntax/src/list.rs` | `find_element`; `split_list`; `list_element`; `join_list`; `append_list_element`; `junk_fragment` | invariant | none |
| dicts | `rust/tcl-syntax/src/list.rs`; `rust/tcl-syntax/src/value.rs`; `rust/tcl-cmd-core/src/dict.rs` | `find_element`; `split_list`; `canonical_dict_slots`; `ValueOps::dict_pairs`; `ValueOps::dict_hash_bucket_count`; `ValueOps::new_dict_with_hash_bucket_count`; `worded_parse_error`; `dict::info`; `dict::key_not_known` | invariant | none |
| character units | `rust/tcl-syntax/src/text.rs`; `rust/tcl-dialect/src/version.rs` | `TclText::indexed_units`; `UnitReader::indexed_str`; `UnitReader::class_chars`; `StringCharacterModel` | index, reverse, compiled class and object-glob consumers share the indexed projection; the command class projection preserves Tcl 8.6's low-sixteen-bit classification (#2177) | `xtask-owner-resolution` |
| glob matching | `rust/tcl-syntax/src/glob.rs` | `string_match`; `string_match_bytes`; `string_case_match`; `string_case_match_in`; `utf_case_match_in` | the `_in` forms use the shared character reader with the grammar for the selected glob operation (#2177); the rest are invariant | none |
| namespace exports in force | `rust/tcl-compiler/src/analyser/namespace_exports.rs` | `ExportTimeline`; `ExportEvent`; `ExportSet`; `in_force`; `in_force_surely`; `exports`; `admits`; `names_one_command`; `accepts_pattern`; `pattern_lost_by_rename`; `DocumentOrder`; `LoadOrder`; `Surely`; `document_events`; `exported_at`; `surely_exported_at`; `in_force_surely_at` | `NamespaceExportCmd` / `Tcl_Export` are the same in 8.4.20 to 9.1.0; the timeline is the caller's: document load order (ensemble dispatch, arity checks, same-document LSP tier), the workspace `source` graph (`tcl_lsp_core::source_graph::RunOrder`) | none |
| ensemble dispatch | `rust/tcl-compiler/src/analyser/ensemble_dispatch.rs` | `DispatchTable` | `NsEnsembleImplementationCmd` reads the table at the call in 8.5.19 to 9.1.0; the analyser asks for calls within one document, the workspace index (`tcl_lsp_core::workspace_index`) for the rest | none |
| switch body grammar | `rust/tcl-syntax/src/switch_body.rs` | `tokenise_switch_body`; `parse_braced_pairs` | invariant | none |
| word values (brace / list axes, braced-word recognition) | `rust/tcl-syntax/src/word_rules.rs` | `WordValueRules`; `collapse_braced_word`; `split_list`; `split_list_tolerant`; `split_word_names`; `whole_braced_word` | `LexerGrammar::brace_backslash_newline` and `list_parse` per dialect, carried together because a word-shaped list asks both; brace *balance* is release-invariant, so `whole_braced_word` takes no rules | none |
| numbers | `rust/tcl-syntax/src/number.rs`; `rust/tcl-syntax/src/number/reads.rs`; `rust/tcl-syntax/src/number/print_double.rs`; `rust/tcl-dialect/src/expr_number.rs`; `rust/tcl-dialect/src/grammar.rs` | `parse`; `parse_whole_with`; `NumberRead`; `DoubleClass`; `CIntRead`; `scan_c_long_prefix`; `is_expr_number`; `scan_expr_number`; `scan_nan_payload`; `NumberSyntax`; `format_double`; `format_double_as`; `spell_double`; `spell_wide`; `print_wide`; `double_read_widens_held_int`; `NumberSpelling`; `refused_range_double` | `NumberSyntax` and expression-word grammar per release; `NumberRead` supplies integer widths, double command arguments and `string is double` failure positions, sharing the Tcl 8.4 C floating-point prefix reader between those last two contexts; `NumberSpelling` (double spelling, `tcl_precision`, the 8.4/8.5 `INT64_MIN` string rep) per release, and the runtime release's `INT64_MIN` string rep | `xtask-number-drift` |
| backslash escapes | `rust/tcl-lexer/src/substitution.rs`; `rust/tcl-syntax/src/backslash.rs`; `rust/tcl-dialect/src/grammar.rs` | `backslash_subst`; `backslash_subst_in`; `decode_bytes_in`; `EscapeSyntax` | `LexerGrammar::escapes` per release | none |
| C Tcl UTF-8 character reads | `rust/tcl-syntax/src/utf.rs` | `decode`; `decode_with`; `count_chars`; `compare_chars`; `compare_chars_with`; `NUM_UTF_CHARS_VECTORS`; `UTF_NCMP_VECTORS` | Tcl 9.0 `Tcl_UtfToUniChar` (naked trail bytes `0x80..=0x9F` read as cp1252; cut-short and overlong sequences one character per byte); Tcl 8.6 reads differently and is not emulated | none |
| C Tcl string-rep NULs | `rust/tcl-syntax/src/utf.rs` | `stored_form`; `restore_nuls`; `restored_form` | Tcl 8.4–9.1 store NUL as `C0 80` | `xtask-owner-resolution` |
| boolean words | `rust/tcl-syntax/src/boolean.rs` | `parse_boolean_word`; `truthiness_with` | fixed boolean vocabulary; number axis per release | none |
| quotes / braces / word spans | `rust/tcl-lexer/src/ranges.rs` | `close_quote_offset`; `word_closer_offset`; `word_closer_offset_in`; `word_span_at`; `word_span_in`; `braced_var_name_end` | `${...}` close rule per release (`BracedVarStyle`); tmsh brace mode per dialect | none |
| variable names and array indices | `rust/tcl-lexer/src/ranges.rs`; `rust/tcl-dialect/src/grammar.rs` | `bare_var_name_end`; `scan_array_index_observed`; `var_ref_extent`; `whole_var_ref`; `VarRefExtent`; `VarRefFault`; `ArrayIndexSyntax`; `VarSyntax` | `LexerGrammar::var_syntax` (8.4 low-byte names, Jim high bytes and nesting index), `array_index` (9.x source mask) and `braced_var` per release | none |
| array element keys | `rust/tcl-syntax/src/naming.rs` | `ElementKey`; `element_key`; `source_element_key`; `split_element_ref` | written names distinguish literal and substituted keys; local proofs restrict computed arrays to ASCII barewords | `xtask-owner-resolution` |
| array default option | `rust/tcl-cmd-core/src/array.rs` | `array::default_option` | Tcl 9.0 adds `array default`. Both runtimes use Tcl's option order and unique-prefix lookup. | none |
| array search and statistics | `rust/tcl-cmd-core/src/array/search.rs`; `rust/tcl-cmd-core/src/namespace.rs`; `rust/tcl-syntax/src/number.rs` | `ArrayState`; `ArraySearchStore`; `TclStringHashOrder`; `scan_c_unsigned_decimal_prefix` | Tcl 8.x checks the written array name and numeric ID. Tcl 9 checks the exact active handle on the resolved cell first. Both runtimes attach search state to the array selected by `ArrayTarget`. | none |
| word substitution components | `rust/tcl-lexer/src/word_parts.rs` | `decompose`; `decompose_spanned`; `scan_var_ref`; `command_subst_close`; `quoted_word_close`; `SubstFlags`; `WordPart`; `SpannedPart`; `WordBody`; `VarRef`; `RawVarRef`; `MISSING_QUOTE`; `MISSING_CLOSE_BRACKET`; `MISSING_CLOSE_BRACE`; `MISSING_PAREN`; `EXTRA_AFTER_CLOSE_BRACE` | `LexerConfig` per emulated release (`${...}` close rule, array-index source mask, escape grammar); compiled-word vs source-word `$` spelling | none |
| indices | `rust/tcl-cmd-core/src/index.rs` | `read_with`, `read_under`, `encode`; `drill`; `check_index_path`; `bad_index_under`; `read_c_int`; `reads_as_c_int`; `reads_as_wide` | grammar- or release-parameterised, inheriting the number axis and reading each integer in the release's range, as `read_c_int` reads a C `int` argument (`Tcl_GetIntFromObj`) with the release's refusals, `reads_as_c_int` answers whether the release's `Tcl_GetIntFromObj` accepts a word (8.4 and 8.5 also take an unsigned-long magnitude up to `UINT_MAX`), and `reads_as_wide` whether its `Tcl_GetWideIntFromObj` does (an unsigned wide before 9.0, a signed wide from 9.0); a literal word compiled (8.6's `TclIndexEncode`) or read as its command runs | none |
| `uplevel`/`upvar` levels | `rust/tcl-cmd-core/src/frame.rs` | `frame::frame_level`; `frame::bad_level`; `frame::FrameLevel`; `frame::BadLevel` | invariant; each integer read is the engine's own (`ValueOps::as_c_int`/`as_int`) | none |
| path names | `rust/tcl-cmd-core/src/path.rs`; `rust/tcl-cmd-core/src/path/canonical.rs`; `rust/tcl-platform/src/lib.rs` | `PathReading`; `PathType`; `path_type`; `split`; `join`; `dirname`; `tail`; `extension`; `rootname`; `home_user`; `home_directory`; `tilde_expand`; `translate`; `normalize`; `part_name`; `Env::user_home` | per release (`PathReading`): a leading `//host` and the zipfs volume are roots from 9.0, a `~user` is a home directory before it, and `join` hands back a name already in its final form from 8.5 (8.5 alone keeping a leading `//`); a home from the host's `Env` | none |
| binary field grammar | `rust/tcl-cmd-core/src/binary.rs` | `specifiers`; `Specifier`; `is_specifier`; `signedness_available`; `specifier_min_version` | field letters per release (`t n m r R q Q` are 8.5+); the TIP 275 unsigned suffix (`u` only, after any field letter) per resolved release | none |
| option words / subcommands | `rust/tcl-cmd-core/src/prefix.rs`; `rust/tcl-cmd-core/src/ensemble.rs`; `rust/tcl-registry/src/hover.rs`; `rust/tcl-registry/src/spec.rs` | `OptionTable`; `OptionSpec`; `SubCommand`; `first_positional_index`; `ensemble::EnsembleToken`; `ensemble::InvocationLayout`; `ensemble::invocation_layout`; `ensemble::UNKNOWN_DELETED_MESSAGE`; `ensemble::UNKNOWN_DELETED_ERROR_CODE`; `ensemble::CREATE_OPTIONS`; `ensemble::CONFIG_OPTIONS`; `ensemble::create_options`; `ensemble::config_options`; `ensemble::SUBCOMMANDS`; `ensemble::resolve_subcommand`; `ensemble::subcommand_choices`; `ensemble::unknown_subcommand_message`; `ensemble::validate_map_targets` | option surface per release/dialect; ensemble token lifecycle and invocation layout invariant | `xtask-option-registry-drift` |
| runtime command availability | `rust/tcl-registry/src/model/runtime_context.rs` | `execution_surface_point`; `subcommand_gate_profile`; `ReleaseSubcommandCache::available` | the interpreter selects one Tcl release and keeps its other profile families and package floors; each engine supplies its dispatch table in command-form order | `xtask-owner-resolution` |
| trace argument decoding | `rust/tcl-cmd-core/src/trace.rs` | `TraceKind`; `resolve_option`; `resolve_type`; `parse_ops`; `parse_legacy_variable_ops`; `legacy_ops_letters`; `callback_op_word` | option surface per release (the 8.x-only `variable`/`vdelete`/`vinfo` forms) | none |
| classic integer operators | `rust/tcl-syntax/src/number_tower.rs` | `classic_int_arith` | both engines use the same Tcl 8.4 wide wrapping, floor division and shift rules | `xtask-owner-resolution` |
| sort numeric parsing | `rust/tcl-cmd-core/src/sort.rs`; `rust/tcl-syntax/src/number/reads.rs` | `parse_wide`; `parse_real`; `NumberRead::command_double` | sort and search share the crate-local `real_key` adapter, which uses the engine value seam and the release's command double reader | none |
| command errors | `rust/tcl-cmd-core/src/error.rs` | `CmdError`; `wrong_args`; `bad_choice`; `with_error_details`; `variable`; `variable_bytes`; `interp_not_found`; `VarOp`; `VarMiss`; `VarLookup` | message invariant; each runtime gates the error code by release (`TclVersion::release_error_code`) | none |
| variable cell misses | `rust/tcl-cmd-core/src/var.rs` | `classify_miss`; `VarShape` | a resolved variable's shape and element binding determine the miss; the runtime preserves the selected binding across callbacks | `xtask-owner-resolution` |
| channel output configuration / encoding | `rust/tcl-platform/src/lib.rs`; `rust/tcl-cmd-core/src/channel.rs`; `rust/tcl-registry/src/commands/tcl/fconfigure_.rs` | `SystemEncoding`; `Host::system_encoding`; `ChannelConfig`; `StandardChannelConfigs`; `OpenAccess`; `resolve_open_access_mode`; `ChannelDirection`; `ChannelEncoding`; `decode_source_text`; `EncodingProfile`; `resolve_profile`; `OutputTranslation`; `resolve_fconfigure_option`; `config_list`; `config_value`; `set_config_value`; `encode_output`; `encode_output_bytes`; `EncodedOutput`; `EILSEQ_ERROR_CODE` | system encoding per host locale and interpreter tree; option availability per dialect profile; open-access validation and profile/binary defaults per Tcl release; the encodings a channel or `source -encoding` accepts per release; mutable direction-specific state per channel, including the output shift state that `finish_output` ends on close and on a change of encoding | none |
| `encoding convertfrom` / `convertto` / `names` | `rust/tcl-cmd-core/src/encoding.rs`; `rust/tcl-cmd-core/src/encoding/table.rs`; `rust/tcl-cmd-core/src/encoding/table_index.rs` | `parse_convert_args`; `ConvertArgs`; `Direction`; `Encoding`; `TableEncoding`; `names`; `resolve_encoding`; `convert_from`; `convert_to`; `convert_text_from`; `convert_text_to`; `Converted`; `ConversionFailure`; `text_bytes`; `ByteConversionError` | argument grammar, default profile, UTF-8 reader and stray-byte mapping per Tcl release; the single-byte table catalogue per release era (8.4/8.5, 8.6, 9.0/9.1), vendored unmodified from the pinned C sources under `rust/tcl-cmd-core/vendor/tcl_encoding/`, with `table_index.rs` generated from them and checked by `make xtask-tcl-encoding-tables`; exact, case-sensitive names; conversion profile per call; byte-string policy per release | none |
| character classes and case conversion | `rust/tcl-core-types/src/characters.rs`; `rust/tcl-dialect/src/version.rs`; `rust/tcl-syntax/src/backslash.rs` | `Characters`; `CharacterClass`; `TclVersion::characters`; `runtime_characters` | each release's own `tclUniData.c` table, generated by `scripts/codegen/vendor_tcl_unicode.py` and checked by `make xtask-tcl-encoding-tables`; `string is`, `string wordend`, `scan`, the glob and comparison folds, `string toupper` and the regular expression engine all read it | none |
| `binary encode` / `binary decode` | `rust/tcl-cmd-core/src/binary.rs` | `encode`; `decode`; `FormatArg`; `DecodeError` | option checks and messages per release; an adapter says which values hold bytes and makes the byte array | none |
| Unicode normalization and grapheme clusters | `rust/tcl-cmd-core/src/unicode.rs` | `normalise`; `grapheme`; `step`; `GraphemeCall` | Tcl 9.1 command surface with Unicode 18 data; the cursor indexes Tcl characters while `index`, `offset`, and `range` accept cluster indices | none |
| Tcl completion options / structured error stacks | `rust/tcl-runtime-api/src/completion_options.rs`; `rust/tcl-runtime-api/src/error_stack.rs` | `completion_options::plan`; `completion_options::retained_array_read_options`; `completion_options::ControlOptionPolicy`; `completion_options::ErrorOptions`; `completion_options::OptionValue`; `error_stack::ErrorStack`; `error_stack::validate_error_stack`; `error_stack::ErrorStackValueError` | standard option overlay follows completion code/level; control commands independently select inherited/fresh body options and forwarded/settled success options; TIP 348 `-errorstack` is available from Tcl 8.6; shifted contexts use the concrete runtime's frame count | none |
| trace-aware array enumeration | `rust/tcl-runtime-api/src/lib.rs`; `rust/tcl-cmd-core/src/array.rs`; `rust/tcl-syntax/src/value.rs` | `ArrayTarget`; `ArrayElementRead`; `ArrayReadMiss`; `ArrayReadFailure`; `ArrayInvalidation`; `VarStore::array_target`; `VarStore::array_read_elem_at`; `ValueOps::pin_value`; `ValueOps::unpin_value`; `array::dispatch_at` | Tcl variable-cell identity and array-before-element trace ordering; linked-element recovery/reporting follows the selected release | none |
| expression grammar / evaluation | `rust/tcl-syntax/src/expr/parser.rs`; `rust/tcl-syntax/src/expr/eval.rs`; `rust/tcl-registry/src/expr_surface.rs` | `parse_expr`; `eval`; `RuntimeExprSurface`; `validate_operators`; `operator_admitted` | `RuntimeExprSurface` per release; the const-folder asks `validate_operators` before it evaluates | none |
| expr math functions and the `rand` generator | `rust/tcl-syntax/src/expr/mathfunc.rs`; `rust/tcl-syntax/src/expr/rand.rs` | `NumValue`; `dispatch`; `dispatch_under`; `dispatch_with_backend_int_width`; `try_dispatch_with_backend_int_width`; `IntWidth`; `MathFuncError`; `MathFuncSince`; `spec`; `all`; `added_in`; `seed_from_wide`; `next_draw`; `seed_and_draw` | `MathFuncSince` per release for the function surface and `IntWidth` for `int()`'s width; `NumberSyntax` for Jim's integer `pow`; the Park-Miller generator is release-invariant | none |
| command / word segmentation | `rust/tcl-lexer/src/script.rs`; `rust/tcl-compiler/src/segmenter.rs`; `rust/tcl-compiler/src/parsing/syntax/build.rs`; `rust/tcl-compiler/src/parsing/syntax/segment.rs` | `group_commands`; `CommandSpan`; `WordSpan`; `WordKind`; `SegmentedCommand`; `segment_commands` | `LexerConfig` per document dialect | `xtask-segmentation-drift` |
| nested command-substitution words | `rust/tcl-compiler/src/word_subst.rs` | `nested_command_words`; `NestedWordsDecline`; `lifted_calls`; `lifted_exprs`; `LiftedCall` | `LexerConfig` per document dialect, inherited from the segmentation owner it runs | none |
| parse-error cut and frame endpoint | `rust/tcl-lexer/src/parse_cut.rs`; `rust/tcl-lexer/src/word_parts.rs` | `first_parse_cut`; `first_parse_cut_in`; `ParseCut`; `ParseFault::frame_end`; `EXTRA_AFTER_CLOSE_QUOTE` | `LexerConfig` per emulated release, inherited from the segmentation and word-component owners it walks | `xtask-segmentation-drift` |
| script completeness | `rust/tcl-lexer/src/completeness.rs` | `script_is_complete_in`; `script_is_complete`; `stdin_chunk_ends` | a port of `Tcl_CommandComplete` over the `LexerConfig` grammar axes; `script_is_complete` is the Tcl 9 default for callers with no release. Pinned to `tclsh` 8.4–9.1 by the `info_complete` and `stdin_split` fixtures | none |
| reparse windows | `rust/tcl-lexer/src/structural_index.rs` | `command_boundaries`; `reparse_window`; `BracketIndex`; `BraceIndex`; `ExprParenIndex`; `ParenBalance` | dialect-blind by construction: one byte scan of stock 8.6/9.x brace, quote, `${…}`-nesting, comment and terminator structure, so an editor keystroke costs no tokenise. The two grammar axes that really do move a command boundary — the F5 `BraceLineContinuation::Continues` next-line-`{` rule and the 8.x `BracedVarStyle::FirstClose` name rule — are pinned as measured divergences by `differential_boundaries`, never silently absorbed | `xtask-segmentation-drift` |
| iRules execution boundaries and placement | `rust/tcl-syntax/src/event_handler.rs`; `rust/tcl-registry/src/events.rs`; `rust/tcl-registry/src/registry.rs`; `rust/tcl-irules/src/when_block.rs`; `rust/tcl-irules/src/executable.rs` | `event_handlers`; `event_handlers_with_head_predicate`; `script_commands`; `top_level_when_handlers_with_registry_and_head_resolver`; `IrulesDeclarationArguments`; `IrulesExecutionContext`; `IrulesCommandPlacement`; `IrulesTopLevelDeclaration`; `IrulesTopLevelEffect`; `CommandRegistry::irules_command_placement`; `CommandRegistry::irules_event_declaration`; `CommandRegistry::irules_top_level_declaration`; `CommandRegistry::irules_top_level_declaration_shape`; `CommandRegistry::irules_top_level_effect`; `when_blocks`; `irules_executable_commands` | caller-supplied `LexerConfig`; offset-keyed resolved command identity; exact single-braced declaration body; declaration-only top level; known-event roots; call-reachable procedure bodies; stateful priority (`0..=1000`, default 500) | `xtask-gen-ai-diagnostics` |
| text similarity | `rust/tcl-compiler/src/text.rs` | `edit_distance`; `rank_suggestions`; `rank_containment_suggestions` | invariant | none |
| per-command knowledge | `rust/tcl-registry/src/spec.rs`; `rust/tcl-registry/src/hooks.rs`; `rust/tcl-registry/src/registry.rs` | `CommandSpec`; `SubCommand`; `CommandRegistry` | per release/dialect | `xtask-command-backing` |
| constant evaluation and value transfers | `rust/tcl-registry/src/value_transfer/mod.rs`; `rust/tcl-registry/src/value_transfer/declaration.rs`; `rust/tcl-registry/src/value_transfer/route.rs`; `rust/tcl-registry/src/value_transfer/const_ops.rs`; `rust/tcl-registry/src/value_transfer/cell_write.rs`; `rust/tcl-registry/src/value_transfer/keyed_update.rs`; `rust/tcl-compiler/src/value_transfer.rs` | `CommandSemantics`; `SemanticsDeclaration`; `resolve_semantics`; `ResolvedSemantics`; `EvalRoute`; `NativeEvalId`; `ConstOps`; `CellWriteSemantics`; `KeyedUpdateSemantics`; `AnalysisContextKey` | the resolved invocation's binding, selected form, and target profile, carried in one analysis context; a route declares the release axes it needs | `xtask-value-transfers` |
| command vocabulary outside the registry | `rust/tcl-registry/src/registry.rs`; `rust/tcl-registry/src/clause_grammar.rs`; `rust/tcl-registry/src/definer.rs`; `rust/tcl-registry/src/special_vars.rs` | `CommandRegistry`; `clause_keywords`; `DefinitionBodyGrammar`; `SPECIAL_VARS` | per dialect surface: the vocabulary is every word the registry declares across every loadable dialect and the shipped `.tclspec` packs | `xtask-registry-axes` |
| dialect / release facts | `rust/tcl-dialect/src/profile.rs`; `rust/tcl-dialect/src/grammar.rs`; `rust/tcl-dialect/src/version.rs`; `rust/tcl-dialect/data/reference-toolchains.tsv` | `DialectProfile`; `LexerGrammar`; `TclVersion`; `TclVersion::patchlevel`; `TclVersion::reference_source_tag`; `TclVersion::has_error_stack`; `find` | the resolved dialect/release axis plus exact pinned reference patchlevel/source tag | `xtask-editor-extensions` |
| C Tcl conformance oracles | `rust/tcl-test-support/src/lib.rs` | `reference_patchlevel`; `reference_source_tag`; `locate_tclsh`; `available_tclshs`; `witness_tclsh`; `REQUIRE_TCLSH`; `run_script`; `locate_source_tree`; `Tclsh`; `TclSourceTree`; `ScriptOutcome` | exact interpreter/source agreement and provenance for the selected release line; an output witness's missing release fails where `TCL_LSP_REQUIRE_TCLSH` requires it and is reported otherwise | none |
| interpreter platform bootstrap | `rust/tcl-platform/src/lib.rs` | `bootstrap::Values`; `bootstrap::Snapshot`; `bootstrap::snapshot`; `bootstrap::entries`; `bootstrap::HOST_ARRAYS`; `bootstrap::HOST_PATH_GLOBALS`; `bootstrap::safe_scrub_keys`; `bootstrap::SHARED_LIBRARY_EXTENSION` | key, selected-host snapshot, rebootstrap-clear, safe-scrub, and canonical Unix shared-library suffix invariant; runtime identity supplied per engine | none |
| shared plain types | `rust/tcl-core-types/src/lib.rs`; `rust/tcl-core-types/src/diag_code.rs` | `OoId`; `DiagCode` | interpreter-local OO identity and diagnostic codes are invariant across dialects | `xtask-diag-tables` |
| diagnostic suppression directives | `rust/tcl-compiler/src/analyser/utils.rs` | `parse_file_suppression`; `parse_noqa_marker`; `parse_noqa_line_suppressions_for_dialect`; `apply_preceding_noqa`; `line_suppressed`; `FILE_SUPPRESS_KEY` | directive shapes are release-invariant; the noqa pre-scan segments under the document dialect's `LexerConfig` | none |
| SslicTcl declaration model | `rust/tcl-sslictcl/src/model.rs` | `SslicModel`; `TlsFacts`; `Policy` | vocabulary version (`dsl::SUPPORTED_VOCABULARY`); no Tcl release axis — the document is never evaluated | none |
| SslicTcl document loading | `rust/tcl-sslictcl/src/dsl.rs`; `rust/tcl-sslictcl/src/vocabulary.rs` | `load_with_diagnostics`; `DslDiagnostic`; `DECLARATIONS` | vocabulary version; open/closed block rule per declaration | none |
| SslicTcl finding identity | `rust/tcl-sslictcl/src/policy.rs` | `evaluate_policy`; `PolicyFinding` | invariant `(check id, endpoint)` identity; the `grade` id is reserved | none |
| SslicTcl embedded source data | `rust/tcl-sslictcl/src/trust.rs` | `embedded_dataset` | pinned upstream revisions, recorded with hashes and licences in `data/provenance.json` | `xtask-sslictcl-data` |
| SslicTcl declaration surface | `rust/tcl-registry/src/commands/sslictcl/mod.rs`; `rust/tcl-registry/src/definer.rs` | `sslictcl_command_specs`; `SSLICTCL_GRAMMARS` | the `sslictcl` authoring surface (`SpecSurface::SSLICTCL`); Tcl 9.0 core underneath | none |
| SslicTcl editor projection | `rust/tcl-lsp-core/src/sslictcl_diagnostics.rs`; `rust/tcl-lsp-core/src/declaration_outline.rs` | `applies_to`; `diagnostics`; `SUPERSEDED_ANALYSER_CODES`; `is_declaration_document`; `declarations` | resolved authoring surface (the `sslictcl` package) per document | none |
| diagnostic policy | `rust/tcl-lsp-core/src/diagnostic_policy.rs`; `rust/tcl-lsp-core/src/diagnostic_report.rs`; `rust/tcl-lsp-core/src/config_ini.rs` | `apply`; `Policy`; `PolicyBuilder`; `Report`; `Finding`; `Directives`; `dialect_overlaps`; `document_report`; `standalone_findings`; `optimise_under_policy`; `settings_from_ini`; `merge_settings`; `global_layer`; `project_layer_for` | the dialect's overlap table; the document's configuration layers, resolved per code; the step order is release-invariant | none |
| event scheduling | `rust/tcl-cmd-core/src/event.rs` | `EventQueue`; `Deadline`; `timer` | `after` in all runtime releases, `timer` in Tcl 9.1; the host supplies the wall clock | none |
<!-- end-owner-resolution-manifest -->

### Compiler evaluated substitutions

The compiler's crate-internal `ir_helpers::EvaluatedCommandSubstitutions`
combines the lexical owners above with registry expression roles. Its
`all_commands` view is one evaluation-ordered stream across ordinary and
in-frame expression commands: nested invocations precede their enclosing
command and later sibling words. Binding-transition and scalar-barrier
consumers share this stream; call-graph consumers retain the separate ordinary
inventory. The compiler library's
`complete_substitution_inventory_preserves_expression_sibling_order` regression
checks both ordering and classification, and `compiler_analysis_residual` checks
the resulting scalar proof against the Tcl rename/eval witnesses.
`command_binding::ModuleCommandBindings::resolved_embedded_head` supplies the
shared registry target and prepended arguments for this expression descent in
both CFG projection and binding replay, including aliases to expression commands.
The inventory walker accepts an invocation observer alongside this resolver;
discovery and replay advance together so an earlier substitution can introduce
the alias whose expression words a later sibling evaluates.

### `tcl-dialect` + `tcl-test-support` — C Tcl reference toolchains

- The `tcl-dialect/data/reference-toolchains.tsv` manifest is the
  language-neutral owner for the five pinned C Tcl patchlevels and their
  upstream Tcl/Tk source tags. `tcl-dialect` generates `TclVersion`'s release
  facts from it at build time; `tcl-test-support` reuses those APIs for oracle
  provenance, while the POSIX shell adapter under `scripts/dev` supplies the
  same rows to ensure-test-deps, the source-fetch skill, and remote-session
  bootstrap. `tcl-pkg` reads the same pins for the source-build layers of a
  generated Dockerfile, so a pin bump reaches user-facing output and not only
  test oracles and dev-host bootstrap.
- Default/PATH oracle resolution requires the exact pinned patchlevel and
  records the interpreter's reported value as provenance. An explicitly
  paired source-tree interpreter may name another patchlevel on the same
  release line, but its binary and `generic/tcl.h` must agree exactly.
- The output witnesses — the programs the value-transfer tests run before and
  after `tcl opt`, in `tcl-compiler`'s `value_transfer_witnesses.rs`,
  `tcl-registry`'s `differential_fold.rs` and `tcl-cli`'s
  `value_transfers_cli_*.rs` — find each release's interpreter through one
  helper, `witness_tclsh`, over `locate_tclsh`. A release it does not find
  fails the test when `TCL_LSP_REQUIRE_TCLSH` names it (a comma-separated
  list, `9.0` or `8.6,9.0`, or any value naming none for every release), and
  is otherwise reported as skipped on standard error, past the test harness's
  capture, so a run that compared under fewer releases says so. CI's test job
  requires the 9.0 interpreter it installs.
- `ParsedVersion::parse` owns package-version grammar. The versionless public
  helpers (`validate_version`, `validate_requirement`, `compare_versions`,
  `version_satisfies`, and provider selection) use the strict Tcl 8 grammar
  and are for static, release-agnostic consumers. Runtime package commands
  must pass their pinned `TclVersion` through the corresponding `*_for` API:
  Tcl 9 accepts a `+` suffix and compares the numeric version prefix while Tcl
  8 rejects it. Exact
  package requests use the explicit exact-match/selection helpers rather than
  reconstructing a `version-version` range, because a Tcl 9 suffix may itself
  contain a dash. Checked validation remains the command boundary; comparison
  and provider selection apply the same release policy at lookup time, even
  after an interpreter profile is re-pinned.
- The check-tcl-reference-toolchains Make target runs the hermetic
  stale-interpreter regression (including `/bin/sh` adapter execution) and the
  Rust all-axis release-fact test.

### `tcl-platform` — predefined platform surface

- `bootstrap::entries` is the one schema for the predefined
  `tcl_platform` array in both interpreters. Constants live in the schema;
  machine, user, operating-system version, engine identity, and backend facts
  enter through `bootstrap::Values`. `bootstrap::snapshot` captures those
  values together with the selected host's environment and Tcl library path,
  so neither engine may read the process host behind an embedder's selected
  `Host`.
- `bootstrap::HOST_ARRAYS` and `bootstrap::HOST_PATH_GLOBALS` define the whole
  stale surface an engine clears before installing a replacement snapshot.
  `Interp::with_host` avoids a native-host bootstrap entirely; both engines'
  `set_host` paths replace this surface, and normal children inherit their
  parent's host before their first bootstrap.
- `bootstrap::safe_scrub_keys` is derived from those same entries. It follows
  Tcl 9's `Tcl_MakeSafe` distinction: identity-bearing `os`, `osVersion`,
  `machine`, and `user` are removed; portable facts, including `threaded`,
  remain. The project-specific runtime/WASM/WASI/eBPF facts are also removed.
- `bootstrap::SHARED_LIBRARY_EXTENSION` is the one suffix exposed by both
  engines' `info sharedlibextension` implementations. It belongs beside the
  canonical Unix `tcl_platform(platform)` fact rather than in either engine's
  command adapter; real `init.tcl` package-index discovery reads it while
  rejecting Windows-only packages.

  Consumers: `tcl-vm::Vm::rebootstrap_host_globals` and
  `tcl_runtime::Interp::rebootstrap_host_globals` install the snapshot;
  each engine's `make_safe` consumes the derived scrub iterator. A fresh
  tree-walk `Interp`, its normal children, and bytecode-VM children all install
  the surface before any `init.tcl` work.

### `tcl-runtime-api` — completion metadata

- `completion_options::plan` owns the standard Tcl return-options overlay.
  Engines supply their concrete values and live error metadata; the owner
  preserves carried custom and explicit return options, replaces `-code` and
  `-level` with their settled values, and release-gates only the synthesis of
  TIP 348 `-errorstack`. A carried option named `-errorstack` remains an
  ordinary custom pair on Tcl 8.4/8.5 and must not be deleted or validated as
  TIP 348 metadata there.
- `completion_options::retained_array_read_options` owns the carried metadata
  for a candidate read that `array get` skips. Both runtime adapters materialise
  the typed `ArrayReadMiss` into their value model and pass the pairs through
  `plan`; neither assembles a private return-options dictionary.
- `completion_options::ControlOptionPolicy` owns control-command boundaries as
  two independent axes: whether a nested body activation begins with inherited
  or fresh options, and whether the successful owner forwards that body's
  options or settles an ordinary option set. Both runtime engines consume this
  vocabulary; bytecode carries the activation scope as instruction metadata
  instead of recognising command names in the executor. Alias trampolines use
  the same fresh/forwarded policy, including when they cross interpreters, so
  target-produced options cross the wrapper but caller options do not leak in.
- `error_stack::ErrorStack` owns TIP 348's flat tag/value shape, lazy reset,
  explicit-stack adoption, and procedure-boundary `CALL` rule. The native VM
  and portable runtime render their own value types but do not reproduce that
  lifecycle. `TclVersion::has_error_stack` is the release fact: Tcl 8.6 and
  later expose it; older and vendor profiles inherit their selected runtime.

### `tcl-runtime-api` + `tcl-cmd-core` — trace-aware array enumeration

- `ArrayTarget` is the variable cell located before an array-operation trace.
  `array::dispatch_at` snapshots candidate keys from that cell, then asks
  `VarStore::array_read_elem_at` to perform each live, trace-aware read. This is
  the one boundary at which a runtime may combine its stable cell identity,
  frame/namespace lookup, alias movement, and trace engine.
- The runtime fires the containing-array and element read traces in Tcl order,
  resolving the element group only after the containing-array callbacks have
  completed. It then reports `Value`, `Missing(ArrayReadMiss)`,
  `TraceError(ArrayReadFailure)`, or `ArrayInvalidated`. A callback error wins
  when that callback also invalidated the base; otherwise the shared command
  owner skips a missing candidate and chronologically merges miss metadata.
- `ArrayElementRead` returns its `Value` variant transiently owned across the
  runtime boundary.
  Pointer-backed runtimes call `ValueOps::pin_value` before releasing the
  selected cell; the shared owner calls `unpin_value` after `new_list` has
  retained every element, and on every earlier hard-error exit. Owning value
  models implement those hooks as no-ops.
- The cell/ordering rules apply across the runtime releases. The callback name
  recovered through a scalar-looking alias to an array element does not:
  engines continue to gate that spelling through their selected Tcl release.

### `tcl-syntax` — the parse grammars and value seam

- `text` and `value` own the lossless Tcl string view used by both runtimes.
  `TclText` keeps a shared UTF-8 allocation for ordinary values and admits
  isolated surrogates in its byte form. `ValueOps::as_text`,
  `as_character_text`, and `new_text` carry that form between commands and
  value implementations. `to_unicode` is the explicit projection for
  APIs that require Rust text. Release-specific indexed units still come
  from `tcl_dialect::StringCharacterModel`.
- `list` — the Tcl list codec. `find_element` is the single grammar
  primitive every splitter layers over (`split_list`,
  `split_list_raw`, `split_value_list`, and the lenient pair), and the **dict** string-rep
  scan in the WASM runtime walks it too — `SetDictFromAny` uses the
  same `FindElement` grammar and differs only in the noun it prints,
  which it composes from `junk_fragment`. On the join side,
  `append_list_element` is the byte entry point
  (`TclScanElement` + `TclConvertElement`); `list_element` and
  `join_list` are its `&str` facades, and the WASM runtime's list and
  dict string-rep generation binds it directly rather than carrying a
  second port (#1439).
- `number` — the `TclParseNumber` port (9.0-first: `0d` radix prefix,
  `_` digit separators, bare leading `0` is decimal), with
  `parse`/`parse_whole`/`parse_whole_with` (`ParseFlags` mirrors
  `TCL_PARSE_INTEGER_ONLY` etc.), `scan_c_long_prefix` (C's
  `strtol(s, &stop, 0)` prefix reading, 8.4's `string is` `-failindex`),
  `is_expr_number` (which delegates its boundary question below), `format_double` (`Tcl_PrintDouble` from 8.5,
  C Tcl's power-of-two misprint included) and `format_double_as` (8.4's and
  Jim's `%.12g` too), `refused_range_double` (8.4's double read, which
  refuses a spelling `strtod` reads only with `ERANGE`), and
  `spell_double` / `spell_wide`, the predicates a
  folder asks before writing a computed number as source text: the release's
  spelling only when it reads back as the value, under a
  `tcl_dialect::NumberSpelling`; and `print_wide`, the integer string rep
  both engines' updaters write under the runtime release (8.4 and 8.5 spell
  `INT64_MIN` `-8`), and `double_read_widens_held_int`, whether both
  engines' double reads widen a held integer (8.4 parses its spelling).
- `glob` — `string match` globbing (`string_match`,
  `string_case_match`). `string_case_match_in` reads a release's
  `StringCharacterModel` units, as `string match` does where its operands
  are strings; `utf_case_match_in` reads them as `Tcl_StringCaseMatch`
  does for other operands and for the glob filters (`lsearch`, `switch`,
  `dict`, `array`): bytes on 8.4 and 8.5, scalars from 8.6.
- `switch_body` — the one `switch` pattern/body-pair tokeniser (brace
  levels, comment rule, `-`-fallthrough), shared by the analyser,
  formatter, minifier, and semantic tokens.
- `naming` — `::`-qualified-name parsing and command resolution:
  `qualifier_segments` / `qualifier_segments_owned` (a colon **run** is
  one separator, mirroring `TclGetNamespaceForQualName`),
  `ends_with_separator`, `is_qualified`, `normalise_qualified_name`,
  `qualify`, `command_resolution_candidates` / `resolve_command_with`
  (the `Tcl_FindCommand` order, conformance-pinned), and the variable
  helpers (`normalise_var_name`, `split_array_name`,
  `split_element_ref` / `split_element_ref_bytes`, …).
  `split_element_ref` is `TclObjLookupVarEx`'s rule over an already
  **resolved** name (no `$` / `${...}` sigil stripping): array element
  iff longer than one byte, ends in `)`, and contains a `(`. The `(`
  may sit at offset 0, so a zero-length array name is legal — `set (x) 5`
  writes element `x` of the array named `""`. Both runtimes' element
  splitters bind it (#1458).

  For a variable-name word before substitution, `source_element_key`
  distinguishes literal and computed keys under a nonempty literal
  array prefix. `element_key` restricts computed keys to bareword
  arrays for conservative local proofs. Read and write projections
  use the wider source form when they can observe qualified arrays.

  Consumers: `tcl-vm` (`interp::elem_ref`, `command::looks_like_element`,
  `command::parent_namespace_of`, `exec`'s `ARRAY_MAKE_STK` guard),
  `tcl-compiler` (`codegen::values::split_array_ref` / `is_array_ref`, the
  facade the whole codegen layer calls, and
  `analyser::diagnostics::var_command`'s array-element harvest), and — inside
  the owner's own file — `split_array_name_for_style` and
  `split_array_name_braced_for_style`. The last four re-derived the split
  rather than calling it until #1606; none could diverge on any input
  (`ends_with(')') && contains('(')` cannot be satisfied by a one-byte name),
  which is exactly why the drift went unnoticed. `cargo xtask
  owner-resolution` validates the manifest, not call graphs, so it cannot
  catch a listed consumer that never calls its owner.

  Deliberately **not** a consumer: `tcl-compiler`'s
  `sccp::array_element_base` is a narrower fold-safety predicate (documented
  at the site) that excludes the zero-length array name this owner admits.
- `utf` — how C Tcl 9.0's `Tcl_UtfToUniChar` reads bytes as characters,
  malformed ones included: a naked trail byte `0x80`–`0x9F` is its cp1252
  character, `C0 80` is a NUL, and a cut-short or overlong sequence is one
  character per byte. `Tcl_NumUtfChars` and `Tcl_UtfNcmp` are that decoder
  counted and compared, and both hosts of the C API bind it: the C shim
  (`tcl-cshim`'s `ffi.rs`) and the WASM runtime (`capi.rs`). The decoder asks for
  bytes through a closure so a raw-pointer caller reads only what C would. The
  vector tables `NUM_UTF_CHARS_VECTORS` and `UTF_NCMP_VECTORS` were taken from a
  program linked with libtcl 9.0.4 and every host is held to them; they cannot
  ride the shared `pkga` script vectors, because a script's string is
  well-formed UTF-8 and cannot carry a malformed byte (#2355).
  The C shim and the WASM runtime also use `utf` to write and restore the
  `C0 80` spelling used for NUL in C Tcl string reps. The owning object adds
  the C-string terminator after encoding the value.
- `boolean` — `Tcl_GetBoolean` word recognition (unique prefixes of
  `true`/`yes`/`on`/`false`/`no`/`off`). Its prefix rule is *not* the
  option-table matcher below — boolean words have a fixed six-word
  vocabulary with cross-set ambiguity (`o`), so it stays here.
- `value` — the `ValueOps` seam the shared command cores read values
  through. `ValueOps::as_int` is `Tcl_GetWideIntFromObj` and
  `ValueOps::as_c_int` is `Tcl_GetIntFromObj`, whose `INT_MIN..=UINT_MAX`
  truncation is `narrow_to_c_int`; a runtime overrides both with its own
  typed read (`runtime/rust`'s `typed_value`, the VM's `Value::as_int` /
  `Value::as_c_int`). `ValueError::error_code` is the `-errorcode` beside
  each failure's message (`TCL VALUE NUMBER`, `ARITH IOVERFLOW`), which
  `CmdError`'s conversion carries.
- `expr` — the expression AST, parser, evaluator seam, and walk
  (`ExprOps`, `mathfunc`). The math-function table is one dispatch over
  `NumValue<B>` for both engines and the const-folder, with the two release
  axes (`MathFuncSince`, `IntWidth`) and the typed refusals (`MathFuncError`)
  owned here rather than re-derived per engine.
  `quoted_string_body` is the one rule for which `ExprNode::String` operands
  substitute: the variant keeps both spellings with their delimiters, and
  only `"…"` substitutes. The walk hands `ExprOps::string` that answer, so
  the VM substitutes only a quoted operand and the const-folder declines one
  it cannot substitute. A braced operand is not quite raw: its
  backslash-newlines fold even inside braces, so the engines pass it through
  `backslash::collapse_brace_continuations`, and the const-folder, which
  does not know whether the dialect folds (Jim keeps the bytes), declines one
  that carries a backslash-newline. `fixed_string_operand` (and
  `fixed_string_body` for the walk's stripped body) answers "is this operand
  its own value in every dialect": the const-folder, native lowering and the
  F5 XC translator read a constant only through it. Codegen, taint and the
  `uri_split` hint read the quoted/braced split through
  `quoted_string_body`; the hint rejects a quoted operand that substitutes
  (`$`, `[`) but reads its backslash escapes as written, the form its regex
  classifier expects. The compiler's substitution walks read the same rule
  (#2227).
- `rand` — the Park-Miller `rand()`/`srand()` generator both engines call
  (step, seed nudge, and C's reciprocal-multiply scaling). Only seed storage
  and the first-seed policy are per engine (#1432).
- `backslash` — the byte-slice convenience over the lexer's decoder
  (see next); deliberately no second decode implementation.
- `word_rules` — what a *word* means as a value: `WordValueRules` carries
  the brace-continuation and list-parse axes together (a word-shaped list
  asks both at once), and `whole_braced_word` answers "is this word a braced
  literal". That last one is release-invariant and so takes no rules, but it
  is shared for the same reason the axes are: the VM's `subst_word` strips
  such a word's braces and suppresses all substitution, and codegen has to
  decide the identical question about the identical word before it emits.
  While the two were separate, codegen tested the *necessary* condition only
  (`{` first, `}` last), so it stripped `{}${z}` to the unbalanced `}${z}`
  and `switch -- "{}$z" …` refused a script both oracles run.

### `tcl-dialect` — foundational expression grammar

- `tcl_dialect::scan_expr_number` — the lower `ParseLexeme` numeric-boundary
  owner. The lexer consumes its `ExprNumberLexeme`; `tcl-syntax` uses the same
  boundary before it classifies a token's value. It lives below both crates so
  neither can reintroduce a second `1_eq` / fractional-`_` scanner.
- `tcl_dialect::scan_nan_payload` — the 8.5+ `TclParseNumber` NaN payload
  state machine: ASCII whitespace is allowed around/between one through thirteen
  hexadecimal digits; a fourteenth digit invalidates the parenthesised form.
  The scanner and value parser share it.

- `tcl_dialect::DialectProfile::find` — the one **catalogue** lookup on the
  profile: canonical name or registered alias to interned profile,
  `None` for everything else. It is what the environment seam and the
  documented per-crate interop twins are built on, and it resolves an
  environment id, never a user-written string. The retired name validators
  (`by_name`, `by_opt_name`, `resolve_known`, `availability_for_name`) are
  deleted; every user-written dialect name resolves through the one seam,
  `tcl_registry::model::ingress::resolve_environment` (with
  `resolve_known_environment` as the validator form), whose
  `analyser_profile` / `unit_profile` faces reproduce the old sink and
  `tk`-promotion policies exactly (pinned in the seam's tests). The
  `retired-api-gate` holds the deleted spellings at zero. See issue #1405
  and the centralisation ledger §3.

- `tcl_dialect::DialectProfile`'s `file_extensions` and `filenames` — the two axes
  of **file** recognition, and the single source every editor's registration
  list and every extension→dialect route projects. They answer different
  questions and neither substitutes for the other: `file_extensions` claims a
  trailing suffix (`xdc` → `xilinx-eda-tcl`), while `filenames` claims a whole
  basename (`bigip.conf` → `f5-bigip`) because the files it names have no
  suffix worth claiming — a bare `.conf` belongs to every unrelated config file
  on the machine. `tcl_registry::dialects::dialect_from_extension` consults the
  basename axis **first** (a name claim is the more specific one), and
  `cargo xtask gen-editor-extensions` projects both into every editor. Both are
  one-owner-per-key across the catalogue, invariant-tested in `profile.rs`.
  A consumer that restates either list rather than projecting it is the drift
  issue #1625 catalogued: six hand-maintained surfaces, three of them wrong.

- Command availability for a *document* is asked at one **point** — the
  resolved environment's authoring query
  (`tcl_registry::model::ingress::DocumentEnvironment::document_context`,
  then `ResolvedContext::authoring_query`, as
  `static_document_context_for` returns it). It is what keeps the additive
  `tk` ingress working: the `tk` environment's point names `Tk` among its
  packages even though the analyser-facing fallback's does not — the union is
  a fact of the resolved environment, never recomputed at a string boundary.

### `tcl-lexer` — source-text decoding

- `ranges::bare_var_name_end`, `ranges::scan_array_index_observed` and
  `ranges::var_ref_extent` / `whole_var_ref` — the **only** scanner of where
  a `$` reference's name and array index end. Before it, the lexer,
  the expression lexer, the word decomposer, hover, minify, completion and
  about ninety analyser, compiler and tooling sites each decided this, and
  they disagreed: some took a single `:` into a name, some took `::` in
  pairs instead of the whole colon run, some ended an index at the first
  byte `)`, some ended `${…}` at the last `}` of the word. The rule, pinned
  against tclsh 8.4.20–9.1.0 in `tests/var_scan_oracle.rs`:

  - A bare name is ASCII alphanumerics and `_`, plus namespace separators:
    two or more colons are one separator and the whole run is consumed, a
    lone `:` ends the name. `VarSyntax::name_tests_low_byte` (8.4) tests a
    decoded character's low byte instead, and `VarSyntax::name_allows_high_bytes`
    (Jim) accepts every byte from 0x80.
  - An index ends at the first token-level `)`. Escapes, complete `[…]`,
    `${…}` and nested `$name(…)` references — the empty name's included,
    so `$a($(k))` keeps its inner `)` — are units. The scan runs on the
    same explicit stack as `command_substitution_end`, so there is one
    index rule and no recursion. Under 9.x (`ArrayIndexSyntax::Tcl9`) a raw
    `(`, `{`, `"` or `}` at index level is `invalid character in array
    index`. `VarSyntax::index_parens_nest` (Jim) nests parens instead.
  - `var_ref_extent` composes the two (and `braced_var_name_end`) into a
    reference's name, index and end, with C's `VarRefFault`; a consumer
    that reads `$` references from text calls it, and one that asks
    whether a word *is* a reference calls `whole_var_ref`. Neither strips a
    `$`, a `{` or a `(` by hand.

  `VarSyntax` methods replace every comparison against `VarSyntax::Tcl84`;
  `VarSyntax::tcl_core` maps Jim onto modern Tcl for the word decomposer,
  which models `Tcl_ParseVarName` alone. `command_substitution_end` stays
  release-blind (9.x `${…}`, modern names), as before.

- `backslash_subst` (re-exported as `tcl_syntax::backslash::decode`) —
  the one byte-exact `TclParseBackslash` port, shared by the
  LSP/compiler token pipeline and both runtimes.
- `ranges::braced_var_name_end` — the one release-aware `${...}` close
  rule (`Tcl_ParseVarName`), selected by `BracedVarStyle`: 9.x counts
  nested `{...}` and consumes `\X` as an inert pair, the 8.x family ends
  the name at the first literal `}`. The lexer's own `parse_var` /
  array-index scans and **both** `subst` engines resolve the form here;
  an engine that hard-codes one release's rule answers
  `subst {${a{b}c}}` wrongly on the other (#1457).

  Returns `BracedVarEnd` — `Closed(offset)` or `Unterminated` — **not** an
  `Option`. "No closer" is an error C names
  (`MISSING_CLOSE_BRACE_FOR_VAR`, owned here too), not a benign miss, and
  an `Option` let each consumer invent its own recovery: the VM emitted the
  whole `${...}` literally and the WASM runtime swallowed the rest of the
  template. Evaluating engines must raise; only a tokeniser may recover
  (the lexer runs the name to end-of-input so it can keep tokenising
  half-typed source). The 9.x rule also *widens* what is unterminated —
  `${a\}` and `${a{b}` close under 8.x but not under 9.x.

  Scope — the surfaces consolidated on this owner are now the
  `subst`/tokeniser surface (#1457), the compiled-word decoders
  (`segmenter` / `values` / `helpers`, #1568), the **expression** sub-lexer
  `expr_lexer::variable` (#1601 — an `expr` body is parsed out of an
  ordinary Tcl word, so `expr {${a{b}c} + 1}` must resolve the reference
  exactly as `if {${a{b}c} > 3}` does), and, from #1604, the free-text
  scanners in `tcl-syntax::naming` and across the compiler optimiser,
  dataflow, taint and analyser layers.

  A caller **passes the resolved `BracedVarStyle` down**; it does not
  re-derive the closer. `tcl_syntax::naming` exposes `split_braced_var_ref`
  plus `*_for_style` entry points for every reader that unwraps `${...}`
  (`normalise_var_name`, `var_reference`, `element_var_name`,
  `split_array_name` and their `_braced` variants) — the no-argument
  spellings take `BracedVarStyle::default()`, which is the rule a document
  with no explicit dialect is lexed under, and a caller that has resolved
  the document's dialect must use the `_for_style` form. In the compiler the
  style comes from the layer's existing dialect view:
  `optimiser::PassContext::braced_var`, `analyser::Analyser::braced_var`,
  the taint `TaintCtx` / `TaintScan` / `SinkCall`, `ScanCtx`'s `LexerConfig`,
  the `Lowerer`'s `config`. In `tcl-lsp-core` it comes from the resolved
  `DialectProfile` the rename entry points already carry.

  A **defaulting convenience overload beside a style-taking one is a trap**,
  not a courtesy: `dynamic_names::dynamic_variable_word_can_spell` had one,
  and all three production callers (`rename_safety` twice,
  `namespace_rename` once) silently took it although each held a resolved
  profile. The style is a required parameter there now, so it cannot be
  omitted by accident (PR #1645 review). Where a defaulted spelling *is* kept
  — the `naming` readers, whose callers number in the hundreds — the rule is
  that a caller holding a resolved dialect must use the `_for_style` form;
  the default is for a document that genuinely has no dialect, not a
  shorthand for one that does.

  That gate shows why the direction matters as much as the rule. The literal
  characters around a substitution bound which cells a computed name can
  spell, so the two rules move a rename decision opposite ways: 9.x reads
  `${a{b}c}` as one wildcard that can spell anything (refuse the rename),
  while 8.x ends the name at the first `}` and leaves the literal `c}`
  (provably out of reach, allow it). Reading an 8.x document with the 9.x
  default refuses a rename that is provably safe; reading a 9.x document with
  the 8.x rule lets an unsafe one through.

  Two classes of site are deliberately **not** threaded, and both are
  documented in place so they are not "fixed" back into plumbing that cannot
  change an answer:

  - a scan whose own gate rejects every name the two rules can disagree
    about. The rules differ only on names containing `{`, `}` or `\`, and
    `analyser::param_traits::extract_var_name` accepts only
    `[A-Za-z_][A-Za-z0-9_:]*` while `subst_nocommands`'
    `is_complex_var_name` accepts only alphanumerics and `_`. Threading a
    style into either could not change an answer — a mutant pinning them to
    `FirstClose` survives, which is the proof — so both carry the reasoning
    in place instead of the parameter;
  - an entry point with no document profile in scope at all
    (`auto_path_eval`, `specialise_factories`), which passes
    `BracedVarStyle::default()` explicitly rather than silently.

  Still uncovered, tracked as follow-ups: `value_shapes`'
  `scan_pure_var_ref` / `is_braced_whole_name_array_ref` /
  `whole_word_scalar_var_name` — whose combined ~45 callers make them their
  own sweep, and each of which currently *declines* on a divergent shape
  rather than answering wrongly. Do not read this entry as claiming the
  codebase has one `${...}` decoder — it has one *for the surfaces named
  above*.

- `parse_cut::first_parse_cut` — the one answer to *where a script stops
  parsing*: which command C rejects, at what offset, with which message.
  It walks `group_commands` and `word_parts` in C's own order — commands,
  then words, then components, descending into `[…]` bodies and
  `$arr(index)` — rather than filtering the lexer's flat warning stream,
  which is what made `list [sfx one] [list "oops]` answer
  `missing close-bracket` where C says `missing "`. The command index is
  the part a message alone cannot carry, and it is what a bytecode
  front-end needs to compile the prefix that runs before the raise
  (#1603).

- `word_parts::decompose` — the one splitter of a Tcl word (or a `subst`
  template) into its substitution components: C's `ParseTokens` breakdown
  into text runs with their backslash escapes folded in, `$name` /
  `${name}` / `$arr(index)` references, and `[script]` substitutions, with
  the `{*}` expansion flag and the parse errors C names carried alongside.

  It exists because that walk had **four** implementations that drifted
  (bucket R10): `runtime/rust/src/parse.rs`'s `scan_parts`, that crate's
  `subst.rs` mirror, `tcl-vm`'s `subst.rs`, and the compiler's
  `segmenter.rs` / `ir.rs` `WordExpr` builder. Only one raised C's `missing
  close-bracket`; only one found a `]` without being fooled by a brace,
  quote or comment in the substituted script; only one decoded a literal
  run's escapes. All four are consumers: `runtime/rust`, `tcl-vm`, and the compiler, whose
  `WordExpr` builder lives in `word_expr.rs` over `decompose_spanned` rather
  than in `ir.rs`'s fragment walk. The segmenter keeps what it owns, command
  and word boundaries; only the within-word breakdown is the owner's.
  `differential_word_expr` asserts that production against a frozen reference
  walk across crafted edge cases, the sample corpus and tcllib, so any
  behaviour difference is enumerated rather than assumed.

  The module sits in `tcl-lexer` because its dependencies already do —
  `braced_var_name_end`, `scan_array_index_observed`, `command_substitution_end`,
  `close_quote_offset`, `backslash_subst_in` — and because the crate is
  below `tcl-syntax`, both runtimes and the compiler, so every consumer
  reaches it without inverting an edge.

  Three properties are contractual:

  - **Borrow-based.** `WordBody::Literal` and every `Variable` / `Command`
    part are sub-slices of the caller's source; only a text run that
    actually had an escape to decode owns its bytes. That keeps the literal
    fast path zero-copy, which is what lets the runtime's `parse_cache`
    hold parsed commands against a stable script slab
    (memory-management.md MM-B.6) with the stale-slab hazard a *compile*
    error rather than a runtime one. A future adopter must not "simplify"
    this to owned bytes.
  - **Errors are parts, not a `Result`.** A malformed construct becomes a
    `WordPart::ParseError` carrying C's exact message (`missing "`,
    `missing close-bracket`, `missing close-brace`, `missing close-brace
    for variable name`, `missing )`, `invalid character in array index`),
    and the parts scanned before it are still returned. That is C's order,
    not leniency: `subst` substitutes incrementally, so `subst {[side][b}`
    runs `side` and keeps its side effects before reporting the missing
    bracket (8.6.16 and 9.0.4 agree). A consumer wanting C's *script*
    order — `Tcl_ParseCommand` parses every word before evaluating any, so
    nothing runs — scans all its words and raises the first `ParseError`
    before resolving anything.
  - **An unterminated `[` reports what is inside it.** C recurses into
    `Tcl_ParseCommand` at the bracket rather than hunting for the matching
    `]`, so `subst $t` with `t` = `[set y ${a{b]` is `missing close-brace
    for variable name`, not `missing close-bracket`. The missing bracket is
    the fallback, not the default.

  The release axis is the whole `LexerConfig`: the `${...}` close rule
  (#1457), the array-index source mask (#1732) and the escape grammar
  (#1479). The one non-release axis is `SubstFlags::bare_var_refs`, false
  for exactly one consumer — `tcl-vm`'s compiled-word `PUSH` operands,
  where the compiler has already inlined or normalised every real
  reference, so a surviving bare `$` is data. Modelling that as a flag on
  the shared scan is what keeps the VM on this owner rather than justifying
  a private copy.

- `structural_index::command_boundaries` — the byte-scanned **reparse
  split points**, and, with `script_is_complete` and `reparse_window`, its
  own surface rather than a fourth grouper folded onto
  `script::group_commands` (issue #1786 item 1).

  `script_is_complete` is the crate's `Tcl_CommandComplete` port
  (`completeness.rs`), called on raw document text by
  `tcl-lsp-server::compute_base_analysis`, `codegen::structured` and the
  analyser's incremental gate. The runtimes' `info complete`, their stdin
  split and `tcl-vm-cli`'s REPL ask the same parser under their release's
  grammar (`script_is_complete_in`). `command_boundaries` takes a quoted
  word's end from it, and
  `command_boundaries` answers "where may an incremental reparser cut this
  document into whole commands", and `reparse_window` snaps an edit range
  outward to those cuts. Every boundary satisfies
  `script_is_complete(&source[..b])`; that invariant is *why* the two
  cannot be separated.

  Folding the boundary half onto the owner was considered and rejected on
  three measurements. **One**, it would split that family: the
  completeness oracle is not a grouper and cannot move, so the invariant
  above would become unprovable and the two halves free to disagree.
  **Two**, the contracts differ — the scanner reports *terminator*
  offsets, the owner reports command spans and discards empty,
  comment-only and dangling-`{*}` commands, so `a\n\n\nb\n` is `[2,3,4,6]`
  against the owner's two commands, and `reparse_window`'s minimality
  rests on those blank-line cuts. **Three**, cost and totality: the
  scanner is a single allocation-free pass over bytes, deliberately *not*
  a `Vec<Token>` per keystroke, and it is total on malformed input where
  `tokenise_all` returns a `Result`.

  What the fold *would* have bought — dialect correctness — is instead
  paid for honestly. The scanner takes no `LexerConfig`, and two grammar
  axes really do move a command boundary: under the F5 trunk a newline
  whose next line opens with `{` does not terminate the command
  (`BraceLineContinuation::Continues`), and under the 8.x family
  `${a{b}` ends at the first `}` (`BracedVarStyle::FirstClose`), so
  `set v ${a{b}<newline>puts hi` is two commands there and one under 9.x.
  Both are pinned with their measured answers by `tcl-lexer`'s
  `differential_boundaries`, which also asserts containment, coverage and
  termination against `group_commands` over `samples/` and the Tcl 9.0.4
  library at three dialects and three nesting levels — 21.5k regions,
  39.9k commands — with tcllib behind `--ignored`. It replaced a
  seven-string non-straddling assertion in `tcl-compiler`'s segmenter that
  a `command_boundaries` returning nothing but `source.len()` would have
  passed; the coverage invariant it could not express found two live
  defects, one per tier. Both were the same shape — a nested `[…]` whose
  interior C rejects (`{a}$b`) makes the completeness scanner report
  `Terminal` with its offset collapsed to end-of-input, so every later
  boundary in the document is lost. The CI tier caught it on
  `[a [b {*}$c]]`, written in 9.0.4's `auto.tcl`; the tcllib tier caught
  it behind a quoted word, in `page/util_quote.tcl`. Fixed by taking the
  lenient closes — `ranges::command_substitution_end` and, on `Terminal`
  only, `ranges::close_quote_offset` — instead of the completeness
  oracle's error path. Coverage is asserted only where the region is a
  complete script, which is the scanner's documented precondition; those
  regions are tallied and reported.

  Agreement with the *compiler* segmenter follows transitively:
  `differential_group` proves `group_commands == segment_commands`
  command for command over the same corpora.

### `tcl-cmd-core` — portable command logic

- `channel` owns output-facing channel configuration and encoding. The host
  supplies one typed `SystemEncoding`; `ChannelConfig` derives Tcl 8/Tcl 9
  profile defaults, retains each channel's input/output translation and common
  encoding, and `StandardChannelConfigs` owns the predefined handle defaults.
  The command registry resolves the dialect-filtered `fconfigure` option into
  a typed operation; `config_list`, `config_value`, and `set_config_value` own
  its runtime-neutral state policy. `OpenAccess` and
  `resolve_open_access_mode` normalise both simple and Tcl-list access modes so
  handle permissions, creation flags, direction, and binary configuration
  cannot diverge between adapters. `encode_output` and `encode_output_bytes`
  return raw bytes together with a possible conversion error, preserving Tcl's
  successfully converted prefix before `POSIX EILSEQ`. Runtime channel tables
  own handles, sharing topology, and mutable instances of this state, but do
  not reimplement access modes, encoders, binary mode, locale interpretation,
  translation, option availability, or conversion-profile policy.
- `encoding` owns `encoding convertfrom` / `convertto`: the release's argument
  grammar (`?encoding? data` before 9.0, `-profile` / `-failindex` after), the
  string-to-bytes view of the data word (`text_bytes`, Tcl 8 truncating and
  Tcl 9 rejecting above U+00FF), and each release's reader — 8.4/8.5 cap a
  UTF-8 character at three bytes and accept overlongs, 8.6 pairs CESU-8
  surrogates, Tcl 9 applies `strict` / `tcl8` (cp1252 for a stray C1 byte) /
  `replace`. `resolve_encoding(version, name)` answers the four built-ins
  as `Encoding::System`, Tcl 9's `utf-16` / `ucs-2` / `utf-32` family as
  `Encoding::Wide`, and every other name from the release era's tables:
  `Encoding::Table` (single-byte), `Encoding::MultiByte` (two-byte) or
  `Encoding::Escape` (ISO 2022). `names` lists the same set. An escape
  encoding carries state: `EncodeState` for output, whose `finish` writes the
  closing sequence, and one byte for input. The tables are C Tcl's own `.enc` files, and their index is generated
  by `scripts/codegen/vendor_tcl_encodings.py` and held to the vendored tree
  by `xtask-tcl-encoding-tables`. Both runtimes parse, convert, and report
  through it; they only read the data word and write the `-failindex`
  variable.
- `namespace` — the pure `::` byte-ops `tail` / `qualifiers`
  (`last_sep_run`: colon runs are one separator) plus the
  `Namespaces`-generic cores. Runtime name resolution routes through
  these — the VM's `interp.rs` canonicalisers (`canonical_cmd_key`,
  namespace declare/find/parent/import/forget) and `command.rs`
  (rename re-homing, `proc` namespace derivation) are built on them.
  The generic cores cover `current` / `exists` / `parent` / `children`
  (including byte-valued twins and Tcl string-hash enumeration order), the
  positional `which_request`, import-source validation, `which_command`, and
  `which_variable` (the
  `Tcl_FindNamespaceVar` probe — namespace variable tables only, never
  a call frame; its *alternate* global-rooted candidate is the one
  release axis, dropped by 9.0's `flags |= TCL_NAMESPACE_ONLY`) and
  `origin` (`NamespaceOriginCmd`). The two accessors they need are on
  the `Namespaces` role trait: `namespace_var_exists` and
  `command_origin`. `command_origin` is the *whole* import walk, not a
  single hop, because C's `TclGetOriginalCommand` is, and because a
  runtime whose import links are name-keyed needs its own
  disambiguation (the VM's hidden/visible token domains).
- `ensemble` — `tclEnsemble.c`'s tables and rules: the
  `namespace ensemble` subcommand table, the **two** option tables
  (`create` carries `-command` and no `-namespace`; `configure`
  carries `-namespace`, read-only, and no `-command`), the
  exact-then-unique-prefix subcommand scan, and the dispatch miss
  messages, plus the non-empty implementation-prefix invariant for `-map`.
  `EnsembleToken` is the shared stable command-token lifecycle: its live
  configuration and name survive imports, reconfiguration, and rename, while
  true deletion irreversibly retires that token. `InvocationLayout` and
  `invocation_layout` own the parameter/subcommand/argument positions and must
  be recomputed from the live token after an `-unknown` callback. The exact
  `UNKNOWN_DELETED` message and error code live beside that lifecycle rather
  than in either runtime.
  The scan is `prefix::scan`'s rule with one documented
  divergence: C's ensemble path is a `strncmp` over the word's length,
  so an **empty** subcommand prefixes every entry and resolves against
  a one-entry table, where `Tcl_GetIndexFromObj` forces the error
  path. `subcommand_choices` is the ensemble enumeration, which keeps
  a comma before `or` even for two entries (`bar, or baz`) — the
  wording `prefix::choice_list` must not be used for.
  Consumers of the scan and of `unknown_subcommand_message`: both
  engines' script ensembles and their built-in `info` and `file`
  ensembles (the runtime's `file` keeps the registry's release-gated
  name set and borrows only the sentence), plus their `string` and
  `tcl::prefix` ensembles — `tcl::prefix`'s enumeration comes from the
  ensemble owner, not `prefix::choice_list_bytes` — and their `dict` and
  `array` ensembles, where resolving the word first is also what makes
  `array e a` fire the variable's `array` trace under the canonical
  name — and their `binary`, `binary encode`/`decode` (the one
  `prefixes = false` pair, whose miss is `unknown subcommand`),
  `encoding`, `chan`, `zlib` and `namespace` ensembles.
  TclOO's own tables resolve through `prefix` too — `info object isa`'s
  `category`, `configure`'s `property` (C reaches it through
  `tcl::prefix match -message property`, so it abbreviates),
  `definitionnamespace`'s `kind`, and `method`'s `export flag` — while
  every *method* list is joined by `tcloo_choice_list_bytes`, which
  drops the Oxford comma the option tables keep. Resolving the word is
  only half of each of these: `info object isa` then checks an **exact**
  count per resolved category (`InfoObjectIsACmd` checks the argument
  count twice — once before the category resolves, once after), and the
  `$child` shorthand words every arity message from `invoked_word` while
  the *option* identity comes from the table.

  **The table a scan runs over is release-gated.** A `TclMakeEnsemble`
  subcommand set is a release fact, both engines are release-selectable,
  and a name from the wrong release changes prefix verdicts for words
  that have nothing to do with it (`dict g` is `get` on 8.6, ambiguous
  on 9.0 once `getdef`/`getwithdefault` exist). Each engine's
  `environment::release_subcommands` takes the engine's pinned (VM:
  command-surface) profile and release, and filters its table through the
  registry surface of the one profile `environment::gate_profile` answers
  for them — removal only, so the engine still owns which names it
  dispatches and their order — and it is memoised per
  `(command, profile, release)` because it sits on the `dict` / `string` /
  `info` dispatch path. A resolution miss must then *report*
  rather than fall through with the raw word: dispatch arms match
  canonical names, so an exact 9-only spelling would otherwise still
  run under an 8.6 pin.
- `index` — Tcl index parsing (`Tcl_GetIntForIndex`: `end`, `end-2`,
  `1+1`), the release-worded `bad index` error (`bad_index_under`), and
  `lsearch`/`lsort -index` paths: `check_index_path` encodes each element
  as `TclIndexEncode` does at option parse, and `drill` steps through the
  nested lists, naming a missing element as `SelectObjFromSublists` does.
- `prefix` — the `Tcl_GetIndexFromObjStruct` port, with
  `prefix::OptionTable` as the one API: a const-constructible value
  generic over `AsRef<[u8]>` entries carrying a command's names in C
  table order, its error noun, and its abbreviation mode
  (`abbreviating` = C flags `0`; `exact_only` = `TCL_EXACT`).
  `resolve` applies C's rule (exact-match wins; unique non-empty
  prefix; ambiguous-vs-bad distinguished exactly as C words it,
  including the empty-key rule) and `index_of`/`index_of_str` attach
  the canonical miss message. The composing escape hatches stay
  public for sites that build their own sentence: `scan` (the
  noun-free rule), `choice_list_bytes` / `choice_list` (the `a`,
  `a or b`, `a, b, or c` enumeration with C's empty-entry quirks),
  and `bad_key_message` (byte nouns — the runtime's `tcl::prefix
  match` `-message`). Consumers: `switch`/`lsort`/`lsearch`/`regexp`/
  `regsub`/`trace`/`string is` option words (this crate), the VM's
  `tcl::prefix match` and `string is`, the WASM runtime's `string`
  ensemble, `tcl::prefix match`, OO option tables, and both engines'
  `interp debug` option word (noun `debug option`),
  `interp limit` type word (noun `limit type`), and the `interp`
  ensemble, child-as-command, `interp create` and `interp invokehidden`
  option words. Where an engine advertises only the subcommands it
  dispatches (#1412 item 3), the miss message is composed with `scan` +
  `bad_key_message` over the shorter table — the way C reports
  `interp`'s own misses against `optionsNoSlaves[]`. `package`'s
  subcommand word and `package prefer`'s `preference` word resolve here
  too (they are `Tcl_GetIndexFromObj` tables, not an ensemble, despite
  both engines having worded their misses `unknown or ambiguous
  subcommand` before #1607), as do `update`'s option, `try`'s
  `handler type`, and `seek`'s `origin`. `after` shares only the
  `scan` — C looks its subcommands up with a NULL interp and composes
  its own `bad argument …, or an integer` sentence, so no
  `OptionTable` message may surface there. New command
  modules MUST resolve through `OptionTable` (or `scan` +
  `bad_key_message` where a byte noun or interleaved control flow
  demands composition) — never a hand-rolled scan.
- `trace` — the whole argument-decoding surface of the `trace` command,
  shared by the VM and the WASM runtime (which own only their trace
  tables and firing sites). `resolve_option` resolves the first word
  with C's `Tcl_GetIndexFromObj` rule against the option set the caller
  passes — release-gated, because the registry retires
  `variable`/`vdelete`/`vinfo` at 9.0 — and produces the matching
  `bad option` / `ambiguous option` enumeration; `resolve_type` does the
  same for the type word. `parse_ops` validates an op list and
  `parse_legacy_variable_ops` the 8.x `rwua` letter string; **both return
  the set in `TraceKind::info_order`**, the order C's `TRACE_INFO` arms
  render (`array read write unset`, `rename delete`), which is *not*
  `TraceKind::ops`' `opStrings[]` table order used by the bad-operation
  error. Storing that canonical order is what makes `trace info`
  byte-identical without per-runtime render tables.
  `legacy_ops_letters` renders a stored set back to `rwua` for
  `trace vinfo`, and `callback_op_word` supplies the single letter an
  old-style (`trace variable`-installed) trace's callback receives.
  Firing order, storage, and re-entrancy stay per-runtime — see
  [variable-trace-dispatch-and-introspection.md](variable-trace-dispatch-and-introspection.md).
- `sort::parse_wide` / `sort::parse_real` — the `-integer` / `-real`
  key parsers (`parse_wide` is the whole-string integer-only shape of
  `tcl_syntax::number`, `i128`-wide; `binary`'s wide parse narrows it
  by wrapping, matching C's `binary format`).
- `error::CmdError` — the canonical error-message catalogue
  (`wrong_args`, `bad_choice`, …). The runtimes' arity helpers are
  thin adapters: `runtime/rust`'s single `Interp::wrong_args` method
  and the VM's `interp::err_wrong_args`. `CmdError::variable` owns every
  failed variable read, write and unset: the message and the error code of
  the stage that failed (`TCL LOOKUP VARNAME <base>` for a lookup by name,
  bare for a compiled local slot, `TCL LOOKUP ELEMENT <key>` for an unset of
  an absent element, `TCL READ|WRITE|UNSET VARNAME` for a variable that was
  found). The runtime classifies the miss (`VarMiss`); the constructor never
  inspects state.

### `tcl-registry` — constant evaluation and value transfers

- `value_transfer` — what one invocation computes on the value axis, as a
  registry-owned `CommandSemantics` specialisation reached through the
  resolved invocation (`InvocationSemantics::value`), with three declaration
  states at command, subcommand, and form scope and a derivation from a
  descriptor that states the same operation. The compiler's
  `value_transfer` module is the engine: it proves operands from the SCCP
  lattice and applies validated answers, and it recognises no command by
  name — `cargo xtask value-transfers` is the gate. Every direct route is
  implemented in the registry (`NativeEvalId::owner`); the one transfer
  that stays in the compiler is listed in the migration page's ledger.
  Design:
  [value-transfers.md](../compiler/value-transfers.md),
  [value-evaluation.md](../compiler/value-evaluation.md).

### `tcl-compiler` — nested command-substitution words

- `word_subst::nested_command_words` is the one recovery of the words
  inside a `[cmd …]`. The word snapshot keeps a substitution as a
  single opaque spelling, so the words are recovered by running the
  canonical segmenter over its recorded lexical extent — never a
  bespoke bracket scan — and anything but exactly one complete command
  declines. Consumers: the shimmer and SSA lifts
  (`word_subst::lifted_calls` / `lifted_exprs`), the native lowering's
  `nested_words`, and the WASM leaf-invoke planner's. Analysis and the
  two AOT tiers therefore cannot disagree about what a substitution
  runs, which they could while each kept its own copy.
- `LiftedCall` carries that structure to consumers in `arg_words`, so a
  braced literal is told from a word that substitutes by the
  segmenter's `WordExpr`, not by a `{`/`[` test over argument text —
  the distinction `Statement::Call::args` cannot make.

### `tcl-compiler` — text similarity

- `text` — `edit_distance` (optimal string alignment over chars),
  `suggest_similar` and the ranking cores `rank_suggestions`
  (ascending `(score, name)`, capped) and
  `rank_containment_suggestions` (exact > prefix > substring).
  Consumers: every did-you-mean suffix (W001/W123/W210/W212/W215,
  E001), completion's fuzzy fallback, and the package-suggestion
  ranking in code actions. Re-homing into `tcl-syntax` was assessed
  July 2026 and declined — no compiler-independent consumer exists;
  revisit only if one appears.

### `tcl-compiler` — diagnostic suppression directives

- `analyser::utils` owns both halves of the `# noqa` / `# tcl-lsp: disable=…`
  contract: the pre-scans that build the analyser's `suppressed_lines` map
  (`parse_file_suppression` for the top-of-file directive, recorded against the
  `FILE_SUPPRESS_KEY` sentinel line; `parse_noqa_line_suppressions_for_dialect`
  and `apply_preceding_noqa` for an inline directive, recorded against every
  line the *following* command occupies), and `line_suppressed`, the one
  predicate that reads it.
- `parse_noqa_marker` is the one grammar for an inline directive, shared by
  both pre-scans: a `noqa:` marker at a word boundary carries the codes it
  names, a comment whose whole body is `noqa` carries the `"*"` wildcard, and
  a comment that merely mentions the word carries nothing. A consumer that
  matched the bare substring instead would silence every finding on the
  command below `# do not use noqa here`.
- The analyser records the map but does not filter with it — only the surface
  that renders a finding knows which line it lands on. One consumer applies
  the map now: the policy step, through `Directives::reason_for`
  (`rust/tcl-lsp-core/src/diagnostic_policy.rs`), whose bucket rule restates
  `line_suppressed`'s and is pinned equal to it by
  `directives_agree_with_line_suppressed`. That is what makes a directive
  mean the same thing in the editor and on the command line, as
  [`docs/kcs/kcs-howto-suppress-diagnostics.md`](../../kcs/kcs-howto-suppress-diagnostics.md)
  promises; see [diagnostic-policy.md](../compiler/diagnostic-policy.md).
  No producer filters with it, the W305 producer
  (`rust/tcl-compiler/src/analyser/source_integrity.rs`) included. The one
  policy step left inside the analyser is its fold of the top-of-file
  directive into its production skip (`apply_disabled_diagnostics`,
  `rust/tcl-compiler/src/analyser/diagnostics.rs`), which the report declares
  as a gap rather than reading as clean.

### `tcl-core-types` + `tcl-runtime-api` — command-table identity

- `CommandSlot` is the dependency-low, generic identity of one Tcl
  command-table entry. A namespace handle/path and the simple tail remain
  separate because Tcl permits distinct slots whose fully-qualified display
  strings collide (`a: -> b` and `a -> :b` both render as `::a:::b`). Runtime
  tables use `CommandSlot<String, NsId>`; static compiler and workspace tables
  use the `StaticCommandSlot` alias over `StaticNamespacePath`.
- `display_namespace` and `display_command` are output projections only.
  `encode_command_slot` is the sole injective compatibility encoding for a
  consumer that still requires a string map key. No consumer may parse either
  projection back into semantic identity. Native namespace tables retain
  explicit parent/child `NsId` edges.
- `OoId` is the shared interpreter-local identity for a TclOO object or class.
  The native runtime carries it through class/object/provider and active-call
  relationships; mutable command slots and display names remain projections
  attached to that stable token. The standalone migration tracked by #1764
  must import this owner rather than declare a private duplicate.

### `tcl-syntax` — event-handler boundaries

- `event_handlers` is the dependency-low extractor for live
  `when EVENT { … }` handlers in one supplied script region;
  `event_handlers_with_head_predicate` lets a higher layer supply the resolved
  command identity without making `tcl-syntax` depend on compiler facts.
  `script_commands` exposes the same lexer-owned word boundaries without
  guessing that arbitrary braced values are executable.
  `tcl_registry::events::top_level_when_handlers_with_registry_and_head_resolver`
  resolves each top-level head at its absolute document offset before accepting
  an event handler, using the resolved profile's lexer grammar. Nested script
  surfaces remain handler data: F5 iRules permits `when` only at the top level.
  Rooted colon runs, event case, comments, quoting, and iRules' `}{` separator
  therefore have one lexer/naming contract. `tcl-irules::when_blocks` is the
  iRules-configured wrapper. Registry, CLI, explorer, LSP, and MCP consumers
  use these APIs and spans rather than scanning text.
- `IrulesDeclarationArguments` carries the decoded values beside each
  argument's lexer token and single-word fact. The registry uses it to accept
  an iRules `when` or `proc` declaration only when its body is one braced
  source word; bare, quoted, and compound bodies cannot create lowering,
  symbol, diagnostic, or executable-inventory regions. The shape query keeps
  an otherwise valid unknown event available to IRULE1002, while the
  known-event query excludes it from executable roots.
- The registry wrapper also owns iRules priority state. `priority N` changes
  the inherited priority of subsequent event declarations, an inline
  `when EVENT priority N` overrides only that handler, and an omitted priority
  inherits 500 until changed. Valid priorities are `0..=1000`; lower values
  run first. Repeated handlers for one event remain distinct, and equal-priority
  handlers preserve source insertion order. Cross-file ties preserve the
  virtual server's iRule attachment order at the host boundary.
- `IrulesExecutionContext` and `IrulesCommandPlacement` own the other half of
  that boundary: the iRules top level is declaration-only (`when`, `proc`,
  `timing`, and `priority`), while executable commands belong in event or
  procedure bodies. The analyser supplies lexical context and consumes the
  registry decision for IRULE5005, IRULE5006, and IRULE5007; it does not keep
  a second command-name allow-list.
- `tcl_irules::irules_executable_commands` is the inventory view of that same
  contract. It follows registry-declared bodies, clause lists, and command
  substitutions inside valid top-level event and procedure declarations while
  treating comments, ordinary Tcl data, invalid top-level execution, and
  nested declarations as inert.

### `tcl-core-types` — shared vocabulary

- The crate for cross-runtime plain types (diagnostic codes today).
  Anything two crates must *name* identically without depending on
  each other's machinery lands here.

### `tcl-sslictcl` — the TLS declaration vocabulary

- `load_with_diagnostics` is the one reader of a `.sslictcl` document.
  It walks the canonical syntax tree and constructs no interpreter, so the
  document is never evaluated — not even a `check`'s `predicate`, which it
  retains verbatim. `DECLARATIONS` is the machine-readable statement of the
  vocabulary the loader implements; `docs/design/f5/sslictcl-vocabulary.md` is
  its prose, and a unit test holds the two together.
- `evaluate_policy` owns **finding identity**: a policy finding is
  `(check id, endpoint)`, which is why the `grade` id is reserved and why
  declaring `check grade { … }` is `SSLIC1009`. Every consumer that
  deduplicates, suppresses, or compares findings across runs keys on that
  pair rather than on a message.
- `embedded_dataset` is the single reader of the embedded trust-store and TLS
  source bundle. Nothing else fetches it, and nothing reaches upstream at
  build, report, or editing time — see
  [`sslictcl-source-data.md`](sslictcl-source-data.md).
- The loader reuses the shared owners rather than re-deriving them: the
  command/word segmentation owner (`tcl_compiler::segmenter` over the
  canonical CST) reads the document, and `tcl_syntax::list` splits every
  braced `LIST` value, so a `forbid-ciphers {[A-Z]*RC4}` glob means exactly
  what a Tcl list means. There is no SslicTcl exception in the "Known
  deliberate exceptions" section because there is no divergence to record.
- The editor projection is a separate owner because two binaries consume it:
  `tcl-lsp-server` publishes the loader's diagnostics and `tcl-cli`'s
  `diag` / `lint` verbs report the same set, and the rule that the loader
  **supersedes** the analyser's unknown-command verdict in a never-evaluated
  document must be stated once for both. Its second half is the *outline*:
  a declaration document has no procs, classes or namespaces for the
  analyser's scope walk, so its blocks are its structure.
- Which **vocabulary** a position admits is a different question with a
  different owner, and deliberately not stated here: it is the
  definition-body grammar in force, which `tcl_lsp_core::oo_body`'s
  `definition_grammar_at` answers for every definition body of every class
  system, rooted in `CommandRegistry::document_grammar` for a dialect whose
  file is itself a declaration body. Completion and the token walk read it,
  and this owner must not grow a second answer to it.

### `tcl-lsp-core` — diagnostic policy

- `diagnostic_policy::apply` is the one function that decides whether and
  how a finding shows: the five configuration scopes, the default-off seed,
  severity overrides, the optimiser and shimmer switches, overlap
  precedence and encoding abstention, in one fixed order, for every
  producer's finding on every surface. `PolicyBuilder` resolves the
  configuration layers, lowest first, into the `Policy` `apply` reads, so
  only it — never a merged, already-flattened settings value — can name the
  layer that decided a code. `Report` keeps every finding paired with its
  outcome, including the ones it hides, each with a `Reason`, so "why is
  this not firing" has one answer every surface can read.
- `diagnostic_report::document_report` and `standalone_findings` are where
  a surface without the language server's salsa database gets the same
  producer set the editor does before handing it to `apply`:
  `document_report` adds the producers this crate owns (the source-style
  pass, the byte-integrity pass, the SslicTcl projection) to a surface's own
  findings, and `standalone_findings` runs the analyser and the compiler
  checks over one compilation unit for a surface with no database at all.
  `optimise_under_policy` is the rewrite loop every rewrite surface
  (`tcl opt`, MCP `optimize`, `tcl-lsp.optimiseDocument`) shares: it admits
  a pass's rewrites into the optimiser's own multipass loop only where the
  policy shows them.
- `config_ini::settings_from_ini` and `merge_settings` are the one INI parse
  and the one three-layer merge: every surface that reads a `config.ini` or
  a `.tcl-lsp.ini` — the server, the CLI, the MCP tools — resolves the same
  layers `PolicyBuilder` builds the policy from.
- Consumers: `rust/tcl-lsp-server/src/lib.rs`,
  `rust/tcl-cli/src/commands/diag.rs`, `transform.rs`, `policy.rs`,
  `rust/tcl-mcp/src/tools.rs`. A producer emits a typed finding and reads no
  policy; a surface renders a `Report` and decides nothing itself. Design:
  [diagnostic-policy.md](../compiler/diagnostic-policy.md).

## Decision rules / contracts

1. Consumers must not re-derive these utilities. A new `split("::")`,
   integer scanner, option-prefix loop, or `wrong # args:` /
   `bad option` format string in a consumer crate is a review defect —
   call the owner (or extend it) instead.
2. Byte/`&str` duality is handled by the owner: the canonical
   implementation is byte-based where both runtimes need it
   (`tcl-cmd-core::namespace`, `::prefix`; `tcl_syntax::naming::
   qualifier_segments`), with `&str` conveniences layered on top —
   never a parallel string-side re-implementation.
3. Namespace-name splitting must be separator-**run** aware everywhere
   (a run of 2+ colons is one separator; a lone `:` is an ordinary name
   character). Command names keep a trailing run as the `{}`-named
   entity (`proc quux::: …` defines `::quux::`); namespace names drop
   it (`namespace eval c::: {}` creates `::c`). Both tclsh-verified.
4. Message texts come from the owner so they stay byte-identical to C
   Tcl across runtimes (`tcl-cmd-core::prefix` for bad/ambiguous
   option, `CmdError` for arity). Adapters may *prefix* (see the OO
   exception below) but never re-spell the core text.
5. Grammar direction is 9.0-first by design: the shared number grammar
   accepts `0d5` and `1_000` even though 8.6 rejects them (dialect
   gating is a lexer/analyser concern, not a per-consumer parser fork).
6. **A per-argument fact is one authored row, projected once at load.**
   `CommandSpec`'s six parallel per-argument tables (`arg_roles`,
   `arg_types`, `arg_values`, `closed_value_args`, `arg_presentation`,
   `command_prefixes`) are index-keyed slices, and the loader's
   `ArgRows::seal` is the **one** place an authored `arg` row becomes that
   parallel form — a column added to the row and not to the projection
   vanishes silently, which is the defect the record shape exists to
   prevent.

   There is no per-argument **lifecycle** machinery, and the retired-api gate
   (`make xtask-retired-api-gate`) bans every spelling of it — `arg_rows`,
   `VersionedArgRow`, `ProjectedArgs`, `ArgTables`, `arg_tables_at`,
   `project_arg_rows`, `arg_indices_for_role_at`, `command_prefixes_at`.
   Declared-and-unpopulated surface costs an `is_empty()` probe on every call
   and has no consumer but its own tests. A per-argument version gate comes
   back **with** its consumer (principle P-C), and `ArgRows::seal` above is
   where it would attach.

   The version-gated facts that remain — a *value*'s own `Lifecycle` and
   `versioned_arg_values` — keep the request-time discipline the rest of
   this point states: the floor is a per-document fact settled by the
   document's `package require` lines, so it is an **argument** to
   `available_arg_values_at`, never registry state. Registry handles are
   cached per (profile, pack overlay) and shared across documents, so one
   that remembered a floor would answer the wrong document. Consumers
   reading during the walk keep the permissive no-floor answer: their
   verdicts are formed before the floor is knowable, which is why the arity
   axis (invariant 7) buffers and decides post-walk.
7. A version floor is a lower bound and composes by taking the greatest.
   Three things can state one — a `package require` in the document, a
   `SpecTcl` pack's `ambient_package` row, and the profile's
   `LibraryPin` — and `version_gate::FloorSource` is the single place
   that ranks them. The *version* is the max; the ordering of the
   `FloorSource` variants is the **reporting** tie-break at equal
   versions, closest-to-the-author first, and is not a claim that one
   source is more authoritative than another.

## Known deliberate exceptions

- `string match` / `string map` / `string compare` / `string equal`
  option words: C hand-rolls a `length > 1` prefix test (`strncmp`,
  `StringCmpOpts`) instead of `Tcl_GetIndexFromObj`, which differs from
  the table rule on the empty word and a lone `-` (`string match - a b`
  and `string compare "" a b` are both `bad option`, where the table
  rule would call them ambiguous) — kept hand-rolled, with the probe
  cited at the site (`tcl-cmd-core::string`).
- `try`'s completion codes (`TclGetCompletionCodeFromObj`) are
  `TCL_EXACT` with a custom `…, or an integer` trailer, and `after`'s
  subcommand scan is a NULL-interp lookup whose miss falls through to
  an integer parse: both compose their own sentence, so only the
  matcher — never an `OptionTable` message — is shared.
- TclOO method dispatch, `oo::define`'s slot ops, and its body-command
  lookup are hash probes, not tables: only the **join**
  (`prefix::tcloo_choice_list_bytes`) is shared.
- `glob` is **not** an exception — both engines resolve its option words
  through `OptionTable`, and the record belongs here because the VM's
  rejection of an unknown option is a ruled-on behaviour, not an incidental
  one: `glob -x a` must error rather than run, and `-types d` must not leak
  its value into the pattern list. The table advertises `-tails` and
  `-types`, so the VM honours them — no engine may advertise an option it
  ignores. Both engines' text is
  tclsh 8.6.16/9.0.4-exact (`bad option "-x": must be -directory, -join,
  -nocomplain, -path, -tails, -types, or --`), pinned in
  `glob_option_words_resolve_like_tcl_get_index_from_obj` on each side.
- `tcl_registry::abbrev::KeywordTable` is a fourth prefix matcher (it
  supports `min_abbrev` and carries the ambiguous candidates), reached
  through `CommandSpec::resolve_subcommand_word` by the WASM runtime's
  `file` dispatch. It answers a registry-authored keyword set rather than an
  `OptionTable`, so the "new command modules MUST resolve through
  `OptionTable`" rule above does not reach it.

Each of these is a *documented* divergence — keep the comment at the
site pointing back here, and do not "fix" them onto the canonical
helper without reading the rationale:

- `rust/tcl-registry/src/const_fold.rs::split_list` — a conservative
  *fold-safety* splitter that bails on any backslash or bare
  `{`/`}`/`"`, so the optimiser only folds provably-simple lists. Using
  the canonical `tcl_syntax::list::split_list` would fold **more**
  (changing optimiser output); the policy is local on purpose.
- `rust/tcl-compiler/src/native_lowering/cells.rs` is the **single owner**
  of the cell questions built on a reference spelling: `whole_reference`
  (given a word, the exact variable name it refers to, or `None` when the
  word is not one simple reference — the bare arm is
  `tcl_lexer::whole_var_ref` under the document's `LexerConfig`),
  `variable_word_place` (which cell that word reads), and `cell_place`
  (which cell a statically spelled *name* word denotes). The wasm
  backend's `AssignConst` gate, its leaf-invocation planner
  (`plan_variable`), and the native lowering all consume those three;
  each carried a private copy of one or another until issues #1459 and
  #1772.
  The braced and bare spellings are validated **differently** and must
  stay that way: `${…}` accepts any non-empty name verbatim (braces are
  Tcl's own escape for a name the bare charset cannot express), while a
  bare `$name` must be one whole reference as `whole_var_ref` reads
  it. Routing the braced arm through the charset check as well changes
  behaviour, not just
  duplication — pinned by
  `whole_reference_accepts_any_non_empty_braced_name`.
  The element split those helpers apply is never hand-rolled either: it
  is `tcl_syntax::naming::split_element_ref` / `split_array_name_braced`,
  so a zero-length array name (`set (x) 5`) keeps working.
  The release-aware `${…}` *close* rule is a separate question, owned by
  `tcl_lexer::ranges::braced_var_name_end` and consumed by the decoders
  (`parse_simple_var_ref`, `parse_subst_template`), not here.
- `runtime/rust/src/cmd_oo.rs::wrong_args` — wraps the shared
  `Interp::wrong_args` but prepends the active `oo::define`
  ensemble-rewrite prefix, so single-command definition forms report
  the whole original command (`oo::define Foo method …`) as C's
  `Tcl_WrongNumArgs` rewrite path does.
- `tcl-cmd-core::ensemble::subcommand_choices` — the **ensemble**
  subcommand enumeration, which C renders with a comma before `or`
  even for two items (`x1, or x2`), unlike `Tcl_GetIndexFromObj`; it
  must not be collapsed onto `tcl-cmd-core::prefix::choice_list`, and
  neither runtime may keep a private copy of the quirk.
- The LSP-side matchers (semantic-tokens / minify candidate ranking)
  and `tcl_syntax::boolean` keep their own prefix rules — different
  contracts (ranking, fixed vocabulary with cross-set ambiguity), not
  option-table lookup.

## Failure modes

- Colon-run names resolve differently between the compiler, the VM,
  and the WASM runtime (`foo:::bar` dispatches in one and errors in
  another).
- `lsort -integer` and `binary format` disagree on which strings are
  integers.
- `bad option` / `ambiguous option` texts drift from tclsh by a comma
  or an empty-table wording (`no valid options` vs a pluralised noun).
- An abbreviation resolves in one runtime and is ambiguous in the
  other.
- The optimiser folds a list the runtime would split differently.

## Test anchors

- `rust/tcl-syntax/src/naming.rs` — `qualifier_segments_cases`,
  doctests; `rust/tcl-syntax/tests/command_resolution_conformance.rs`
  (tclsh-pinned; `tcl-compiler` and `tcl-vm` each carry a same-named suite
  for their own layer).
- `rust/tcl-cmd-core/src/namespace.rs` — `qualifiers_and_tail_match_c`,
  and the `tcl_string_hash_order_*` suite pinning the retained
  `TCL_STRING_KEYS` table both namespace child and namespace command
  teardown enumerate.
- `rust/tcl-cmd-core/src/prefix.rs` — C-parity unit tests (empty-key,
  empty-entry, exact-mode wording).
- `rust/tcl-cmd-core/src/ensemble.rs` — the two option tables, the
  ensemble subcommand scan's empty-word divergence, and the
  comma-before-`or` enumeration.
- `rust/tcl-vm/tests/namespace_surface_e2e.rs` and the
  `cmd_namespace.rs` test module in `runtime/rust` — the `namespace`
  command surface (`which -variable`, `origin`, `export`/`import`
  leading options, teardown, `ensemble`) pinned against tclsh 8.6.16
  and 9.0.4 on both engines.
- `rust/tcl-cmd-core/src/sort.rs` —
  `parse_wide_shares_the_canonical_integer_grammar`.
- `rust/tcl-vm/tests/namespace_colon_runs_e2e.rs` — colon-run
  resolution/creation pinned against tclsh8.6.
- `rust/tcl-vm/tests/cmd_info_prefix_e2e.rs` — `tcl::prefix` message
  texts pinned against tclsh.
- `rust/tcl-vm/tests/builtins_e2e.rs` and the `builtins.rs` /
  `cmd_alias.rs` test modules in `runtime/rust` —
  `interp_debug_option_uses_c_noun_and_abbreviates`,
  `interp_limit_type_word_resolves_like_tcl_get_index_from_obj`,
  `interp_subcommand_words_resolve_like_tcl_get_index_from_obj`, and
  `interp_create_and_invokehidden_options_resolve_like_tcl_get_index_from_obj`,
  the `interp` family's option/type nouns and abbreviation verdicts
  pinned against tclsh 8.6.16 and 9.0.4 on both engines
  (`runtime/rust/tests/rename_interp_semantics.rs` pins the runtime's
  deliberately shortened enumeration).
- `rust/tcl-vm/tests/builtins_e2e.rs` and the `cmd_package.rs` test
  module in `runtime/rust` —
  `package_option_words_resolve_like_tcl_get_index_from_obj`, with the
  release axis of `package`'s table (`prefer` from 8.5, `files` from
  9.0) pinned in
  `rust/tcl-vm/tests/cross_version_command_surface_e2e.rs`.
- `rust/tcl-vm/tests/cmd_event_e2e.rs` /
  `cmd_control_e2e.rs` / `builtins_e2e.rs` and the `cmd_event.rs`,
  `cmd_error.rs`, `cmd_chan.rs` test modules in `runtime/rust` —
  `update_and_after_words_resolve_like_tcl_get_index_from_obj`,
  `try_handler_type_resolves_like_tcl_get_index_from_obj`, and
  `seek_origin_resolves_like_tcl_get_index_from_obj`.
- `rust/tcl-vm/tests/cmd_info_prefix_e2e.rs` —
  `info_and_file_ensemble_misses_carry_the_full_option_list`; the
  `cmd_info.rs` / `cmd_fs.rs` test modules in `runtime/rust` carry the
  matching `*_ensemble_miss_carries_the_full_option_list` rows.
- `rust/tcl-vm/tests/cmd_info_prefix_e2e.rs`
  (`prefix_ensemble_and_match_options_resolve_like_tclsh`),
  `cmd_string_e2e.rs` (`string_subcommand_dispatch`, tightened from
  `starts_with` to the full tclsh 9.0.4 text), and the `cmd_string.rs`
  test module in `runtime/rust`
  (`string_and_prefix_ensembles_resolve_like_tclsh`, which also pins
  `string is`'s `class` and `option` nouns).
- `rust/tcl-vm/tests/cmd_collections_e2e.rs`
  (`array_bad_subcommand`, `dict_bad_subcommand` — both tightened from
  `starts_with` to full text) and the `cmd_array.rs` / `cmd_dict.rs`
  test modules in `runtime/rust`, plus
  `prefix.rs::dict_filter_type_noun_and_abbreviations` for the owner's
  own `filterType` row.
- `rust/tcl-vm/tests/builtins_e2e.rs`
  (`ensemble_subcommand_words_resolve_like_tclsh`) and the
  `cmd_binary.rs`, `cmd_misc.rs`, `cmd_zlib.rs`, `cmd_namespace.rs`
  test modules in `runtime/rust` — the `binary`/`encoding`/`zlib`/
  `namespace` surfaces, including `zlib gzip`'s and `gunzip`'s option
  tables (C's order is `-header, -level`, not alphabetical).
- `rust/tcl-vm/tests/builtins_e2e.rs` and the `cmd_fs.rs` test module in
  `runtime/rust` — `glob_option_words_resolve_like_tcl_get_index_from_obj`
  on each side, which pins the VM's *new* rejection of an unknown option
  as well as the shared abbreviation verdicts.
- `rust/tcl-vm/tests/cmd_oo_e2e.rs`
  (`info_object_isa_category_resolves_like_tcl_get_index_from_obj`,
  `tip558_configurable_property_abbreviates`) and the `cmd_oo.rs` test
  module in `runtime/rust`
  (`oo_option_tables_resolve_like_tcl_get_index_from_obj`,
  `configure_property_word_abbreviates`) — the four TclOO nouns plus a
  four-entry `unknown method` list, which is the shortest one where the
  two join styles differ.
- `rust/tcl-compiler/src/interprocedural.rs` —
  `namespace_parts_from_proc_extracts_segments` (colon-run rows).
- `rust/tcl-syntax/src/list.rs` — `list_element_matches_tcl9` (the single
  join parity table, merged from both former ports) and
  `append_list_element_is_byte_exact_and_agrees_with_the_str_api`.
- `runtime/rust/src/dict.rs` —
  `backslash_newline_absorbs_the_following_space_run` and
  `delimiter_errors_keep_their_dict_wording_and_fragment` (the dict scan
  riding the shared list codec).
- `rust/tcl-vm/tests/cmd_collections_e2e.rs` —
  `duplicate_dict_keys_canonicalise_last_value_wins` (every VM dict path
  through `ValueOps::dict_pairs`, including the compile-time
  `dict create` fold) and
  `dict_parse_errors_use_the_dict_noun_and_error_code` (#1573);
  `rust/tcl-vm/tests/cross_version_command_surface_e2e.rs` — the
  *foldable* `dict create` availability vector.
- `rust/tcl-vm/tests/dict_canonicalisation_parity.rs` — the cross-crate
  gate for `canonical_dict_slots` (#1608). The canonicalisation rule
  ("first-occurrence key position, last value wins") had three
  independent implementations plus one surface that had *missed* it, and
  `owner-resolution` cannot see that class of drift: it validates the
  manifest, not whether a surface calls the owner at all. The rule is now
  one function, and this suite feeds a duplicate-key / odd-shape corpus
  through every binding — the `ValueOps` seam, the registry `dict`
  const-folds via `run_const_fold`, and the codegen's
  `fold_dict_create_cmd` — asserting byte identity against each other and
  against real tclsh8.6/9.0. The WASM runtime's native dict rep
  (`runtime/rust/src/dict.rs`) canonicalises *incrementally* across
  mutation instead, so it binds the rule by agreement rather than by
  construction; `duplicate_keys_canonicalise_like_the_shared_owner` there
  is its leg of the same gate.
- `rust/tcl-lexer/src/ranges.rs` —
  `braced_var_name_end_follows_the_release_rule`;
  `rust/tcl-vm/tests/cross_version_vars_e2e.rs` —
  `subst_braced_var_close_rule_follows_the_emulated_release`,
  `unterminated_braced_var_raises_on_both_releases` and their
  tclsh-pinned sibling; `runtime/rust/src/subst.rs` —
  `braced_var_close_rule_follows_the_emulated_release`;
  `runtime/rust/src/builtins.rs` —
  `unterminated_braced_var_raises_missing_close_brace`.
- `rust/tcl-vm/tests/language_e2e.rs` —
  `zero_length_array_name_is_an_array_element` and
  `link_commands_reject_element_looking_names` (`split_element_ref`).
- `rust/tcl-spectcl/src/loader.rs` — `ArgRows::seal`, the single projection
  point rule 6 names; `rust/tcl-registry/src/spec.rs` —
  `available_arg_values_filters_the_declared_table`,
  `primary_synopsis_skips_a_form_the_floor_predates` and
  `sub_subcommand_resolution_honours_the_package_floor` for the request-time
  floor; `rust/tcl-registry/src/arity.rs` —
  `adjacent_windows_do_not_overlap_but_straddling_ones_do`;
  `rust/tcl-registry/tests/registry_sweep.rs` —
  `arity_window_gate_rejects_each_malformed_shape` (the shipped-spec
  side of the same invariant the pack loader only notices).
- `rust/tcl-compiler/src/analyser/diagnostics/version_gate.rs` —
  `the_highest_of_the_three_floors_wins` and
  `equal_floors_are_reported_in_precedence_order` (rule 7's two halves:
  the max, then the reporting tie-break), with
  `no_pack_overlay_leaves_every_floor_where_it_was` as the FN guard for
  a session that loads no packs.
- `rust/tcl-compiler/tests/differential_group.rs` — the command / word
  segmentation gate: `group_commands` against the shipping segmenter,
  command for command and word for word, over `samples/` and the Tcl
  9.0.4 library at three dialects and three nesting levels
  (`owner_matches_segmenter_over_corpora`), with tcllib behind
  `--ignored`. `rust/tcl-lexer/tests/differential_boundaries.rs` — the
  other half: `command_boundaries` against that owner
  (`scanner_agrees_with_owner_over_corpora`), plus
  `dialect_divergences_are_pinned` for the two axes the byte scanner is
  deliberately blind to. `make xtask-segmentation-drift` is the
  banned-spelling gate that keeps a *new* consumer from re-deriving
  either boundary privately — including by collecting C's parse-error
  messages into a private list instead of asking
  `tcl_lexer::first_parse_cut`.
- `runtime/rust/tests/parse_cut_agreement.rs` — the parse-error cut gate.
  The cut is applied twice on purpose: `first_parse_cut` answers it from
  source, for a compile front-end that needs the index of the command the
  clean prefix ends at, and `runtime/rust` answers it per command from the
  borrowed tree it has already built, for an evaluator that must not
  substitute a word of a command that does not parse. One shared driver
  was considered and rejected — it would make `runtime/rust` re-lex every
  command it evaluates, and its parse is infallible by design where the
  owner's returns an `Option`. This differential is what keeps the two
  applications one policy; it runs under `make runtime-rust-test`. It once
  pinned the close-quote weld (`"a"b`) as the one shape the two answered
  differently; #1828 closed that through
  `WordSpan::welded_after_close_quote`, and no divergence is pinned.

## Discoverability

- [design docs index](../README.md)
- [project-layout.md](project-layout.md) — the crate boundaries these
  ownership rules sit inside.
- [family-b-routing.md](../runtime/family-b-routing.md) — the runtime seam this
  crate layering serves.

The substitution observer receives the expression owner’s conditional-path
fact. Binding consumers join skipped and executed states rather than
interpreting lexical discovery as definite execution. Elimination reads the
SSA binding lineage to keep executable stores observed through fresh scalar-
analysis versions live; markers themselves remain without executable uses.

Value provenance uses the canonical lifted-call inventory to recognise the
first substitution’s variable head read before invocation. Only clobbers
belonging to that same host are undone for that operand; earlier invocations
and following statements retain invalidation. Type inference widens registry-clobbered versions independently of binding
and taint lineage. An unknown prior container contributes unknown elements
to later updates, preventing a stale class from surviving a handler. A narrow
straight-line proof retains executable type provenance for empty source-class
factories: registry manufacturer descriptors identify the empty declarations
and argument-free factories; any opaque invocation, binding transition,
nonempty class body or control edge withdraws the proof. The unchanged
homogeneous and mixed-class collection assertions gate this precision.

The internal SSA entry-binding adapter receives the compilation unit’s formal
parameters before allocating scalar value versions. The seeded-parameter
residual tests and unchanged first-store collection assertions gate this route.
