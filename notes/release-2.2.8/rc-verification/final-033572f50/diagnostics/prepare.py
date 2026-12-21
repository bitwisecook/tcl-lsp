from pathlib import Path
import re
import subprocess
import textwrap

here = Path(__file__).resolve().parent
audit = Path('/workspace/steward-audit/notes')
fixtures = here / 'fixtures'
fixtures.mkdir(exist_ok=True)

def save(case, text, name='repro.tcl'):
    path = fixtures / case / name
    path.parent.mkdir(exist_ok=True)
    path.write_text(text)
    return path

def copy(case, source):
    return save(case, source.read_text(), source.name)

def blocks(issue):
    body = (here / 'bodies' / f'{issue}.md').read_text()
    return [textwrap.dedent(body) for body in re.findall(r'^\s*```tcl[^\n]*\n(.*?)^\s*```\s*$', body, re.M|re.S)]

for n in (*range(2498, 2507), 2575, 2576):
    save(f'{n}-exact', blocks(n)[0])
save('2502-8.4-no-dict', blocks(2502)[0])
save('2505-single-line', blocks(2505)[1])

controls = audit / 'release-2.2.8/rc-diagnostic-controls'
for case, file in [('2499-runtime-read','2499-dynamic-read-runtime.tcl'), ('2499-dynamic-write','2499-dynamic-write.tcl'), ('2501-missing','2501-missing.tcl'), ('2502-missing','2502-missing.tcl'), ('2503-nested-expression','2503-nested-expression.tcl'), ('2505-interpolated','2505-interpolated.tcl')]:
    copy(case, controls/file)
for suffix in ('imported', 'qualified', 'missing', 'imported-early', 'qualified-early'):
    copy('2117-'+suffix, audit/'2117/fresh-check'/suffix/'repro.test')
for i in range(1,7):
    copy(f'2576-a{i}', audit/f'2576/group6/a{i}.tcl')
copy('2555-exact', audit/'2555/exact.tcl')
for variant in ('m0','q0','t9','v8'):
    copy('2286-'+variant, audit/f'2286/group6/{variant}.tcl')
save('2286-missing', 'package require tcltest\nnamespace import ::tcltest::*\nset missing\n')
for i, script in enumerate(blocks(2286), 1):
    if i == 2:
        script = 'package require tcltest\nnamespace import ::tcltest::*\n'+script
    save(f'2286-case-{i}', script, 'case.test')
copy('2289-uncalled', audit/'2289/group12/witness/w1-uncalled.tcl')
for case, repo, ref, file in [
    ('2286-8f97791', 'georgtree/tclopt', '8f97791d186f5a4e4c63799778e36b42fe5b8c59', 'test/test.test'),
    ('2286-7d18e35', 'georgtree/tclopt', '7d18e358184a79242093a90a895c98eb4091eaa1', 'test/test.test'),
    ('2289-original', 'georgtree/rbc-tk9', '9b6bf1c312d9074b41cad4873a91d05f4ef5cc98', 'tests/RBC.vector.load.A.test'),
    ('2289-follow-up', 'georgtree/rbc-tk9', 'f2b9121b310cb186d8a55e04483aac8430b69e4a', 'tests/runtime/vector/vector.load.test'),
]:
    endpoint = f'repos/{repo}/contents/{file}?ref={ref}'
    try:
        data = subprocess.check_output(['gh','api','-H','Accept: application/vnd.github.raw+json',endpoint], text=True)
    except subprocess.CalledProcessError:
        continue
    save(case,data,Path(file).name)
manifest, pack, short, builtin, override = blocks(2242)[:5]
for case, source in [('original',short),('override',override),('sufficient',short.replace('cad box 10 20','cad box 10 20 30'))]:
    doc=save('2242-'+case,source)
    (doc.parent/'.tcl-lsp').mkdir(exist_ok=True)
    (doc.parent/'.tcl-lsp/cad.tclspec').write_text(pack)
    (doc.parent/'tclpkg.tcl').write_text(manifest)
save('2242-built-in-arity',builtin)
