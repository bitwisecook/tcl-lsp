#!/bin/bash
# rcrun.sh: the external-report replay of rc-verification/final-033572f50 on /tmp/steward-rc/src, results in /tmp/steward-rc/out
W=/tmp/steward-rc; R=$W/audit/notes/release-2.2.8/rc-verification/final-033572f50; O=$W/out; rm -rf $W/out; mkdir -p $O; cp -r $R/diagnostics $R/editor $R/native $O/; cd $O
rm -f diagnostics/{diagnostics,940}*.json editor/*-results.json editor/{summary,provenance,2288-raw}.json native/{summary,results,historical}.json
tar xzf diagnostics/fixtures.tar.gz -C diagnostics; tar xzf editor/sources.tar.gz -C editor
mkdir -p $W/ref; for v in 8.4 8.5 8.6 9.0 9.1; do ln -sf $HOME/src/tcl-lsp-steward/refbin/tclsh$v $W/ref/tclsh$v; done
python3 - $W <<'P'
import sys,re,subprocess
W=sys.argv[1];O=W+'/out/'
def ed(f,*r):
    s=open(O+f).read()
    for a,b in r: assert a in s,(f,a); s=s.replace(a,b)
    open(O+f,'w').write(s)
ed('diagnostics/replay.py',('/workspace/steward-final-rc',W+'/src'),('/workspace/steward-audit',W+'/audit'))
ed('editor/replay.py',('/workspace/steward-final-rc',W+'/src'),('/workspace/steward-audit',W+'/audit'),('/workspace/steward-rust/.reference-bin',W+'/ref'))
head=subprocess.check_output(['git','-C',W+'/src','rev-parse','HEAD'],text=True).strip()
ed('native/replay.py',("ws/'steward-final-rc'","Path('%s/src')"%W),("ws/'steward-audit'","Path('%s/audit')"%W),("ws/'steward-jim-reference/jimtcl-0.84/jimsh'","Path('%s/jimtcl/jimsh')"%W),
 ("ws/'steward-rust/.reference-bin'","Path('%s/ref')"%W),("return subprocess.check_output(['git','-C',audit,'show',rev+':'+path])","return (audit/path).read_bytes()"),
 ("'033572f50c298ed5e0fb90f63aa8b43221aa874e'",repr(head)),("exe=shell if shell==jim else Path(shell.read_text().split('\"')[1])","exe=shell.resolve()"))
P
(cd native; python3 replay.py; echo NATIVE $?); (cd diagnostics; python3 replay.py; echo DIAG $?); (cd editor; python3 replay.py; echo EDITOR $?); echo RCEND
