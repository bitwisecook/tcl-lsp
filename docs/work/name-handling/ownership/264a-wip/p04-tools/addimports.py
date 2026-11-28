import re, os, collections
SC = os.path.dirname(os.path.abspath(__file__))
D = '/home/user/tcl-lsp/rust/tcl-compiler-it/tests/it_5/unit_p04/'
MAP = {
 'Token': 'tcl_lexer::Token', 'SourceImage': 'tcl_lexer::SourceImage', 'Span': 'tcl_lexer::Span', 'TokenType': 'tcl_lexer::TokenType',
 'DiagCode': 'tcl_core_types::DiagCode',
 'MemberSide': 'tcl_compiler::analyser::MemberSide',
 'AnalysisReportUnavailable': 'tcl_compiler::analyser::AnalysisReportUnavailable',
 'AnalysisReportComparison': 'tcl_compiler::analyser::AnalysisReportComparison',
 'AuthenticatedAnalysisReport': 'tcl_compiler::analyser::AuthenticatedAnalysisReport',
 'SourceUnresolvedMathFunctionSubject': 'tcl_compiler::analyser::SourceUnresolvedMathFunctionSubject',
 'SourceUserCallAritySubject': 'tcl_compiler::analyser::SourceUserCallAritySubject',
 'SourceCallbackSignatureLookup': 'tcl_compiler::analyser::SourceCallbackSignatureLookup',
 'OriginalLexicalMemberContext': 'tcl_compiler::analyser::types::OriginalLexicalMemberContext',
 'OriginalLexicalNextCall': 'tcl_compiler::analyser::types::OriginalLexicalNextCall',
 'LogicalArrayIndexKind': 'tcl_compiler::analyser::scope::LogicalArrayIndexKind',
 'ResolvedAnalysisInput': 'tcl_compiler::analyser::ResolvedAnalysisInput',
 'Analyser': 'tcl_compiler::analyser::Analyser',
}
need = collections.defaultdict(set)
for l in open(SC + '/disabled.log').read().splitlines():
    f, n, msg, _ = (l.split('\t') + ['', '', '', ''])[:4]
    for m in re.finditer(r'(?:cannot find [a-z ]* |undeclared type )`([A-Za-z0-9_]+)`', msg):
        if m.group(1) in MAP: need[f].add(m.group(1))
for f, names in need.items():
    paths = [D + f] if os.path.exists(D + f) else [D + 'scope_tests/' + f]
    for p in paths:
        if not os.path.exists(p): continue
        t = open(p).read()
        for name in sorted(names):
            use = 'use %s;' % MAP[name]
            if use in t: continue
            # insert after first blank line following header doc
            idx = t.find('\n\n', t.find('//! command registry')) + 2
            t = t[:idx] + use + '\n' + t[idx:]
            # nested mods
            t = re.sub(r'(\n( *)mod \w+ \{\n)', lambda m: m.group(1) + m.group(2) + '    ' + use + '\n', t)
        open(p, 'w').write(t)
        print(os.path.basename(p), sorted(names))
