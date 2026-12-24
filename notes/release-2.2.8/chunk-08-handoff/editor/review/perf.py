import sys,time,json,pathlib,tempfile
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe')
import tcl_probe as tp
d=pathlib.Path(tempfile.mkdtemp(prefix='perf'))
def nest(o,c,n,core): return o*n+core+c*n
C=[]
def add(n,f): 
  for k in f[1]: C.append((f'{n}-{k}',f[0](k)))
B='string le|'
def cur(a,k,b): return a,k,b
add('expr',(lambda k:'set x '+nest('[expr {1+','}]',k,'[string le| a]')+'\n',(50,100,200,400)))
add('upl',(lambda k:'set x '+nest('[uplevel 1 {set y ','}]',k,'[string le| a]')+'\n',(50,100,200,400)))
add('apply',(lambda k:'set x '+nest('[apply {{} {set y ','}}]',k,'[string le| a]')+'\n',(50,100,200)))
add('applyst',(lambda k:nest('apply {{} {','}}',k,'set y [string le| a]')+'\n',(50,100,200)))
add('procs',(lambda k:nest('proc a {} {','}',k,'set y [string le| a]')+'\n',(50,100,200)))
add('ifbr',(lambda k:'set x '+nest('[if {[set z]} {set y ','}]',k,'[string le| a]')+'\n',(50,100,200)))
add('ifcond',(lambda k:'set x '+nest('[if {1+','} {}]',k,'[string le| a]')+'\n',(50,100,200)))
add('idx',(lambda k:'set x '+nest('$a(',')',k,'[string le| a]')+'\n',(100,1000,4000)))
add('idxbr',(lambda k:'set x '+nest('$a([set ',')',k,'').replace(')','])')+'\nset y [string le| a]\n',(50,100,200)))
add('exidx',(lambda k:'set x [expr {'+nest('$a(',')',k,'[string le| a]')+'}]\n',(100,1000,4000)))
add('open',(lambda k:'set x '+'$a([set '*k+'[string le|\n',(50,200,1000)))
add('wideidx',(lambda k:'set x $a('+'[set q]'*k+'[string le| a])\n',(1000,10000)))
add('wideopen',(lambda k:('set x $a(\n'*k)+'[string le| a]\n',(200,1000,3000)))
add('widebrc',(lambda k:'proc p {} {\n'+'uplevel 1 {set c [expr {[string length $x] + 1}]}\n'*k+'set c [string le| a]\n}\n',(500,2000,4000)))
sel=sys.argv[2:] 
with tp.LspSession(d,pathlib.Path(sys.argv[1]).resolve()) as s:
  for n,t in C:
    if sel and not any(n.startswith(x+'-') for x in sel): continue
    f=d/(n+'.tcl'); f.write_text(t.replace('|','',1))
    t0=time.time()
    try:
      u=s.open(f,'tcl8.6'); s.diagnostics_for(u); t1=time.time()
      pre=t[:t.index('|')]
      r=tp.op_completion(s,u,{'line0':pre.count('\n'),'col0':len(pre)-pre.rfind('\n')-1}); t2=time.time()
      print(f'{n:14} len={len(t):7} diag={t1-t0:.2f} comp={t2-t1:.2f} n={r["count"]}',flush=True)
    except Exception as e: print(n,'EXC',time.time()-t0,repr(e)[:200],flush=True); break
