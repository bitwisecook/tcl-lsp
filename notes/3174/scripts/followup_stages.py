"""Stage shares for #2961, #3179, #3180, #3181 from the #3174 gdb samples (raw/prof-*.txt.gz)."""
import glob, gzip, sys

raw = sys.argv[1]
cpu = {'base': 3.35, 'rust': 10.4, 'fix1': 8.25}
CLI = [
    ('DiagWorkspace::build (analysis 1)', 'DiagWorkspace>::build'),
    ('standalone_findings (analysis 2)', 'standalone_findings'),
    ('Analyser::analyse (all)', 'Analyser>::analyse'),
    ('registry surface admission (authored_surface)', 'authored_surface::'),
    ('walk_method_body (definer bodies)', 'Analyser>::walk_method_body'),
    ('whole_file_command_trust', 'whole_file_command_trust'),
    ('CompilationUnit::build_with', 'CompilationUnit>::build_with'),
    ('emit_cfg_ssa_diagnostics_inner', 'emit_cfg_ssa_diagnostics_inner'),
    ('LineIndex::new', 'LineIndex>::new'),
]
LSP = [
    'compute_base_analysis', 'compute_compiler_diags', 'analyse_with_workspace_classes',
    'analyse_fresh_seed', 'sync_cross_file_evidence', 'Analyser>::analyse', 'authored_surface::',
    'CompilationUnit>::build_with', 'emit_cfg_ssa_diagnostics_inner', 'walk_method_body',
    'whole_file_command_trust', 'LineIndex>::new',
]
IDLE = ('syscall', '__futex', 'futex', 'epoll', 'read <-', '__GI___poll', 'poll', 'pthread_cond',
        'clock_nanosleep', '__libc_read')


def stacks(path):
    text = gzip.open(path, 'rt').read()
    return [l for l in text.split('== stacks ==\n')[-1].splitlines() if l]


for tag in ['base', 'rust', 'fix1']:
    st = [s for f in sorted(glob.glob(f'{raw}/prof-{tag}-*.txt.gz')) for s in stacks(f)]
    n = len(st)
    print(f'\nCLI httpd.tcl {tag}: {n} samples, CPU {cpu[tag]} s')
    for name, key in CLI:
        c = sum(1 for s in st if key in s)
        print(f'  {name:50s} {100 * c / n:5.1f}%  ~{cpu[tag] * c / n:5.2f} s')

busy = [s for s in stacks(f'{raw}/prof-lsp-fix1.txt.gz') if not s.startswith(IDLE)]
print(f'\nLSP httpd.tcl open to settle, fix1: {len(busy)} busy samples')
for key in LSP:
    c = sum(1 for s in busy if key in s)
    print(f'  {key:40s} {c:4d} {100 * c / len(busy):5.1f}%')
