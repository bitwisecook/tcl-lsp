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

use tcl_registry::prelude::*;

/// The `html` package (tcllib `html` 1.6). Every command mirrors the real

/// `proc ::html::…` signature in `modules/html/html.tcl`: arities and

/// synopses come straight from the definitions, and the lifecycle records the

/// html-package release that introduced the later additions

/// (`css`/`js`/`css-clear`/`js-clear`/`doctype`, all html 1.4).

const HTML_CMDS: &[HtmlRow] = &[
    (
        "html::author",
        Arity::exact(1),
        &["html::author author"],
        "Set the author name for the document, included as a comment in the head section. Side effect only.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::bodyTag",
        Arity::any(),
        &["html::bodyTag ?key value ...?"],
        "Generate a <body> tag, using any accumulated body tag parameters plus the given key/value pairs. Takes zero or more arguments.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::cell",
        Arity::new(2, 3),
        &["html::cell param value ?tag?"],
        "Generate a table cell (a td or th element, defaulting to td) wrapping value, with the given tag parameters.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::checkbox",
        Arity::exact(2),
        &["html::checkbox name value"],
        "Generate a checkbox form element with the specified name and value.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::checkSet",
        Arity::exact(3),
        &["html::checkSet key sep list"],
        "Generate a set of checkbox form elements and associated labels from a list of value/label pairs, separated by sep.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::checkValue",
        Arity::new(1, 2),
        &["html::checkValue name ?value?"],
        "Generate the name=name value=value for a checkbox form element, marking it checked when the current form value matches (value defaults to 1).",
        TclType::String,
        false,
        None,
    ),
    (
        "html::closeTag",
        Arity::exact(0),
        &["html::closeTag"],
        "Pop a tag off the stack created by ::html::openTag and generate the corresponding close tag (e.g., </body>).",
        TclType::String,
        false,
        None,
    ),
    (
        "html::css",
        Arity::exact(1),
        &["html::css href"],
        "Register a link to an external stylesheet (href) for inclusion in the head section. Side effect only.",
        TclType::String,
        false,
        Some("1.4"),
    ),
    (
        "html::css-clear",
        Arity::exact(0),
        &["html::css-clear"],
        "Clear the accumulated set of stylesheet references registered with ::html::css.",
        TclType::String,
        false,
        Some("1.4"),
    ),
    (
        "html::default",
        Arity::new(1, 2),
        &["html::default key ?param?"],
        "Return the parameter string for a form element, merging in any default value previously registered for key.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::description",
        Arity::exact(1),
        &["html::description description"],
        "Set the description meta tag for the document head. Side effect only.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::doctype",
        Arity::exact(1),
        &["html::doctype id"],
        "Build the standard DOCTYPE declaration string for the well-known document-type id (e.g. HTML401, XHTML1-STRICT).",
        TclType::String,
        true,
        Some("1.4"),
    ),
    (
        "html::end",
        Arity::exact(0),
        &["html::end"],
        "Pop all open tags from the stack and generate the corresponding close HTML tags, (e.g., </body></html>).",
        TclType::String,
        false,
        None,
    ),
    (
        "html::eval",
        Arity::any(),
        &["html::eval arg ?arg ...?"],
        "Evaluate the arguments as a Tcl script in the caller's context, the way the built-in eval does; used inside html templates.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::extractParam",
        Arity::new(2, 3),
        &["html::extractParam param key ?varName?"],
        "Extract the value of key from an HTML parameter string; stores it in varName (returning 1/0) when given, otherwise returns the value.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::font",
        Arity::any(),
        &["html::font ?key value ...?"],
        "Generate a standard <font> tag from the given key/value parameter pairs. Takes zero or more arguments.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::for",
        Arity::exact(4),
        &["html::for start test next body"],
        "Like the built-in Tcl for control structure, but the body is substituted (not evaluated as a script) and the result appended to the page.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::foreach",
        Arity::at_least(2),
        &["html::foreach varlist list ?varlist list ...? body"],
        "Like the built-in Tcl foreach control structure, but the body is substituted (not evaluated as a script) and the result appended to the page.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::formValue",
        Arity::new(1, 2),
        &["html::formValue name ?defvalue?"],
        "Return the current value for the named form element (from the query data), or defvalue if it is not set.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::getFormInfo",
        Arity::any(),
        &["html::getFormInfo ?pattern ...?"],
        "Generate hidden fields capturing the current form values whose names match the given patterns (all values when no pattern is given).",
        TclType::String,
        false,
        None,
    ),
    (
        "html::getTitle",
        Arity::exact(0),
        &["html::getTitle"],
        "Return the title string, without the surrounding title tag, set with a previous call to ::html::title.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::h",
        Arity::new(2, 3),
        &["html::h level string ?param?"],
        "Generate a heading element of the given level (1-6) wrapping string, with optional tag parameters.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::h1",
        Arity::new(1, 2),
        &["html::h1 string ?param?"],
        "Generate an <h1> heading element wrapping string, with optional tag parameters.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::h2",
        Arity::new(1, 2),
        &["html::h2 string ?param?"],
        "Generate an <h2> heading element wrapping string, with optional tag parameters.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::h3",
        Arity::new(1, 2),
        &["html::h3 string ?param?"],
        "Generate an <h3> heading element wrapping string, with optional tag parameters.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::h4",
        Arity::new(1, 2),
        &["html::h4 string ?param?"],
        "Generate an <h4> heading element wrapping string, with optional tag parameters.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::h5",
        Arity::new(1, 2),
        &["html::h5 string ?param?"],
        "Generate an <h5> heading element wrapping string, with optional tag parameters.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::h6",
        Arity::new(1, 2),
        &["html::h6 string ?param?"],
        "Generate an <h6> heading element wrapping string, with optional tag parameters.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::hdrRow",
        Arity::any(),
        &["html::hdrRow ?value ...?"],
        "Generate a table header row, including tr and th tags, from the given values. Takes zero or more arguments.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::head",
        Arity::exact(1),
        &["html::head title"],
        "Generate the head section that includes the page title and any registered meta/link tags.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::headTag",
        Arity::exact(1),
        &["html::headTag string"],
        "Save a tag for inclusion in the head section generated by ::html::head.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::if",
        Arity::at_least(2),
        &["html::if test body ?elseif test body ...? ?else body?"],
        "Like the built-in Tcl if control structure, but each body is substituted (not evaluated as a script) and the result appended to the page.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::init",
        Arity::new(0, 1),
        &["html::init ?nvlist?"],
        "(Re)initialise the html package's page state, optionally seeding the default parameter array from a name/value list.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::js",
        Arity::exact(1),
        &["html::js href"],
        "Register a link to an external JavaScript file (href) for inclusion in the head section. Side effect only.",
        TclType::String,
        false,
        Some("1.4"),
    ),
    (
        "html::js-clear",
        Arity::exact(0),
        &["html::js-clear"],
        "Clear the accumulated set of JavaScript references registered with ::html::js.",
        TclType::String,
        false,
        Some("1.4"),
    ),
    (
        "html::keywords",
        Arity::any(),
        &["html::keywords ?keyword ...?"],
        "Set the keywords meta tag for the document head. Side effect only. Takes zero or more arguments.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::mailto",
        Arity::new(1, 2),
        &["html::mailto email ?subject?"],
        "Generate a mailto: hyperlink for the given email address, with an optional pre-filled subject.",
        TclType::String,
        true,
        None,
    ),
    (
        "html::meta",
        Arity::any(),
        &["html::meta ?key value ...?"],
        "Compatibility alias for html::meta_name: register a name/content meta tag for the head section. Side effect only.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::meta_charset",
        Arity::exact(1),
        &["html::meta_charset charset"],
        "Register a charset meta tag for the head section. Side effect only.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::meta_equiv",
        Arity::any(),
        &["html::meta_equiv ?key value ...?"],
        "Register an http-equiv meta tag for the head section. Side effect only.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::meta_name",
        Arity::any(),
        &["html::meta_name ?key value ...?"],
        "Register a name/content meta tag for the head section. Side effect only.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::minorList",
        Arity::new(1, 2),
        &["html::minorList list ?ordered?"],
        "Generate an unordered (or, when ordered is false, ordered) list of hyperlinks from a list of label/URL pairs.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::minorMenu",
        Arity::new(1, 2),
        &["html::minorMenu list ?sep?"],
        "Generate a horizontal menu of hyperlinks from a list of label/URL pairs, joined by sep (default \" | \").",
        TclType::String,
        false,
        None,
    ),
    (
        "html::nl2br",
        Arity::exact(1),
        &["html::nl2br string"],
        "Replace all line-endings in the string with a <br> tag and return the modified text.",
        TclType::String,
        true,
        None,
    ),
    (
        "html::openTag",
        Arity::new(1, 2),
        &["html::openTag tag ?param?"],
        "Push tag onto the open-tag stack and generate its opening tag with the given parameters; balanced by ::html::closeTag.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::paramRow",
        Arity::new(1, 3),
        &["html::paramRow list ?rparam? ?cparam?"],
        "Generate a table row from a list of cell values, with optional row (rparam) and cell (cparam) tag parameters.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::passwordInput",
        Arity::new(0, 1),
        &["html::passwordInput ?name?"],
        "Generate an input form tag with type password (name defaults to \"password\").",
        TclType::String,
        false,
        None,
    ),
    (
        "html::passwordInputRow",
        Arity::new(1, 2),
        &["html::passwordInputRow label ?name?"],
        "Generate a password input form tag formatted into a table row with an associated label (name defaults to \"password\").",
        TclType::String,
        false,
        None,
    ),
    (
        "html::quoteFormValue",
        Arity::exact(1),
        &["html::quoteFormValue value"],
        "Quote special characters in value by replacing them with HTML entities for quotes, ampersand, and angle brackets.",
        TclType::String,
        true,
        None,
    ),
    (
        "html::radioSet",
        Arity::new(3, 4),
        &["html::radioSet key sep list ?defaultSelection?"],
        "Generate a set of input tags of type radio and an associated text label from a list of value/label pairs.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::radioValue",
        Arity::new(2, 3),
        &["html::radioValue name value ?defaultSelection?"],
        "Generate the name=name value=value for a radio form element, marking it checked when it matches the default selection.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::refresh",
        Arity::new(1, 2),
        &["html::refresh content ?url?"],
        "Register a refresh meta tag that reloads after content seconds, optionally redirecting to url. Side effect only.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::row",
        Arity::any(),
        &["html::row ?value ...?"],
        "Generate a table row, including tr and td tags, from the given values. Takes zero or more arguments.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::select",
        Arity::new(3, 4),
        &["html::select name param choices ?current?"],
        "Generate a <select> form element from a list of value/label choices, marking current as selected.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::selectPlain",
        Arity::new(3, 4),
        &["html::selectPlain name param choices ?current?"],
        "Generate a <select> form element from a plain list of choices (used as both value and label), marking current as selected.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::set",
        Arity::exact(2),
        &["html::set var val"],
        "Like the built-in Tcl set command: assign val to the variable var in the caller's context; used inside html templates.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::submit",
        Arity::new(1, 3),
        &["html::submit label ?name? ?title?"],
        "Generate a submit button with the given label (name defaults to \"submit\", with an optional title attribute).",
        TclType::String,
        false,
        None,
    ),
    (
        "html::tableFromArray",
        Arity::new(1, 3),
        &["html::tableFromArray arrname ?param? ?pat?"],
        "Generate a two-column table of the key/value pairs of the named array whose keys match pat, with optional table parameters.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::tableFromList",
        Arity::new(1, 2),
        &["html::tableFromList querylist ?param?"],
        "Generate a two-column table from a name/value list, with optional table parameters.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::tagParam",
        Arity::new(1, 2),
        &["html::tagParam tag ?param?"],
        "Return the parameter string for tag, merging in any default parameters previously registered for that tag.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::textarea",
        Arity::new(1, 3),
        &["html::textarea name ?param? ?current?"],
        "Generate a <textarea> form element with the given name, tag parameters, and current contents.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::textInput",
        Arity::at_least(1),
        &["html::textInput name ?value? ?key value ...?"],
        "Generate an input form tag with type text, with an optional initial value and extra tag parameters.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::textInputRow",
        Arity::at_least(2),
        &["html::textInputRow label name ?value? ?key value ...?"],
        "Generate a text input form tag formatted into a table row with an associated label.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::title",
        Arity::exact(1),
        &["html::title title"],
        "Set the document title, generated inside the head section by ::html::head. Side effect only.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::urlParent",
        Arity::exact(1),
        &["html::urlParent url"],
        "Return the parent URL of url (the URL with its last path component removed).",
        TclType::String,
        true,
        None,
    ),
    (
        "html::varEmpty",
        Arity::exact(1),
        &["html::varEmpty name"],
        "Return 1 if the named variable either does not exist or has the empty string for its value, and 0 otherwise.",
        TclType::Boolean,
        false,
        None,
    ),
    (
        "html::while",
        Arity::exact(2),
        &["html::while test body"],
        "Like the built-in Tcl while control structure, but the body is substituted (not evaluated as a script) and the result appended to the page.",
        TclType::String,
        false,
        None,
    ),
    (
        "html::wrapTag",
        Arity::at_least(1),
        &["html::wrapTag tag ?text? ?key value ...?"],
        "Generate a balanced element: an opening tag (with the given parameters) around text and the matching close tag.",
        TclType::String,
        false,
        None,
    ),
];

