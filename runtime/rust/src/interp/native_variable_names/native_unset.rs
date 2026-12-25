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

//! Unset retains the selected physical receiver and original reporting operands.

use super::{
    Code, Interp, NativeVariableNameLookupPurpose, OriginalCVariableCapture, TclObj, ValueError,
    ValueOps,
};
use tcl_syntax::naming::{
    NativeVariableDiagnosticReason as Reason, NativeVariableFailureSite as Site,
    NativeVariableInputForm as Input,
};

struct UnsetFrame {
    level: usize,
    original: std::rc::Weak<()>,
}

impl UnsetFrame {
    fn capture(interpreter: &Interp) -> Self {
        let frames = interpreter.frames.borrow();
        Self {
            level: frames.current_level(),
            original: frames.current_activation_owner(),
        }
    }

    fn check(&self, interpreter: &Interp) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        let frames = interpreter.frames.borrow();
        let current = frames.current_level() == self.level
            && self.original.strong_count() != 0
            && self.original.ptr_eq(&frames.current_activation_owner());
        drop(frames);
        if current {
            Ok(())
        } else {
            Err(interpreter.clone().refuse_completion_value_access(
                ValueError::CommandProtocolUnavailable("original unset frame"),
            ))
        }
    }
}

struct UnsetReport {
    original: Option<*mut TclObj>,
    root: Vec<u8>,
    element: Option<Vec<u8>>,
    combined: bool,
}

impl UnsetReport {
    /// Where a failed element lookup reports from: an indexed local has no
    /// name object.
    fn lookup_site(&self) -> Site {
        if self.original.is_none() && self.element.is_some() {
            Site::IndexedNameLookup
        } else {
            Site::NameLookup
        }
    }
}

impl Interp {
    pub(crate) fn unset_original_c_variable(
        &mut self,
        original: *mut TclObj,
        complain: bool,
    ) -> Result<(), Code> {
        self.unset_original_c_parts(original, None, complain)
    }

    /// The two original stack operands remain owned by the caller. No combined
    /// object is created, and part1's existing array parser cache is bypassed.
    pub(crate) fn unset_original_c_parts(
        &mut self,
        original: *mut TclObj,
        element: Option<*mut TclObj>,
        complain: bool,
    ) -> Result<(), Code> {
        let mut pointers = vec![original];
        pointers.extend(element);
        let arguments = crate::interp::native_arguments::OriginalArguments::enter(self, &pointers)
            .map_err(|error| self.report_cmd_error(error))?;
        let frame = UnsetFrame::capture(self);
        let reached = self.unset_original_c_parts_entered(original, element, complain, &frame);
        arguments
            .check()
            .map_err(|error| self.report_cmd_error(error))?;
        frame
            .check(self)
            .map_err(|first| self.refuse_native_execution(first))?;
        reached
    }

    fn unset_original_c_parts_entered(
        &mut self,
        original: *mut TclObj,
        element: Option<*mut TclObj>,
        complain: bool,
        frame: &UnsetFrame,
    ) -> Result<(), Code> {
        // A confined interpreter refuses the unset by name before the lookup;
        // a quiet unset is refused as a complaining one is.
        if self.stores_confined() {
            let name = self
                .native_string_bytes(&original)
                .map(|bytes| bytes.to_vec())
                .map_err(|error| self.report_cmd_error(error.into()))?;
            let root = match element {
                Some(_) => name.clone(),
                None => {
                    self.variable_name_parts(&name)
                        .map_err(|error| crate::builtins::var_error(self, &name, error))?
                        .0
                }
            };
            if self.store_escapes(&root) {
                return Err(self.confined_unset_error(&name));
            }
        }
        let purpose = unset_purpose(complain);
        let element_bytes = element
            .map(|element| {
                self.native_string_bytes(&element)
                    .map(|bytes| bytes.to_vec())
            })
            .transpose()
            .map_err(|error| self.report_cmd_error(error.into()))?;
        frame
            .check(self)
            .map_err(|first| self.refuse_native_execution(first))?;
        let lookup = (|| {
            let selected = self.prepare_original_c_name_parts(
                original,
                purpose,
                None,
                element_bytes.as_deref(),
            )?;
            frame
                .check(self)
                .map_err(|first| self.refuse_native_execution(first))?;
            let Some(selected) = selected else {
                return Ok(None);
            };
            Ok(self
                .capture_original_c_parts_selection(original, element, &selected, purpose)?
                .map(|(receiver, home)| OriginalCVariableCapture {
                    receiver,
                    home,
                    root: selected.root,
                    element: selected.element,
                }))
        })();
        self.check_entered_native_operation()
            .map_err(|first| self.refuse_native_execution(first))?;
        frame
            .check(self)
            .map_err(|first| self.refuse_native_execution(first))?;
        let capture = match lookup {
            Ok(capture) => capture,
            Err(code) if complain || self.host_refusal_pending() => return Err(code),
            Err(_) => return Ok(()),
        };
        let report = UnsetReport {
            original: Some(original),
            root: capture
                .as_ref()
                .map_or_else(Vec::new, |capture| capture.root.clone()),
            element: element_bytes,
            combined: element.is_none(),
        };
        self.unset_original_c_capture(capture, report, complain, frame)
    }

