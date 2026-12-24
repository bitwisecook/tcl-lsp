import sys,time,json,pathlib,tempfile
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe')
import tcl_probe as tp
d=pathlib.Path(tempfile.mkdtemp(prefix='perf'))
def nest(o,c,n,core): return o*n+core+c*n
C=[]
def add(n,f): 
  for k in f[1]: C.append((f'{n}-{k}',f[0](k)))

P=lambda k:nest('proc a {} {','}',k,'set y [string le| a]')+'\n'
add('procsC',(P,(10,20,30,40)))
add('procsN',(lambda k:'proc q::z {} {'+P(k).strip()+'}\n',(10,20,30,40)))
E=lambda k:'set x '+nest('[expr {1+','}]',k,'[string le| a]')
add('exprC',(lambda k:'proc z {} {'+E(k)+'}\n',(25,50,100)))
add('exprN',(lambda k:'proc q::z {} {'+E(k)+'}\n',(25,50,100)))
W=lambda k:'uplevel 1 {set c [expr {[string length $x] + 1}]}\n'*k+'set c [string le| a]\n}\n'
add('wideC',(lambda k:'proc p {} {\n'+W(k),(100,300,500)))
add('wideN',(lambda k:'proc q::p {} {\n'+W(k),(100,300,500)))
I=lambda k:nest('[if {1+','} {}]',k,'[string le| a]')
add('ifC',(lambda k:'proc p {} {set x '+I(k)+'}\n',(100,150)))
add('ifN',(lambda k:'proc q::p {} {set x '+I(k)+'}\n',(100,150)))
O=lambda k:('set x $a(\n'*k)+'[string le| a]\n'
add('openC',(lambda k:O(k),(1000,2000)))
add('openN',(lambda k:'proc q::p {} {\n'+O(k)+'}\n',(1000,2000)))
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
