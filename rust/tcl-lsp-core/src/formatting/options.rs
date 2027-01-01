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
//! The formatter's options: one table of names, values and setters.
//!
//! The server reads editor settings with it, [`crate::config_ini`] the
//! `[formatting]` section, [`super::directives`] the comments in a file, and
//! the editor schema is checked against it. A field of [`FormatterConfig`]
//! without a row here doesn't compile in this module's tests.

use serde_json::{Map, Value, json};

use super::config::{
    Alignment, BooleanForm, DocstringStyle, DocstringTagStyle, FormatterConfig, IndentStyle,
    NumberAlignment,
};

/// Where a comment may set an option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionScope {
    /// For a whole file, or for a marked block.
    Anywhere,
    /// Only for a whole file: it says how the file ends or breaks its lines.
    File,
    /// Only for a marked block: no setting can change what a program says.
    Block,
}

/// The values of an option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionValue {
    /// A whole number between two bounds, both included.
    Integer(u64, Option<u64>),
    /// True or false.
    Boolean,
    /// One of these words.
    Choice(&'static [&'static str]),
}

/// One `tclLsp.formatting.*` option.
#[derive(Debug, Clone, Copy)]
pub struct FormatOption {
    /// The key in an INI file, and the field of [`FormatterConfig`].
    pub ini: &'static str,
    /// The editor setting, without `tclLsp.formatting.`.
    pub setting: &'static str,
    /// Where a comment may set it.
    pub scope: OptionScope,
    /// What it takes.
    pub value: OptionValue,
    /// The value `config` holds, spelled as the editor setting.
    pub get: fn(&FormatterConfig) -> Value,
    set: fn(&mut FormatterConfig, &Value),
}

/// An option, and a value it takes.
pub type FormatEntry = (&'static FormatOption, Value);

impl FormatOption {
    /// The option called `name`, in either spelling.
    #[must_use]
    pub fn named(name: &str) -> Option<&'static Self> {
        OPTIONS
            .iter()
            .find(|option| option.setting == name || option.ini == name)
    }

    /// The option and the value that `NAME=VALUE` gives.
    ///
    /// # Errors
    ///
    /// Says what is wrong with `entry`.
    pub fn read_entry(entry: &str) -> Result<FormatEntry, String> {
        let (name, text) = entry
            .split_once('=')
            .ok_or_else(|| format!("`{entry}` is not of the form name=value"))?;
        let option =
            Self::named(name).ok_or_else(|| format!("there is no formatting option `{name}`"))?;
        option
            .read_exact(text)
            .map(|value| (option, value))
            .ok_or_else(|| format!("`{name}` takes {}", option.expected()))
    }

    /// Take `value`, an editor setting. One of another type changes nothing.
    pub fn set(&self, config: &mut FormatterConfig, value: &Value) {
        (self.set)(config, value);
    }

    /// The setting that the INI text `text` stands for. A number may lie
    /// outside the bounds, and a word may be unknown.
    #[must_use]
    pub fn read_ini(&self, text: &str) -> Option<Value> {
        let text = text.trim();
        match self.value {
            OptionValue::Integer(..) => text.parse::<u64>().ok().map(Value::from),
            OptionValue::Boolean => crate::config_ini::parse_bool(text).map(Value::from),
            OptionValue::Choice(_) => (!text.is_empty()).then(|| Value::from(text)),
        }
    }

    /// [`Self::read_ini`], but only for a value the option has.
    #[must_use]
    pub fn read_exact(&self, text: &str) -> Option<Value> {
        let value = self.read_ini(text)?;
        let fits = match self.value {
            OptionValue::Integer(min, max) => value
                .as_u64()
                .is_some_and(|n| n >= min && max.is_none_or(|max| n <= max)),
            OptionValue::Boolean => true,
            OptionValue::Choice(words) => words.contains(&text),
        };
        fits.then_some(value)
    }

    /// The values of the option, for a message.
    #[must_use]
    pub fn expected(&self) -> String {
        match self.value {
            OptionValue::Integer(min, Some(max)) => format!("a number from {min} to {max}"),
            OptionValue::Integer(min, None) => format!("a number from {min}"),
            OptionValue::Boolean => "true or false".to_owned(),
            OptionValue::Choice(words) => words.join(", "),
        }
    }
}