    /// An indexed opcode selects its actual slot, including duplicate formal
    /// names. Canonical name bytes are reporting data and never select storage.
    pub(in crate::interp) fn unset_original_c_indexed(
        &mut self,
        slot: usize,
        root: &[u8],
        element: Option<*mut TclObj>,
        complain: bool,
    ) -> Result<(), Code> {
        let pointers: Vec<_> = element.into_iter().collect();
        let arguments = crate::interp::native_arguments::OriginalArguments::enter(self, &pointers)
            .map_err(|error| self.report_cmd_error(error))?;
        let frame = UnsetFrame::capture(self);
        let reached = self.unset_original_c_indexed_entered(slot, root, element, complain, &frame);
        arguments
            .check()
            .map_err(|error| self.report_cmd_error(error))?;
        frame
            .check(self)
            .map_err(|first| self.refuse_native_execution(first))?;
        reached
    }

    fn unset_original_c_indexed_entered(
        &mut self,
        slot: usize,
        root: &[u8],
        element: Option<*mut TclObj>,
        complain: bool,
        frame: &UnsetFrame,
    ) -> Result<(), Code> {
        let element = element
            .map(|element| {
                self.native_string_bytes(&element)
                    .map(|bytes| bytes.to_vec())
            })
            .transpose()
            .map_err(|error| self.report_cmd_error(error.into()))?;
        frame
            .check(self)
            .map_err(|first| self.refuse_native_execution(first))?;
        let report = UnsetReport {
            original: None,
            root: root.to_vec(),
            element: element.clone(),
            combined: false,
        };
        let capture = crate::vars::capture_original_indexed_receiver(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            slot,
            element.clone(),
            false,
        );
        self.check_entered_native_operation()
            .map_err(|first| self.refuse_native_execution(first))?;
        frame
            .check(self)
            .map_err(|first| self.refuse_native_execution(first))?;
        // A compiled slot linked outside the activation selects a cell a
        // confined interpreter may not remove.
        if let Ok(Some((_, home))) = &capture {
            if self
                .refuse_confined_receiver(home, unset_purpose(complain))
                .is_err()
            {
                return Err(self.confined_unset_error(root));
            }
        }
        let capture = match capture {
            Ok(capture) => capture.map(|(receiver, home)| OriginalCVariableCapture {
                receiver,
                home,
                root: root.to_vec(),
                element,
            }),
            Err(crate::frame::VarError::NameProtocolUnavailable) => {
                return Err(self.report_cmd_error(
                    ValueError::CommandProtocolUnavailable("actual indexed unset receiver").into(),
                ));
            }
            Err(error) => {
                return self.finish_original_unset_receiver_failure(&report, complain, error);
            }
        };
        self.unset_original_c_capture(capture, report, complain, frame)
    }

