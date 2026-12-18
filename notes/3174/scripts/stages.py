import collections,glob,sys
S='/tmp/claude-0/s/013768028653/scratchpad'
cpu={'base':3.35,'rust':10.4,'fix1':8.25}
STAGES=[
 ('LineIndex::new (per-word SourceMap)', 'LineIndex>::new'),
 ('analyser walk of definer bodies (walk_method_body)', 'Analyser>::walk_method_body'),
 ('  of which whole_file_command_trust (module lowering)', 'whole_file_command_trust'),
 ('lowering extract_definer_members (all paths)', 'Lowerer>::extract_definer_members'),
 ('CompilationUnit::build_with', 'CompilationUnit>::build_with'),
 ('emit_cfg_ssa_diagnostics_inner', 'emit_cfg_ssa_diagnostics_inner'),
 ('build_diagnostic_unit', 'build_diagnostic_unit'),
 ('emit_dispatch_site_diagnostics', 'emit_dispatch_site_diagnostics'),
 ('interprocedural eager walk', 'EagerInvocations>::walked'),
 ('DiagWorkspace::build (analysis #1)', 'DiagWorkspace>::build'),
 ('standalone_findings (analysis #2)', 'standalone_findings'),
 ('Analyser::analyse total', 'Analyser>::analyse'),
 ('spec pack load', 'cli_packs'),
]
for tag in ['base','rust','fix1']:
    stacks=[]
    for f in glob.glob(f'{S}/prof-{tag}-*.txt'):
        t=open(f).read().split('== stacks ==\n')[1]
        stacks+=[l for l in t.splitlines() if l]
    n=len(stacks); print(f'\n{tag}: {n} samples, CPU {cpu[tag]} s')
    for name,key in STAGES:
        c=sum(1 for s in stacks if key in s)
        print(f'  {name:55s} {100*c/n:5.1f}%  ~{cpu[tag]*c/n:5.2f} s')
