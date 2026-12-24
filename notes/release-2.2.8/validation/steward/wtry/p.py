# try statements: body, handlers, finally, and reads or writes of one variable around them
import subprocess,sys,os
from concurrent.futures import ThreadPoolExecutor
S='/Users/jimd/src/tcl-lsp-steward/bin/tcl-';V=os.environ.get('V','8.6');v=float(V);P={}
B={'set':'set n 5','inc':'incr n','rd':'puts "b$n"','rds':'set q $n; set n 6','rdx':'set q [expr {$n eq "41"}]','app':'append n x; set q [string length $n]','err':'incr n; error E','thr':'set n 5; throw {A B} T','ret':'set n 6; return R$n','brk':'incr n; break','cnt':'incr n; continue','nest':'try {incr n; error in} on error {e} {incr n 10}','if':'if {$t} {set n 5}','ife':'if {$t} {error e1}; set n 5','cat':'catch {incr n; error z}; incr n','call':'bump n','fe':'foreach n {1 2} {}','arr':'set a(k) $n; set n 5','two':'set n 5; set m $n','emp':'','un':'unset n'}
H={'none':'','err':'on error {e} {puts "h$n"}','errw':'on error {e} {incr n 100}','errs':'on error {n o} {puts "s$n"}','ok':'on ok {r} {puts "ok$r"}','okw':'on ok {n} {}','dash':'on ok {r} - on error {e} {puts "d$n"}','trap':'trap {A} {m o} {set n 7} trap {} {m} {puts "t$n"}','fin':'finally {puts "f$n"}','finw':'finally {set n 9}','both':'on error {e} {set n 3} finally {puts "g$n"}','all':'on ok {} {incr n} on error {} {incr n 2} on return {} {incr n 3} on break {} {incr n 4} finally {incr n 50}','q':'on error "e" "puts {q}; set n 2"'}
P={}
for b,x in B.items():
  for h,y in H.items():
    t=f'try {{{x}}} {y}'.rstrip()
    for f,z in {'use':'%s; puts $n','fold':'%s; if {$n == 41} {puts same} else {puts diff}; puts [expr {$n * 2}]','ow':'%s; set n 1; puts $n','res':'set r [%s]; puts <$r>$n','last':'%s','loop':'foreach i {1 2} {%s}; puts [list i $i $n]'}.items():
      P[f'{b}.{h}.{f}']='proc bump {nm} {upvar 1 $nm x; incr x 3}\nproc p {t} {set n 41; set q 0; foreach once 1 {'+z.replace('%s',t)+'}; return "$q[info exists n]"}\nputs [catch {p 1} m]:$m\nputs [catch {p 0} m]:$m\n'
def tc(p):
    try:r=subprocess.run([f'/usr/local/bin/tclsh{V}',p],capture_output=True,text=True,timeout=6)
    except subprocess.TimeoutExpired:return 99,'',''
    return r.returncode,r.stdout,r.stderr.split('\n')[0]
def f(a):
    k,s,b=a;p=f't/{V}-{b}-{k}.tcl';open(p,'w').write(s);w=tc(p)
    if w[0]==99:return k,'skip',w
    r=subprocess.run([S+b,'opt','--profile','full','--dialect','tcl'+V,p],capture_output=True,text=True);assert r.stdout,(k,r.stderr)
    open(p+'.o','w').write(r.stdout);g=tc(p+'.o');return k,('ok' if g==w else 'BAD'),(w,g)
if __name__=='__main__':
    i,n=map(int,sys.argv[1].split('/'))
    for b in sys.argv[2:]:
        I=[(k,s,b) for j,(k,s) in enumerate(P.items()) if j%n==i]
        with ThreadPoolExecutor(8) as e:L=list(e.map(f,I))
        bad=[r for r in L if r[1]=='BAD'];open(f'out-{V}-{b}-{i}of{n}','w').write('\n'.join(map(str,bad)));fam={}
        for r in bad:x=r[0].split('.')[0];fam[x]=fam.get(x,0)+1
        print(V,b,len(P),len(L),'skip',sum(r[1]=='skip' for r in L),'wrong',len(bad),fam)