    fn unset_original_c_capture(
        &mut self,
        capture: Option<OriginalCVariableCapture>,
        report: UnsetReport,
        complain: bool,
        frame: &UnsetFrame,
    ) -> Result<(), Code> {
        let scope = super::super::native_operation_currency::NativeOperationScope::enter(self)
            .map_err(|first| self.refuse_native_execution(first))?;
        frame
            .check(self)
            .map_err(|first| self.refuse_native_execution(first))?;
        let Some(capture) = capture else {
            return self.finish_original_unset_failure(
                &report,
                complain,
                Reason::NoSuchVariable,
                Site::NameLookup,
            );
        };
        let receiver = capture.receiver;
        let current = |interpreter: &Interp| {
            scope.currency().ensure_current_or_refuse()?;
            frame.check(interpreter)?;
            if receiver.check_current().is_err() {
                return Err(interpreter.clone().refuse_completion_value_access(
                    ValueError::CommandProtocolUnavailable("original unset receiver"),
                ));
            }
            Ok(())
        };
        enum Verdict {
            Complete,
            Failure(Reason, Site),
            Receiver(crate::frame::VarError),
        }
        let reached = (|| -> Result<Verdict, Code> {
            current(self).map_err(|first| self.refuse_native_execution(first))?;
            if receiver.is_constant() {
                return Ok(Verdict::Failure(Reason::Constant, Site::ValueUnset));
            }
            let observes = self.original_variable_trace_requires_name(
                &capture.home,
                capture.element.as_deref(),
                b"unset",
            );
            let spelling = if observes {
                self.original_unset_spelling(&report)?
            } else {
                capture.root.clone()
            };
            current(self).map_err(|first| self.refuse_native_execution(first))?;
            let (array, old) = receiver.publish_array_destruction();
            let retired = old.finish(|| current(self));
            if let Err(first) = retired {
                if let Some(array) = array {
                    let _ = array.finish_destruction_with_check(|| {
                        scope.currency().ensure_current_or_refuse()
                    });
                }
                return Err(self.refuse_native_execution(first));
            }
            if let Some(array) = array {
                self.finish_array_unset(
                    &spelling,
                    &capture.root,
                    Some(capture.home.clone()),
                    array,
                    current,
                )
                .map_err(|first| self.refuse_native_execution(first))?;
                return Ok(Verdict::Complete);
            }
            let reason = if capture.element.is_some() && receiver.is_array() {
                Reason::NoSuchElement
            } else {
                Reason::NoSuchVariable
            };
            let ends_searches = capture.element.is_some()
                || self
                    .native_c_variable_name_protocol()
                    .is_none_or(|protocol| protocol.version().unset_alias_ends_array_searches());
            let (existed, old) = match receiver.publish_unset(ends_searches) {
                Ok(selected) => selected,
                Err(error) => return Ok(Verdict::Receiver(error)),
            };
            // An element the array does not hold runs no traces. One that only
            // its own traces keep there is still held.
            let held = existed
                || capture.element.as_deref().is_none_or(|element| {
                    let cell = self.variable_trace_scope(&capture.home, Some(element));
                    self.traces
                        .borrow()
                        .traces
                        .iter()
                        .any(|trace| cell.owns_registration(trace))
                });
            // Tcl's dummy Var keeps the actual transferred old owner through
            // its unset callbacks. This carrier adds no native reference.
            let traced = (|| -> Result<(), Code> {
                current(self).map_err(|first| self.refuse_native_execution(first))?;
                if observes && held {
                    self.fire_selected_unset_callbacks(
                        &capture.home,
                        &capture.root,
                        capture.element.as_deref(),
                        &spelling,
                        !report.combined,
                    );
                } else {
                    self.detach_destroyed_trace_group(&capture.home, capture.element.as_deref());
                }
                current(self).map_err(|first| self.refuse_native_execution(first))
            })();
            // Even a callback refusal must release this original dummy owner
            // before settling the same first cause or formatting a Guest error.
            old.finish(|| current(self))
                .map_err(|first| self.refuse_native_execution(first))?;
            traced?;
            Ok(if existed {
                Verdict::Complete
            } else if capture.element.is_none() {
                // The name reached a valueless cell, so the unset itself fails.
                Verdict::Failure(reason, Site::ValueUnset)
            } else {
                Verdict::Failure(reason, Site::NameLookup)
            })
        })();
        drop(receiver);
        scope
            .currency()
            .ensure_current_or_refuse()
            .map_err(|first| self.refuse_native_execution(first))?;
        match reached? {
            Verdict::Complete => Ok(()),
            Verdict::Failure(reason, site) => {
                self.finish_original_unset_failure(&report, complain, reason, site)
            }
            Verdict::Receiver(error) => {
                self.finish_original_unset_receiver_failure(&report, complain, error)
            }
        }
    }

