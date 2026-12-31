import sys,os,time;sys.path.insert(0,'/tmp/steward-sets/run/wlsp')
import lsp
P={'issue':'package require tcltest\nnamespace import ::tcltest::*\nproc run {} {\n    test t1 {d} -body {set x 1}\n    test t2 {d} -body {puts $x}\n}\nrun\n',
'unset':'package require tcltest\nnamespace import ::tcltest::*\nproc run {} {\n    test t1 {d} -body {set y 1}\n    test t2 {d} -body {puts $x}\n}\nrun\n',
'full':'package require tcltest\nproc run {} {\n    ::tcltest::test t1 d -body {set x 1}\n    ::tcltest::test t2 d -body {incr x; puts $x}\n}\nrun\n'}
for b in ('p5','rt5'):
  for d in ('tcl8.4','tcl8.6','tcl9.0','tcl9.1'):
    for k,t in P.items():
        r='/tmp/steward-l3146/'+b+d+k;os.makedirs(r,exist_ok=True);open(r+'/a.tcl','w').write(t)
        s=lsp.S(b,r,{'dialect':d});s.open('a.tcl',t);ok=s.settle('a.tcl');time.sleep(3)
        with s.cv:N=[n['params'] for n in s.notes if n['method']=='textDocument/publishDiagnostics']
        D=N[-1]['diagnostics'] if N else None
        print(b,d,k,ok,len(N),[(x.get('code'),x['range']['start']['line']+1) for x in D if str(x.get('code')).startswith('W21')] if D is not None else 'none');s.close()