/// Apply a `tclLsp.formatting` object to `config`. The older `lineLength`
/// stands for a missing `maxLineLength`.
pub fn apply_settings(settings: &Map<String, Value>, config: &mut FormatterConfig) {
    for option in OPTIONS
        .iter()
        .filter(|option| option.scope != OptionScope::Block)
    {
        let value = settings.get(option.setting).or_else(|| {
            (option.setting == "maxLineLength")
                .then(|| settings.get("lineLength"))
                .flatten()
        });
        if let Some(value) = value {
            option.set(config, value);
        }
    }
}

/// [`FormatOption::read_entry`] for a setting of a whole run.
///
/// # Errors
///
/// Says what is wrong with `entry`.
pub fn read_setting(entry: &str) -> Result<FormatEntry, String> {
    let (option, value) = FormatOption::read_entry(entry)?;
    if option.scope == OptionScope::Block {
        return Err(format!(
            "`{}` can stand only in a `# tcl-lsp: format-begin` comment",
            option.setting
        ));
    }
    Ok((option, value))
}

fn number(value: &Value, into: &mut usize, least: usize) {
    if let Some(number) = value.as_u64() {
        *into = usize::try_from(number).unwrap_or(0).max(least);
    }
}

fn boolean(value: &Value, into: &mut bool) {
    if let Some(on) = value.as_bool() {
        *into = on;
    }
}

fn word<T>(value: &Value, into: &mut T, parse: impl FnOnce(&str) -> T) {
    if let Some(text) = value.as_str() {
        *into = parse(text);
    }
}

const fn integer(
    (ini, setting): (&'static str, &'static str),
    (min, max): (u64, Option<u64>),
    get: fn(&FormatterConfig) -> Value,
    set: fn(&mut FormatterConfig, &Value),
) -> FormatOption {
    FormatOption {
        ini,
        setting,
        scope: OptionScope::Anywhere,
        value: OptionValue::Integer(min, max),
        get,
        set,
    }
}

const fn switch(
    (ini, setting): (&'static str, &'static str),
    get: fn(&FormatterConfig) -> Value,
    set: fn(&mut FormatterConfig, &Value),
) -> FormatOption {
    FormatOption {
        ini,
        setting,
        scope: OptionScope::Anywhere,
        value: OptionValue::Boolean,
        get,
        set,
    }
}

const fn choice(
    (ini, setting): (&'static str, &'static str),
    words: &'static [&'static str],
    get: fn(&FormatterConfig) -> Value,
    set: fn(&mut FormatterConfig, &Value),
) -> FormatOption {
    FormatOption {
        ini,
        setting,
        scope: OptionScope::Anywhere,
        value: OptionValue::Choice(words),
        get,
        set,
    }
}

const fn for_file(option: FormatOption) -> FormatOption {
    FormatOption {
        scope: OptionScope::File,
        ..option
    }
}

const fn for_block(option: FormatOption) -> FormatOption {
    FormatOption {
        scope: OptionScope::Block,
        ..option
    }
}