    fn original_unset_spelling(&mut self, report: &UnsetReport) -> Result<Vec<u8>, Code> {
        let mut spelling = match report.original {
            Some(original) => self
                .native_string_bytes(&original)
                .map_err(|error| self.report_cmd_error(error.into()))?
                .to_vec(),
            None => report.root.clone(),
        };
        if !report.combined {
            if let Some(element) = &report.element {
                spelling.push(b'(');
                spelling.extend_from_slice(element);
                spelling.push(b')');
            }
        }
        Ok(spelling)
    }

    fn finish_original_unset_receiver_failure(
        &mut self,
        report: &UnsetReport,
        complain: bool,
        error: crate::frame::VarError,
    ) -> Result<(), Code> {
        if !complain {
            return Ok(());
        }
        let bytes = match report.original {
            Some(original) => self
                .native_string_bytes(&original)
                .map_err(|error| self.report_cmd_error(error.into()))?
                .to_vec(),
            None => report.root.clone(),
        };
        let input = if report.combined {
            Input::Combined(&bytes)
        } else {
            Input::Separate {
                root: &bytes,
                element: report.element.as_deref(),
            }
        };
        let site = if error == crate::frame::VarError::IsScalar {
            report.lookup_site()
        } else {
            Site::NameLookup
        };
        Err(self.original_c_variable_receiver_error(input, unset_purpose(true), error, Some(site)))
    }

    fn finish_original_unset_failure(
        &mut self,
        report: &UnsetReport,
        complain: bool,
        reason: Reason,
        site: Site,
    ) -> Result<(), Code> {
        if !complain {
            return Ok(());
        }
        let site = if site == Site::NameLookup && reason != Reason::NoSuchElement {
            report.lookup_site()
        } else {
            site
        };
        let bytes = match report.original {
            Some(original) => self
                .native_string_bytes(&original)
                .map_err(|error| self.report_cmd_error(error.into()))?
                .to_vec(),
            None => report.root.clone(),
        };
        let input = if report.combined {
            Input::Combined(&bytes)
        } else {
            Input::Separate {
                root: &bytes,
                element: report.element.as_deref(),
            }
        };
        Err(self.original_c_variable_failure_input(input, unset_purpose(true), reason, site))
    }
}

