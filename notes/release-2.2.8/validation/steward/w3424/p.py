# commands inside array indexes and brace-led words: does tcl opt still see their reads and writes?
import subprocess,sys,os,itertools
from concurrent.futures import ThreadPoolExecutor
S='/Users/jimd/src/tcl-lsp-steward/bin/tcl-'
V=os.environ.get('V','8.6');TS=f'/usr/local/bin/tclsh{V}'
import re
ERR={'err':'error boo {} {A B}','err1':'error boo','unk':'nosuchcmd','expr':'expr {1/0}','open':'open /nonexistent/x','proc':'bad 1','nestc':'catch {error in}; error boo','ret':'return -code error -errorcode {X Y} zz','lind':'incr nosuch(1','rd':'set nosuchvar'}
WAY={'c':'catch {%s}','cm':'catch {%s} m','cs':'set rc [catch {%s} m]','ife':'if {[catch {%s} m]} {set hit 1}','ifn':'if {![catch {%s}]} {set hit 0}','ev':'eval {catch {%s}}','lp':'foreach q {1 2} {catch {%s}}','inp':'proc w {} {catch {%s}}; w','ns':'namespace eval nn {catch {%s}}','br':'catch [list eval {%s}]'}
RDS={'code':'puts $errorCode','info':'puts [string range $errorInfo 0 5]','gl':'puts $::errorCode','cmp':'if {$errorCode eq "none"} {puts same} else {puts changed}','app':'append errorCode Z; puts $errorCode','proc':'proc g {} {global errorCode; return $errorCode}; puts [g]','over':'set errorCode q; puts $errorCode','ex':'puts [info exists errorCode]','sw':'switch -- $errorCode {none {puts N} default {puts O}}'}
P={}
for (a,x),(b,y),(c,z) in itertools.product(ERR.items(),WAY.items(),RDS.items()):
    P[f'{a}.{b}.{c}']='proc bad {n} {error bad$n {} {P Q}}\nset hit 9\nset errorCode none\nset errorInfo zz\n'+(y%x)+'\n'+z+'\nputs $hit\n'
def run(f):
    r=subprocess.run([TS,f],capture_output=True,text=True,timeout=20);return r.returncode,r.stdout,r.stderr.split('\n')[0]
def f(a):
    k,s,b=a;p=f't/{V}-{b}-{k}.tcl';open(p,'w').write(s);w=run(p)
    if w[0]: return k,'skip',None
    o=subprocess.run([S+b,'opt','--profile','full','--dialect','tcl'+V,p],capture_output=True,text=True).stdout
    open(p+'.o','w').write(o);g=run(p+'.o');return k,('ok' if g==w else 'BAD'),(w,g)
if __name__=='__main__':
    part,b=sys.argv[1],sys.argv[2];i,n=map(int,part.split('/'))
    I=[(k,s,b) for j,(k,s) in enumerate(P.items()) if j%n==i]
    with ThreadPoolExecutor(8) as e:R=list(e.map(f,I))
    bad=[r for r in R if r[1]=='BAD'];open(f'out-{V}-{b}-{i}of{n}','w').write('\n'.join(map(str,bad)))
    print(V,b,part,len(R),'run',sum(r[1]!='skip' for r in R),'wrong',len(bad))