/// Every option.
pub const OPTIONS: &[FormatOption] = &[
    integer(
        ("indent_size", "indentSize"),
        (1, Some(16)),
        |c| json!(c.indent_size),
        |c, v| number(v, &mut c.indent_size, 1),
    ),
    choice(
        ("indent_style", "indentStyle"),
        &["spaces", "tabs"],
        |c| json!(c.indent_style.setting_name()),
        |c, v| {
            word(v, &mut c.indent_style, |text| {
                // registry-axis-ok: irreducible — an editor setting's word, not
                // a Tcl keyword; until never
                match text.to_ascii_lowercase().as_str() {
                    "tabs" | "tab" => IndentStyle::Tabs,
                    _ => IndentStyle::Spaces,
                }
            });
        },
    ),
    integer(
        ("continuation_indent", "continuationIndent"),
        (1, Some(16)),
        |c| json!(c.continuation_indent),
        |c, v| number(v, &mut c.continuation_indent, 0),
    ),
    // Only one style exists, so there is nothing to set.
    choice(
        ("brace_style", "braceStyle"),
        &["k_and_r"],
        |c| json!(c.brace_style.setting_name()),
        |_, _| {},
    ),
    switch(
        ("space_between_braces", "spaceBetweenBraces"),
        |c| json!(c.space_between_braces),
        |c, v| boolean(v, &mut c.space_between_braces),
    ),
    integer(
        ("max_line_length", "maxLineLength"),
        (40, None),
        |c| json!(c.max_line_length),
        |c, v| number(v, &mut c.max_line_length, 1),
    ),
    integer(
        ("goal_line_length", "goalLineLength"),
        (40, None),
        |c| json!(c.goal_line_length),
        |c, v| number(v, &mut c.goal_line_length, 1),
    ),
    switch(
        ("space_after_comment_hash", "spaceAfterCommentHash"),
        |c| json!(c.space_after_comment_hash),
        |c, v| boolean(v, &mut c.space_after_comment_hash),
    ),
    switch(
        ("trim_trailing_whitespace", "trimTrailingWhitespace"),
        |c| json!(c.trim_trailing_whitespace),
        |c, v| boolean(v, &mut c.trim_trailing_whitespace),
    ),
    switch(
        ("enforce_braced_variables", "enforceBracedVariables"),
        |c| json!(c.enforce_braced_variables),
        |c, v| boolean(v, &mut c.enforce_braced_variables),
    ),
    switch(
        ("enforce_braced_expr", "enforceBracedExpr"),
        |c| json!(c.enforce_braced_expr),
        |c, v| boolean(v, &mut c.enforce_braced_expr),
    ),
    switch(
        ("align_comments_to_code", "alignCommentsToCode"),
        |c| json!(c.align_comments_to_code),
        |c, v| boolean(v, &mut c.align_comments_to_code),
    ),
    for_file(choice(
        ("line_ending", "lineEnding"),
        &["auto", "lf", "crlf", "cr"],
        |c| {
            json!(match c.line_ending.as_str() {
                "\n" => "lf",
                "\r\n" => "crlf",
                "\r" => "cr",
                other => other,
            })
        },
        |c, v| {
            word(v, &mut c.line_ending, |text| {
                match text.to_ascii_lowercase().as_str() {
                    "crlf" => "\r\n".to_owned(),
                    "cr" => "\r".to_owned(),
                    "lf" => "\n".to_owned(),
                    // `auto` is resolved against the document; any other
                    // value is itself the line ending.
                    other => other.to_owned(),
                }
            });
        },
    )),
    for_file(switch(
        ("ensure_final_newline", "ensureFinalNewline"),
        |c| json!(c.ensure_final_newline),
        |c, v| boolean(v, &mut c.ensure_final_newline),
    )),
    switch(
        ("expand_single_line_bodies", "expandSingleLineBodies"),
        |c| json!(c.expand_single_line_bodies),
        |c, v| boolean(v, &mut c.expand_single_line_bodies),
    ),
    integer(
        (
            "min_body_commands_for_expansion",
            "minBodyCommandsForExpansion",
        ),
        (1, None),
        |c| json!(c.min_body_commands_for_expansion),
        |c, v| number(v, &mut c.min_body_commands_for_expansion, 1),
    ),
    switch(
        (
            "replace_semicolons_with_newlines",
            "replaceSemicolonsWithNewlines",
        ),
        |c| json!(c.replace_semicolons_with_newlines),
        |c, v| boolean(v, &mut c.replace_semicolons_with_newlines),
    ),
    integer(
        ("blank_lines_between_procs", "blankLinesBetweenProcs"),
        (0, Some(5)),
        |c| json!(c.blank_lines_between_procs),
        |c, v| number(v, &mut c.blank_lines_between_procs, 0),
    ),
    integer(
        ("blank_lines_between_blocks", "blankLinesBetweenBlocks"),
        (0, Some(5)),
        |c| json!(c.blank_lines_between_blocks),
        |c, v| number(v, &mut c.blank_lines_between_blocks, 0),
    ),
    integer(
        ("max_consecutive_blank_lines", "maxConsecutiveBlankLines"),
        (1, Some(10)),
        |c| json!(c.max_consecutive_blank_lines),
        |c, v| number(v, &mut c.max_consecutive_blank_lines, 0),
    ),
    choice(
        ("alignment", "alignment"),
        &["collapse", "preserve", "align"],
        |c| json!(c.alignment.setting_name()),
        |c, v| word(v, &mut c.alignment, Alignment::parse),
    ),
    integer(
        ("alignment_min_rows", "alignmentMinRows"),
        (2, Some(20)),
        |c| json!(c.alignment_min_rows),
        |c, v| number(v, &mut c.alignment_min_rows, 2),
    ),
    integer(
        ("alignment_majority", "alignmentMajority"),
        (50, Some(99)),
        |c| json!(c.alignment_majority),
        |c, v| {
            number(v, &mut c.alignment_majority, 50);
            c.alignment_majority = c.alignment_majority.min(99);
        },
    ),
    integer(
        ("alignment_max_gap", "alignmentMaxGap"),
        (1, Some(40)),
        |c| json!(c.alignment_max_gap),
        |c, v| number(v, &mut c.alignment_max_gap, 1),
    ),
    integer(
        ("alignment_max_widen", "alignmentMaxWiden"),
        (0, Some(200)),
        |c| json!(c.alignment_max_widen),
        |c, v| number(v, &mut c.alignment_max_widen, 0),
    ),
    integer(
        ("alignment_number_rows", "alignmentNumberRows"),
        (0, Some(100)),
        |c| json!(c.alignment_number_rows),
        |c, v| number(v, &mut c.alignment_number_rows, 0),
    ),
    choice(
        ("alignment_numbers", "alignmentNumbers"),
        &["auto", "left", "right", "decimal"],
        |c| json!(c.alignment_numbers.setting_name()),
        |c, v| word(v, &mut c.alignment_numbers, NumberAlignment::parse),
    ),
    switch(
        ("alignment_headings", "alignmentHeadings"),
        |c| json!(c.alignment_headings),
        |c, v| boolean(v, &mut c.alignment_headings),
    ),
    switch(
        ("alignment_comments", "alignmentComments"),
        |c| json!(c.alignment_comments),
        |c, v| boolean(v, &mut c.alignment_comments),
    ),
    switch(
        ("alignment_continuations", "alignmentContinuations"),
        |c| json!(c.alignment_continuations),
        |c, v| boolean(v, &mut c.alignment_continuations),
    ),
    for_block(switch(
        ("alignment_braced", "alignmentBraced"),
        |c| json!(c.alignment_braced),
        |c, v| boolean(v, &mut c.alignment_braced),
    )),
    choice(
        ("docstring_style", "docstringStyle"),
        // registry-axis-ok: irreducible — spellings of an editor setting, not
        // Tcl keywords; until never
        &["preceding", "body", "none"],
        |c| json!(c.docstring_style.setting_name()),
        |c, v| word(v, &mut c.docstring_style, DocstringStyle::parse),
    ),
    choice(
        ("docstring_tag_style", "docstringTagStyle"),
        &["doxygen", "plain", "none"],
        |c| json!(c.docstring_tag_style.setting_name()),
        |c, v| word(v, &mut c.docstring_tag_style, DocstringTagStyle::parse),
    ),
    switch(
        ("docstring_decoration", "docstringDecoration"),
        |c| json!(c.docstring_decoration),
        |c, v| boolean(v, &mut c.docstring_decoration),
    ),
    choice(
        ("docstring_decoration_char", "docstringDecorationChar"),
        &[".", "-", "=", "*", "~"],
        |c| json!(c.docstring_decoration_char.to_string()),
        |c, v| {
            if let Some(first) = v.as_str().and_then(|text| text.chars().next()) {
                c.docstring_decoration_char = first;
            }
        },
    ),
    integer(
        ("docstring_decoration_width", "docstringDecorationWidth"),
        (20, Some(120)),
        |c| json!(c.docstring_decoration_width),
        |c, v| number(v, &mut c.docstring_decoration_width, 0),
    ),
    switch(
        ("expand_abbreviations", "expandAbbreviations"),
        |c| json!(c.expand_abbreviations),
        |c, v| boolean(v, &mut c.expand_abbreviations),
    ),
    choice(
        ("boolean_form", "booleanForm"),
        &["true/false", "yes/no", "on/off", "0/1", "preserve"],
        |c| json!(c.boolean_form.setting_name()),
        |c, v| word(v, &mut c.boolean_form, BooleanForm::parse),
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of the fields, in the order of the struct. A field that a
    /// user can't set is named here with the reason it has no option.
    macro_rules! fields {
        ($config:expr; options: $($option:ident),* ; others: $($other:ident),* $(,)?) => {{
            let FormatterConfig { $($option: _,)* $($other: _,)* } = $config;
            vec![$(stringify!($option)),*]
        }};
    }

    /// A new field of `FormatterConfig` doesn't compile here until it is
    /// listed, and fails until it has an option.
    #[test]
    fn every_field_has_an_option() {
        let mut fields = fields!(FormatterConfig::default();
            options:
                indent_size, indent_style, continuation_indent, brace_style,
                space_between_braces, max_line_length, goal_line_length,
                space_after_comment_hash, trim_trailing_whitespace,
                enforce_braced_variables, enforce_braced_expr,
                align_comments_to_code, line_ending, ensure_final_newline,
                expand_single_line_bodies, min_body_commands_for_expansion,
                replace_semicolons_with_newlines, blank_lines_between_procs,
                blank_lines_between_blocks, max_consecutive_blank_lines,
                docstring_style, docstring_tag_style, docstring_decoration,
                docstring_decoration_char, docstring_decoration_width,
                expand_abbreviations, boolean_form, alignment,
                alignment_min_rows, alignment_majority, alignment_max_gap,
                alignment_max_widen, alignment_number_rows, alignment_numbers,
                alignment_headings, alignment_comments,
                alignment_continuations, alignment_braced;
            // The dialect, where a block with its own indentation began, and
            // whether its comment asked for columns.
            others: profile, target_range_override, indent_base, alignment_marked,
        );
        let mut options: Vec<_> = OPTIONS.iter().map(|option| option.ini).collect();
        fields.sort_unstable();
        options.sort_unstable();
        assert_eq!(options, fields);
    }

    /// Some other value of `option` than its default, as text.
    fn other_value(option: &FormatOption) -> Option<String> {
        let default = (option.get)(&FormatterConfig::default());
        match option.value {
            OptionValue::Integer(min, _) => [min, min + 1]
                .into_iter()
                .find(|n| default != json!(n))
                .map(|n| n.to_string()),
            OptionValue::Boolean => Some((default == json!(false)).to_string()),
            OptionValue::Choice(words) => words
                .iter()
                .find(|word| default != json!(word))
                .map(|word| (*word).to_owned()),
        }
    }

    #[test]
    fn every_option_is_read_from_a_setting_an_ini_file_and_a_comment() {
        for option in OPTIONS {
            // `k_and_r` is the only brace style.
            let Some(text) = other_value(option) else {
                assert_eq!(option.ini, "brace_style");
                continue;
            };
            let value = option.read_exact(&text).expect(option.ini);
            if option.scope == OptionScope::Block {
                assert!(read_setting(&format!("{}={text}", option.ini)).is_err());
                continue;
            }

            let mut from_setting = FormatterConfig::default();
            let settings = Map::from_iter([(option.setting.to_owned(), value.clone())]);
            apply_settings(&settings, &mut from_setting);
            assert_ne!(from_setting, FormatterConfig::default(), "{}", option.ini);
            assert_eq!((option.get)(&from_setting), value, "{}", option.ini);

            let ini = format!("[formatting]\n{} = {text}\n", option.ini);
            let read =
                crate::config_ini::settings_from_ini(&ini, crate::config_ini::Layer::Project);
            assert_eq!(read["formatting"][option.setting], value, "{}", option.ini);

            for name in [option.setting, option.ini] {
                let source = format!("# tcl-lsp: format {name}={text}\n");
                let config = FormatterConfig::default();
                let from_comment = super::super::directives::file_config(&source, &config);
                assert_eq!(*from_comment, from_setting, "{name}");
            }
        }
    }

    #[test]
    fn a_comment_takes_only_the_values_of_the_option() {
        for (name, good, bad) in [
            ("indentSize", "2", "0"),
            ("indent_size", "16", "17"),
            ("maxLineLength", "40", "39"),
            ("maxLineLength", "400", "-1"),
            ("lineEnding", "crlf", "dos"),
            ("booleanForm", "yes/no", "maybe"),
            ("trimTrailingWhitespace", "off", "never"),
        ] {
            let option = FormatOption::named(name).expect(name);
            assert!(option.read_exact(good).is_some(), "{name}={good}");
            assert!(option.read_exact(bad).is_none(), "{name}={bad}");
        }
        assert!(FormatOption::named("indentsize").is_none());
    }

    #[test]
    fn the_older_line_length_stands_for_a_missing_limit() {
        let mut config = FormatterConfig::default();
        let old = json!({"lineLength": 90});
        apply_settings(old.as_object().expect("object"), &mut config);
        assert_eq!(config.max_line_length, 90);
        let both = json!({"lineLength": 90, "maxLineLength": 70});
        apply_settings(both.as_object().expect("object"), &mut config);
        assert_eq!(config.max_line_length, 70);
    }
}
