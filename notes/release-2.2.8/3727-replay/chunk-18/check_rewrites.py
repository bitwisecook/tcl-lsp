"""check_rewrites.py TCL files: output after each rewrite against the original (8.6, 9.0)"""
import sys,subprocess as P,os
T=sys.argv[1]; env={k:v for k,v in os.environ.items() if k!='TCL_LIBRARY'}
def run(v,f): r=P.run(['tclsh'+v,f],stdin=P.DEVNULL,capture_output=True,text=True,env=env); return r.stdout+r.stderr.split('\n')[0]
for f in sys.argv[2:]:
    bad=[]
    for v in('8.6','9.0'):
        w=run(v,f)
        for c in(['minify'],['minify','--compact'],['minify','--aggressive'],['minify','--compact','--isolated'],['opt'],['opt','--profile','full']):
            open('/tmp/fc.tcl','w').write(P.run([T,*c,'--dialect','tcl'+v,f],stdin=P.DEVNULL,capture_output=True,text=True).stdout); g=run(v,'/tmp/fc.tcl')
            if g!=w: bad.append(f"{v} {' '.join(c)}: {g[:70]!r} for {w[:50]!r}")
    print(os.path.basename(f),'right' if not bad else '\n    '+'\n    '.join(bad))
