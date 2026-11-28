import sys, os, re
SC = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, SC)
src = open(SC + '/gen.py').read().split("changed = True")[0]
exec(compile(src, 'g', 'exec'))
PRIV = {('analyser','diagnostic_subject'),('analyser','input'),('analyser','interp_visibility'),('analyser','original_definer'),('analyser','original_members'),('analyser','provider_definition'),('analyser','variable_alias_templates'),('analyser','variable_source_declarations'),('analyser','name_producer_tests')}
def is_priv_mod(path):
    # return the first public ancestor path
    p = list(path)
    while p:
        if tuple(p[:2]) in PRIV and len(p) >= 2: p = p[:1]; continue
        if len(p) >= 3 and p[:2] == ['analyser','types'] and (p[2].startswith('original_') or p[2].startswith('logical_') or p[2] in ('variable_renames','source_alias_coverage_tests')): p = p[:2]; continue
        if len(p) >= 4 and p[:3] == ['analyser','class_hierarchy','original_metadata'] and p[3] == 'source_method_reference': p = p[:3]; continue
        if len(p) >= 2 and p[:2] == ['analyser','authenticated_report']: p = p[:1]; continue
        break
    return p
for f in sorted(set(S.values())):
    mp = modpath(f); tonly = is_test_only(f)
    par = mp[:-1] if tonly else mp
    pf = '/'.join(f.split('/')[:-1]) + '.rs'
    if tonly and os.path.exists(SRC + pf) and is_test_only(pf): continue
    p = DEST + flat_name(f) + '.rs'
    if not os.path.exists(p): continue
    t = open(p).read()
    glob = 'use tcl_compiler::%s::*;' % '::'.join(par)
    pub = is_priv_mod(par)
    if pub != par:
        g2 = 'use tcl_compiler::%s::*;' % '::'.join(pub)
        if g2 not in t and 'use super::*;' not in t:
            # insert after the module doc header
            idx = t.index('\n\n', t.index('//! command registry')) + 2 if '//! command registry' in t else 0
            t = t[:idx] + g2 + '\n' + t[idx:]
            open(p, 'w').write(t)
            print(os.path.basename(p), '->', g2)
