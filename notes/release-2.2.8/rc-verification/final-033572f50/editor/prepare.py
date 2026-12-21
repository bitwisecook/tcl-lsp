import re, subprocess, urllib.request
from pathlib import Path
out=Path(__file__).resolve().parent
fixtures=out/'sources'; fixtures.mkdir(exist_ok=True)
def fetch(url): return urllib.request.urlopen(url,timeout=25).read().decode()
for n in (2265,2497,2507,2574,2728):
 body=subprocess.check_output(['gh','api',f'repos/bitwisecook/tcl-lsp/issues/{n}','--jq','.body'],text=True)
 match=re.search(r'```tcl\n(.*?)```',body,re.S)
 (fixtures/f'{n}-exact.tcl').write_text(match[1])
for sha in ('7d18e358184a79242093a90a895c98eb4091eaa1','8f97791d186f5a4e4c63799778e36b42fe5b8c59'):
 source=fetch(f'https://raw.githubusercontent.com/georgtree/tclopt/{sha}/test/native.test')
 (fixtures/f'{sha}.test').write_text(source)
 statement='namespace import ::tcltest::*'
 moved,count=re.subn(r'^\s*namespace import ::tcltest::\*\s*$', '', source, count=1,flags=re.M)
 assert count==1
 moved,count=re.subn(r'(namespace eval ::nativeTest \{)',r'\1\n    '+statement,moved,count=1)
 assert count==1
 (fixtures/f'{sha}-local.test').write_text(moved)

for n in (2242,2532):
 body=subprocess.check_output(['gh','api',f'repos/bitwisecook/tcl-lsp/issues/{n}','--jq','.body'],text=True)
 if n==2242:
  for label,start in [('cad.tclspec','speclib cad'),('tclpkg.tcl','package     example-project'),('bad.tcl','package require cad')]:
   value=body.split(start,1)[1].split('```',1)[0]
   (fixtures/label).write_text(start+value)
 else:
  pack=body.split('speclib demo',1)[1].split('```',1)[0]
  lib=body.split('namespace eval ::impl',1)[1].split('```',1)[0]
  (fixtures/'demo.tclspec').write_text('speclib demo'+pack)
  (fixtures/'lib.tcl').write_text('namespace eval ::impl'+lib)
  (fixtures/'use.tcl').write_text('MyDef foo {a} { puts $a }\n')
body=subprocess.check_output(['gh','api','repos/bitwisecook/tcl-lsp/issues/comments/7460555519','--jq','.body'],text=True)
(fixtures/'2573-exact.tcl').write_text(re.search(r'````tcl\n(.*?)````',body,re.S)[1])
body=subprocess.check_output(['gh','api','repos/bitwisecook/tcl-lsp/issues/comments/5765255006','--jq','.body'],text=True)
(fixtures/'2166-exact.tcl').write_text(re.search(r'```\n(proc \{system model\}.*?)```',body,re.S)[1])
