import json
from pathlib import Path

root = Path(__file__).resolve().parent
for dialect in ('8.6', '9.0'):
    cli = json.loads((root / f'green-{dialect}-cli.json').read_text())
    assert not cli['warnings'], cli['warnings']
    actual = {}
    for case in ('witness', 'control'):
        name = case + '.tcl'
        diagnostics = [d for d in cli['diagnostics'] if Path(d['file']).name == name]
        shown = {(d['code'], d['line1'], d['col1']) for d in diagnostics if not d['suppressed']}
        assert ('W211', 1, 5) in shown, diagnostics
        assert not any(d['severity'] == 'error' for d in diagnostics), diagnostics
        oracle = [o for o in cli['oracle'] if Path(o['file']).name == name]
        assert len(oracle) == 1, oracle
        assert oracle[0]['exit_code'] == 0, oracle
        assert oracle[0]['stdout'] == oracle[0]['stderr'] == '', oracle
        lsp = json.loads((root / f'green-{dialect}-{case}-lsp.json').read_text())
        assert not lsp['warnings'], lsp['warnings']
        result = lsp['result']
        server_diags = result['diagnostics']
        assert any(d['code'] == 'W211' and (d['line0'], d['col0']) == (0, 4)
                   for d in server_diags), result
        actual[case] = shown
        print(f'{dialect}\t{case}\t{sorted(shown)}\tW211 at LSP 0:4\tTcl exit 0')
    assert actual['witness'] == actual['control'], actual

for case, expected in (('witness', {'::top'}), ('control', {'::top2'}),
                       ('namespaces', {'::enclosing', '::n::top', '::top'})):
    dataflow = json.loads((root / f'green-{case}-dataflow.json').read_text())
    names = {row['name'] for row in dataflow['proc_effects']}
    assert names == expected, dataflow
    for surface in ('dataflow', 'explore'):
        assert not (root / f'green-{case}-{surface}.err').read_bytes(), (case, surface)
    print(f'8.6\t{case}\t{sorted(names)}\tvalid dataflow JSON and explorer output')