fn unset_purpose(complain: bool) -> NativeVariableNameLookupPurpose {
    if complain {
        NativeVariableNameLookupPurpose::Unset
    } else {
        NativeVariableNameLookupPurpose::QuietUnset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(hex: &str) -> Vec<u8> {
        hex.as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    fn interpreter(engine: &str) -> Interp {
        Interp::with_native_core(
            crate::interp::default_host(),
            crate::environment::profile_for_dialect(engine),
            tcl_registry::special_vars::NativeBootstrapInputs::default(),
        )
        .expect("actual native core issuer")
    }

    #[test]
    fn original_unset_execution_matches_85_native_completion_windows() {
        let mut compared = 0;
        for row in include_str!(
            "../../../../../rust/tcl-registry/tests/data/native_unset_compilation/windows.tsv"
        )
        .lines()
        .skip(1)
        {
            let columns: Vec<_> = tcl_test_support::fixture::tsv_fields(row).collect();
            if columns[0] == "jim0.84" {
                continue;
            }
            let release = tcl_test_support::fixture::oracle_release(columns[0])
                .expect("canonical Tcl release");
            let mut interp = interpreter(release.dialect_profile_name());
            let body = String::from_utf8(decode(columns[2])).unwrap();
            let source = format!(
                "proc f {{name other names}} {{\n{body}\n}}\nset ::seen BEFORE\nset code [catch {{f x y {{x y}}}} value]\nlist RESULT $code $value $::seen"
            );
            let code = interp.eval_str(source.as_bytes());
            assert_eq!(code, Code::Ok, "{}:{}", columns[0], columns[1]);
            assert_eq!(
                interp.result_bytes(),
                decode(columns[5]),
                "{}:{}",
                columns[0],
                columns[1]
            );
            assert!(
                !interp.host_refusal_pending(),
                "{}:{}",
                columns[0],
                columns[1]
            );
            compared += 1;
        }
        assert_eq!(compared, 85);
    }

    #[test]
    fn original_unset_traces_and_operand_order_match_36_native_results() {
        let mut compared = 0;
        for (engine, rows) in [
            (
                "tcl8.4",
                include_str!("../../../tests/data/native_unset_execution/8.4.tsv"),
            ),
            (
                "tcl8.5",
                include_str!("../../../tests/data/native_unset_execution/8.5.tsv"),
            ),
            (
                "tcl8.6",
                include_str!("../../../tests/data/native_unset_execution/8.6.tsv"),
            ),
            (
                "tcl9.0",
                include_str!("../../../tests/data/native_unset_execution/9.0.tsv"),
            ),
            (
                "tcl9.1",
                include_str!("../../../tests/data/native_unset_execution/9.1.tsv"),
            ),
            (
                "jim",
                include_str!("../../../tests/data/native_unset_execution/jim.tsv"),
            ),
        ] {
            for row in rows.lines() {
                let columns: Vec<_> = tcl_test_support::fixture::tsv_fields(row).collect();
                let mut interp = interpreter(engine);
                let code = interp.eval_str(&decode(columns[1]));
                assert_eq!(
                    code.as_int(),
                    columns[2].parse::<i64>().unwrap(),
                    "{engine}/{}",
                    columns[0]
                );
                assert_eq!(
                    interp.result_bytes(),
                    decode(columns[3]),
                    "{engine}/{}",
                    columns[0]
                );
                assert!(!interp.host_refusal_pending(), "{engine}/{}", columns[0]);
                compared += 1;
            }
        }
        assert_eq!(compared, 36);
    }
    #[test]
    fn original_unset_options_match_66_native_results() {
        fn decode(hex: &str) -> Vec<u8> {
            hex.as_bytes()
                .chunks_exact(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect()
        }
        let mut compared = 0;
        for (engine, rows) in [
            (
                "tcl8.4",
                include_str!(
                    "../../../../../rust/tcl-registry/tests/data/native_unset_options/8.4.tsv"
                ),
            ),
            (
                "tcl8.5",
                include_str!(
                    "../../../../../rust/tcl-registry/tests/data/native_unset_options/8.5.tsv"
                ),
            ),
            (
                "tcl8.6",
                include_str!(
                    "../../../../../rust/tcl-registry/tests/data/native_unset_options/8.6.tsv"
                ),
            ),
            (
                "tcl9.0",
                include_str!(
                    "../../../../../rust/tcl-registry/tests/data/native_unset_options/9.0.tsv"
                ),
            ),
            (
                "tcl9.1",
                include_str!(
                    "../../../../../rust/tcl-registry/tests/data/native_unset_options/9.1.tsv"
                ),
            ),
            (
                "jim",
                include_str!(
                    "../../../../../rust/tcl-registry/tests/data/native_unset_options/jim.tsv"
                ),
            ),
        ] {
            for row in rows.lines() {
                let columns: Vec<_> = tcl_test_support::fixture::tsv_fields(row).collect();
                let source = String::from_utf8(decode(columns[1])).unwrap();
                // Match the native probe's same-interpreter binary observer.
                let observed = format!(
                    "set c [catch {{{source}}} m];binary scan $m H* h;set observed \"$c\\t$h\""
                );
                let expected = format!("{}\t{}", columns[2], columns[3]);
                let mut interp = interpreter(engine);
                if engine == "jim" {
                    assert_eq!(interp.eval_str(b"unset"), Code::Ok);
                    assert_eq!(interp.result_bytes(), b"");
                    assert!(!interp.host_refusal_pending());
                    // The native observer runs under jimsh's binary extension;
                    // that distribution-owned script is absent from core entry.
                    crate::cmd_binary::install(&mut interp);
                }
                assert_eq!(
                    interp.eval_str(observed.as_bytes()),
                    Code::Ok,
                    "{engine}/{}",
                    columns[0]
                );
                assert_eq!(
                    interp.result_bytes(),
                    expected.as_bytes(),
                    "{engine}/{}",
                    columns[0]
                );
                assert!(!interp.host_refusal_pending(), "{engine}/{}", columns[0]);
                compared += 1;
            }
        }
        assert_eq!(compared, 66);
    }
}