/// Build command specs for the `html` package from its table.

fn html_rows(table: &'static [HtmlRow]) -> Vec<CommandSpec> {
    table
        .iter()
        .map(
            |&(name, arity, synopsis, summary, return_type, pure, introduced)| CommandSpec {
                name,
                arity,
                return_type: Some(return_type),
                hover: Some(HoverSnippet::brief(
                    summary,
                    synopsis,
                    "tcllib html package",
                )),
                tcllib_package: Some("html"),
                required_package: Some("html"),
                lifecycle: Lifecycle {
                    introduced,
                    ..Lifecycle::UNSPECIFIED
                },
                semantics: if pure {
                    SemanticsDeclaration::Declared(
                        &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
                    )
                } else {
                    SemanticsDeclaration::Inherited
                },
                ..CommandSpec::DEFAULT
            },
        )
        .collect()
}

/// A row in the `html` package command table: name, arity, synopsis,

/// summary, return type, purity (side-effect-free), and the html-package

/// version that introduced the command (`None` = present in every modelled

/// release).

///

/// The `html` table is modelled richer than the shared 4-tuple [`Row`]

/// because the package mixes pure string transformers (`quoteFormValue`,

/// `nl2br`, `doctype`, …) with state-accumulating generators (`head`,

/// `bodyTag`, `openTag`, …) and carries a handful of version-gated commands

/// (`css`/`js`/`doctype`, new in html 1.4), and every

/// command's real arity and synopsis is needed here rather than a partial set.

type HtmlRow = (
    &'static str,
    Arity,
    &'static [&'static str],
    &'static str,
    TclType,
    bool,
    Option<&'static str>,
);

pub fn specs() -> Vec<CommandSpec> {
    html_rows(HTML_CMDS)
}
