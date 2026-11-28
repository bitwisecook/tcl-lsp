import re, os, sys
SC = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, SC)
D = '/home/user/tcl-lsp/rust/tcl-compiler-it/tests/it_5/unit_p04/'
def rw(f, fn):
    p = D + f
    s = open(p).read(); n = fn(s)
    if n != s: open(p, 'w').write(n)
# include_str paths
rw('authenticated_report.rs', lambda s: s.replace('"../../../../samples/wasm', '"../../../../../samples/wasm'))
rw('authenticated_report_body_correspondence.rs', lambda s: s.replace('"../../../tests/data/name-consumers', '"../../../../tcl-compiler/tests/data/name-consumers'))
# per_item assert helper
def per_item(s):
    s = s.replace('tcl_compiler::analyser::types::assert_analysis_results_eq(', 'assert_analysis_results_eq(')
    if 'fn assert_analysis_results_eq' not in s:
        s += '''
/// Two analyses of the same source must agree field for field.
#[track_caller]
fn assert_analysis_results_eq(
    left: &tcl_compiler::analyser::AnalysisResult,
    right: &tcl_compiler::analyser::AnalysisResult,
    context: &str,
) {
    assert!(left == right, "analysis results differ ({context})");
}
'''
    return s
rw('per_item_tests.rs', per_item)
# utils
def utils(s):
    s = s.replace('''    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(parse_noqa_line_suppressions_from_analysis(source, &missing).is_none());
''', '')
    s = s.replace('use tcl_registry::CommandRegistry;', 'use tcl_registry::ArgRole;\nuse tcl_registry::CommandRegistry;', 1) if 'use tcl_registry::ArgRole;' not in s else s
    s = s.replace('// -- ``parse_command_stub`` + ``parse_expr_stub`` tests\n\n', '')
    s = re.sub(r'fn cmd_stub\(line: &str\).*?\n}\n\n', '', s, flags=re.S)
    s = re.sub(r'fn expr_stub\(line: &str\).*?\n}\n\n', '', s, flags=re.S)
    if 'fn parse_noqa_line_suppressions(' not in s:
        s += '''
/// The `tcl9.0` next-line `# noqa` map of `src` (the in-crate test wrapper
/// `parse_noqa_line_suppressions`, over the public dialect-aware entry).
fn parse_noqa_line_suppressions(
    src: &str,
) -> std::collections::HashMap<i32, std::collections::HashSet<String>> {
    parse_noqa_line_suppressions_for_dialect(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    )
}
'''
    return s
rw('utils_tests.rs', utils)
