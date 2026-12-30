//! The braced spelling of an expression or script written without braces.
//!
//! Tcl substitutes an unbraced word once before `expr`, `if` or `eval` reads
//! it. The braced spelling holds the text that command would have read, with
//! each `$` and `[…]` left for the command itself: backslashes are decoded and
//! the word's own quotes are gone.

use tcl_dialect::DialectProfile;
use tcl_lexer::word_parts::{SubstFlags, WordPart, decompose_spanned};
use tcl_lexer::{LexerConfig, Span, TokenType};
use tcl_registry::{ArgRole, CommandRegistry};
use tcl_syntax::expr::ExprNode;

use crate::segmenter::WordFragment;

/// The whole written span of the word `fragments` make up, its closing quote,
/// brace or bracket included. `None` without fragments or without a closer.
#[must_use]
pub fn written_span(fragments: &[WordFragment], source: &str, config: LexerConfig) -> Option<Span> {
    let start = fragments.first()?.token.span.start();
    if source.as_bytes().get(start as usize) == Some(&b'"') {
        let close = tcl_lexer::close_quote_offset(source, start as usize, config)?;
        return Some(Span::new(start, u32::try_from(close).ok()? + 1));
    }
    crate::segmenter::written_word_span(fragments, source)
}

/// The text of one written word after its own quoting and backslashes, with
/// its substitutions as written, and the offset in it of each substitution.
/// `None` where no such text exists.
fn substituted_text(word: &str, config: LexerConfig) -> Option<(String, Vec<usize>)> {
    if let Some(braced) = word.strip_prefix('{') {
        let text = braced.strip_suffix('}')?;
        return Some((text.to_owned(), Vec::new()));
    }
    let content = match word.strip_prefix('"') {
        Some(quoted) => quoted.strip_suffix('"')?,
        None => word,
    };
    let mut text = String::with_capacity(content.len());
    let mut substitutions = Vec::new();
    let mut after_name = false;
    for part in decompose_spanned(content.as_bytes(), SubstFlags::default(), config) {
        let written = content.get(part.start..part.end)?;
        match &part.part {
            WordPart::Text(decoded) => {
                let decoded = std::str::from_utf8(decoded).ok()?;
                // `$x\x41` must not become `$xA`.
                if after_name && written.starts_with('\\') {
                    return None;
                }
                text.push_str(decoded);
                after_name = false;
            }
            WordPart::Variable(_) => {
                substitutions.push(text.len());
                text.push_str(written);
                after_name = !written.ends_with(['}', ')']);
            }
            WordPart::Command(_) => {
                substitutions.push(text.len());
                text.push_str(written);
                after_name = false;
            }
            WordPart::ParseError(_) => return None,
        }
    }
    Some((text, substitutions))
}

/// Whether `{text}` is one word that reads back as `text`, with a
/// backslash-newline read as the space it is in either form.
#[must_use]
pub fn fits_in_braces(text: &str) -> bool {
    tcl_syntax::list::brace_quotable(&text.replace("\\\r\n", " ").replace("\\\n", " "))
}

