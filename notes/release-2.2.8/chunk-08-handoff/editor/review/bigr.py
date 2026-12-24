import sys,time,json,pathlib,tempfile
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe')
import tcl_probe as tp
d=pathlib.Path(tempfile.mkdtemp(prefix='perf'))
def nest(o,c,n,core): return o*n+core+c*n
C=[]
def add(n,f):
  for k in f[1]: C.append((f'{n}-{k}',f[0](k)))
B=lambda k:'proc f {x} {\n  set y [string length $x]\n  puts "[lindex $x 0]"\n}\n'*k+'set c [string le| a]\n'
add('bigopen',(lambda k:'set c $a(\n'+B(k),(100,1000)))
add('bigok',(lambda k:'set c $a(x)\n'+B(k),(100,1000)))
sel=sys.argv[2:] 
with tp.LspSession(d,pathlib.Path(sys.argv[1]).resolve()) as s:
  for n,t in C:
    if sel and not any(n.startswith(x+'-') for x in sel): continue
    f=d/(n+'.tcl'); f.write_text(t.replace('|','',1))
    t0=time.time()
    try:
      u=s.open(f,'tcl8.6'); s.diagnostics_for(u,timeout=60) if "timeout" in tp.LspSession.diagnostics_for.__code__.co_varnames else s.diagnostics_for(u); t1=time.time()
      pre=t[:t.index('|')]
      r=tp.op_completion(s,u,{'line0':pre.count('\n'),'col0':len(pre)-pre.rfind('\n')-1}); t2=time.time()
      print(f'{n:14} len={len(t):7} diag={t1-t0:.2f} comp={t2-t1:.2f} n={r["count"]}',flush=True)
    except Exception as e: print(n,'EXC',time.time()-t0,repr(e)[:200],flush=True); break
