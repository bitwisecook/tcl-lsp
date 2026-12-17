#!/usr/bin/env bash
set -e -o pipefail
out=$(mkdir -p "$1" && cd "$1" && pwd -P)
audit=/private/tmp/tcl02-3121-audit
export TCL_LSP_TCL_BIN_DIR=/tmp/tcl02-3121-pins
python3 /tmp/tcl02-native-replay.py "$out/new.json" /tmp/tcl02-3121-min
python3 "$audit/notes/2954/chunk02-native/replay.py" --audit-root "$audit" --output-dir "$out/3092"
cmp "$audit/notes/2954/chunk02-native/results.tsv" "$out/3092/results.tsv"
python3 "$audit/notes/2658/chunk02-native/replay.py" --output-dir "$out/3096"
cmp "$audit/notes/2658/chunk02-native/results.tsv" "$out/3096/results.tsv"
python3 /tmp/tcl02-native-replay.py "$out/3113.json" /tmp/tcl02-recorded /tmp/tcl02-tcltest-fx /tmp/tcl02-array-review /tmp/tcl02-scalar-review
python3 - "$out" "$audit" <<'PY'
import csv,json,os,subprocess,sys
from pathlib import Path
out,audit=map(Path,sys.argv[1:])
def keyed(rows):
 return {(r['release'],r['fixture']):(r['exit'],r['stdout']) for r in rows}
for replay,ref,n in [('new','/tmp/tcl02-3121-native-new.json',150),('3113','/tmp/tcl02-3113-merged-native.json',305)]:
 current=json.loads((out/f'{replay}.json').read_text())
 ref=json.loads(Path(ref).read_text())
 assert sum(map(len,current.values()))==n
 assert {k:keyed(v) for k,v in current.items()}=={k:keyed(v) for k,v in ref.items()}
fixtures=audit/'notes/2658/chunk02-native/computed-trace'
with (fixtures/'native.tsv').open() as stream: expected=list(csv.DictReader(stream,delimiter='\t'))
assert len(expected)==20
results=[]
for row in expected:
 patch=row['Tcl patchlevel']
 shell=Path(os.environ['TCL_LSP_TCL_BIN_DIR'])/('tclsh'+'.'.join(patch.split('.')[:2]))
 fixture=fixtures/(row['fixture']+'.tcl')
 ran=subprocess.run([shell,fixture],capture_output=True,text=True,timeout=10)
 assert (ran.returncode,ran.stderr.splitlines()[0])==(int(row['exit']),row['first error']), (patch,fixture,ran)
 results.append(dict(patchlevel=patch,fixture=row['fixture'],exit=ran.returncode,stdout=ran.stdout,stderr=ran.stderr))
(out/'3096-computed.json').write_text(json.dumps(results,indent=2)+'\n')
print('Matched 150 exact and control Tcl outcomes and 740 prior native outcomes')
PY