/// The braced spelling of a script written as the unbraced `word`. `None`
/// where the script needs the round of substitution that braces take away:
///
/// * a whole command name is a substitution: `eval "$c"` runs the script `c`
///   holds, and `eval {$c}` a command of that name;
/// * a substitution is inside braces that nothing evaluates in this frame:
///   `eval "puts {$x}"`.
#[must_use]
pub fn braced_script(
    word: &str,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> Option<String> {
    let (text, substitutions) = substituted_text(word, config)?;
    if !substitutes_itself(&text, &substitutions, registry, config) {
        return None;
    }
    if fits_in_braces(&text) {
        return Some(format!("{{{text}}}"));
    }
    // The script reads a brace the same with its backslash: `return \}`.
    let written = word.trim_matches('"');
    let plain = written.replace("\\{", "").replace("\\}", "");
    (!plain.contains(['\\', '{', '}']) && fits_in_braces(written)).then(|| format!("{{{written}}}"))
}

/// Whether the script `text` substitutes at each of `offsets` when it runs.
fn substitutes_itself(
    text: &str,
    offsets: &[usize],
    registry: &CommandRegistry,
    config: LexerConfig,
) -> bool {
    let commands = crate::segmenter::segment_commands_with_offset_and_config(text, 0, config);
    commands.iter().all(|command| {
        let name = command.word_fragments.first().map(Vec::as_slice);
        if let Some([only]) = name
            && matches!(only.token.kind, TokenType::Var | TokenType::Cmd)
            && offsets.contains(&(only.token.span.start() as usize))
        {
            return false;
        }
        let args: Vec<&str> = command.args().iter().map(AsRef::as_ref).collect();
        let bodies = registry.plain_body_arg_indices(command.name(), &args);
        let expressions = registry.arg_indices_for_role(command.name(), &args, ArgRole::Expr);
        command
            .word_fragments
            .iter()
            .skip(1)
            .enumerate()
            .all(|(index, word)| {
                let [only] = word.as_slice() else {
                    return true;
                };
                if only.token.kind != TokenType::Str || expressions.contains(&index) {
                    return true;
                }
                let Some(span) = written_span(word, text, config) else {
                    return false;
                };
                let inside: Vec<usize> = offsets
                    .iter()
                    .filter(|at| span.as_range().contains(at))
                    .map(|at| at - span.start() as usize - 1)
                    .collect();
                inside.is_empty()
                    || bodies.contains(&index)
                        && text
                            .get(span.start() as usize + 1..span.end() as usize - 1)
                            .is_some_and(|body| substitutes_itself(body, &inside, registry, config))
            })
    })
}

/// The braced spelling of the expression written as `words`, with the source
/// between two words kept. `None` where the braced text is no expression, or
/// where a quoted word of several holds more than one operand:
/// `expr "1 + 1" * 2` is `1 + 1 * 2`, not a product with a string. Also
/// `None` for an `expr` (*`whole`*) of one substitution: `expr $e` computes the
/// expression `e` holds, and `expr {$e}` returns its text.
#[must_use]
pub fn braced_expression(
    source: &str,
    words: &[Span],
    whole: bool,
    config: LexerConfig,
    profile: Option<&DialectProfile>,
) -> Option<String> {
    let parse = |text: &str| crate::parse_expr_for_profile(text, profile);
    let mut text = String::new();
    let mut end = None;
    for span in words {
        let word = source.get(span.as_range())?;
        if let Some(end) = end {
            text.push_str(source.get(end..span.start() as usize)?);
        }
        end = Some(span.end() as usize);
        let (value, substitutions) = substituted_text(word, config)?;
        if substitutions
            .iter()
            .any(|at| is_inside_braces(&value[..*at]))
        {
            return None;
        }
        if words.len() > 1 && word.starts_with(['"', '{']) {
            if !is_one_operand(&parse(value.trim())) {
                return None;
            }
            text.push_str(word);
        } else {
            text.push_str(&value);
        }
    }
    let runs = match parse(text.trim()) {
        ExprNode::Raw { .. } => false,
        ExprNode::Var { .. } | ExprNode::Command { .. } => !whole,
        _ => true,
    };
    (runs && fits_in_braces(&text)).then(|| format!("{{{text}}}"))
}

/// Whether an expression that starts with `before` is inside a braced operand,
/// which `expr` doesn't substitute: `if "{$x} eq {abc}"`.
fn is_inside_braces(before: &str) -> bool {
    let mut depth = 0_i32;
    let mut escaped = false;
    for byte in before.bytes() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
    }
    depth > 0
}

/// Whether a word of an expression supplies one operand. Text that is no
/// expression (`"a b"`) made the unbraced form fail, so it counts as one.
fn is_one_operand(node: &ExprNode) -> bool {
    !matches!(
        node,
        ExprNode::Binary { .. }
            | ExprNode::Unary { .. }
            | ExprNode::Ternary { .. }
            | ExprNode::Call { .. }
    )
}
