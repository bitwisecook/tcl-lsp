# p.py V bins...: definition words written with their namespace, in oo::define / oo::objdefine, trailing words and bodies; diag against tclsh, opt and minify output against tclsh
import sys,subprocess,os,itertools
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];os.makedirs('t',exist_ok=True);P={}
BODY={'ok':'{x} {set y $x; return [string length $y]}','unset':'{x} {if {$x eq "zz"} {puts $nope}; return 3}','badargs':'{x} {if {$x eq "zz"} {string length}; return 3}','upv':'{x} {variable q; set q 5; incr q; return $q}','cat':'{x} {set k 1; set k 2; return [expr {$k + [string length $x]}]}'}
for d,ns in itertools.product(('class','obj'),('short','full','abs','imp','local')):
    n={'class':'oo::define','obj':'oo::objdefine'}[d];w={'short':'method','full':f'{n}::method','abs':f'::{n}::method','imp':'meth','local':'my_method'}[ns]
    for f,b in BODY.items():
        for form in ('words','body','bodyq','deftwo'):
            t='C' if d=='class' else 'o'
            pre='proc my_method args {puts local}\n' if ns=='local' else ''
            s=pre+'oo::class create C {method base {} {return b}}\nset o [C new]\nproc run {o} {puts [catch {$o m abc} r]:$r; puts [catch {$o base} r]:$r}\n'
            tt='C' if d=='class' else '$o'
            if form=='words': s+=f'puts [catch {{{n} {tt} {w} m {b}}} e]:$e\n'
            elif form=='body': s+=f'puts [catch {{{n} {tt} {{\n  {w} m {b}\n}}}} e]:$e\n'
            elif form=='bodyq': s+=f'{n} {tt} {{\n  {w} m {b}\n}}\n'
            else: s+=f'{n} {tt} {w} m {{x}} {{return first}}\n{n} {tt} {w} m {b}\n'
            s+='run $o\n';P[f'{d}.{ns}.{f}.{form}']=s
def run(f):
    r=subprocess.run(['tclsh'+V,f],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);return r.returncode,r.stdout,r.stderr.split('\n')[0]
def one(k):
    f=f't/{V}.{k}.tcl';open(f,'w').write(P[k]);o=run(f);R={}
    for b in B:
        d=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V,f],capture_output=True,text=True).stdout;bad=[]
        for c in (['opt','--profile','full'],['minify'],['minify','--compact'],['minify','--aggressive']):
            g=f'{f}.{b}';open(g,'w').write(subprocess.run(['../../bin/tcl-'+b,*c,'--dialect','tcl'+V,f],capture_output=True,text=True).stdout)
            if run(g)!=o:bad.append(c[-1])
        R[b]=(bad,sorted({l.split()[2] for l in d.split("\n") if f in l and len(l.split())>2}))
    return k,o,R
if __name__=='__main__':
    with ThreadPoolExecutor(6) as e:X=list(e.map(one,P))
    print(V,len(X),'fail',sum(o[0]!=0 for _,o,_ in X))
    for b in B:
        print(b,'wrong',[(k,R[b][0]) for k,_,R in X if R[b][0]][:12])
        c={}
        for k,o,R in X:
            for w in R[b][1]:
                q=k.split('.');c.setdefault((w,q[2]),{}).setdefault(q[0]+'.'+q[1],0);c[(w,q[2])][q[0]+'.'+q[1]]+=1
        for w in sorted(c):print('  ',w,c[w])
