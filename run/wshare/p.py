"""Renames where two or three scripts share only a helper file: python3 p.py SERVER 8.6     SEED N J
Random: a helper that may define, call, call back, import, evaluate or compute the renamed name; scripts a and b (and all.tcl, which loads both).
BREAK: a script prints something else after the rename (every script is run, before and after)."""
import sys,os,random,collections,importlib.util
H=os.path.dirname(os.path.abspath(__file__));sys.path.insert(0,H+'/../wname')
N0=int(os.environ.get('N','60'));os.environ['KIND']='link';src=open(H+'/../wunrel/p.py').read();src=src[:src.rindex('main()')];g={'__file__':H+'/../wunrel/p.py','__name__':'wunrel'};exec(compile(src,'wunrel','exec'),g)
runall,rename,judge=g['runall'],g['rename'],g['judge'];SEED=int(os.environ.get('SEED','1'));N=N0
D='[file dirname [info script]]'
def S(R,f):return R.choice([f'source [file join {D} {f}]',f'source {D}/{f}',f'set hh {f}\nsource [file join {D} $hh]',f'if {{[info commands hdone] eq ""}} {{source [file join {D} {f}]}}',f'uplevel #0 [list source [file join {D} {f}]]',f'namespace eval :: {{source [file join {D} {f}]}}',f'proc ld f {{uplevel #0 [list source $f]}}\nld [file join {D} {f}]'])
HP=['proc hh1 {} {return h}','proc hdone {} {}','proc callit {} {return [work 7]}','proc callvar {n} {return [$n 7]}','proc test {n b} {puts "$n: [uplevel 1 $b]"}','proc hook {} {if {[info commands work] ne ""} {return [work 8]}; return none}','proc glob_ {} {return [llength [info commands w*k]]}','proc docls {} {return [[C new] work 9]}','proc reg {n} {lappend ::reg $n}','proc runreg {} {foreach n $::reg {puts [$n 3]}}','set reg {}','namespace eval h {proc go {} {return [work 4]}}','namespace eval h {namespace export e\nproc e {} {return [uplevel 1 {work 5}]}}','proc trc {} {trace add execution work enter {apply {args {puts traced}}}}','proc show {} {return [work 1]-[lsort [info procs work]]}','proc mk {} {proc ::made {} {return [work 6]}}','proc setcnt {} {set ::cnt 5}','proc getcnt {} {return $::cnt}','proc ali {} {interp alias {} wk2 {} work}']
HD=['proc work {a} {return hw$a}','oo::class create C {method work {a} {return hm$a}}','set cnt 1','namespace eval lib {namespace export work\nproc work {a} {return l$a}}']
DF={'proc':['proc work {a} {return %s$a}','proc work {a} {return %s[string length $a]}\nproc other {} {return [work 2]}'],'cls':['oo::class create C {method work {a} {return %s$a}}'],'var':['set cnt 3%s']}
US={'proc':['puts [work 1]','puts [callit]','puts [callvar work]','test t1 {work 2}','puts [hook]','reg work\nrunreg','puts [h::go]','puts [h::e]','trc\nputs [work 1]','mk\nputs [made]','ali\nputs [wk2 1]','puts [other]','namespace import -force lib::work\nputs [work 1]','catch {puts [show]}'],'cls':['puts [[C new] work 1]','puts [docls]','set o [C new]\nputs [$o work 2]','oo::class create E {superclass C}\nputs [[E new] work 3]'],'var':['puts $cnt','incr cnt\nputs $cnt','setcnt\nputs $cnt','puts [getcnt]','puts [set ::cnt]']}
def prog(i):
    R=random.Random(SEED*1000+i);k=R.choice(['proc','proc','cls','var']);fs={'helper.tcl':'\n'.join(R.sample(HP,R.randint(3,10))+(R.sample(HD,1) if R.random()<.35 else []))+'\n'};m=[]
    for n in 'ab' if R.random()<.7 else 'abc':
        kk=k if R.random()<.8 else R.choice(['proc','cls','var']);d=[R.choice(DF[kk])%n] if R.random()<.85 else [];u=[]
        for _ in range(R.randint(1,3)):
            x=R.choice(US[kk]);u.append('catch {'+x+'}' if R.random()<.35 else x)
        s=[S(R,'helper.tcl')];p=s+d if R.random()<.7 else d+s;fs[f'{n}.tcl']='\n'.join(p+u)+'\n';m.append(f'{n}.tcl')
    if R.random()<.2:fs['all.tcl']='\n'.join(f'source [file join {D} {x}]' for x in m)+'\n';m.append('all.tcl')
    if R.random()<.2:fs['mid.tcl']=S(R,'helper.tcl')+'\nproc midp {} {return [work 1]}\n';fs['a.tcl']=fs['a.tcl'].replace('helper.tcl','mid.tcl')
    return fs,m
def one(i):
    fs,m=prog(i);b=runall(fs,m);ok=[x for x,y in zip(m,b) if not y[0]]
    if not ok:return i,None,None,fs
    b=runall(fs,ok);r={}
    for w in('work','cnt'):r.update(rename(fs,sorted(fs),[w]))
    return i,r,judge(fs,ok,r,['work','cnt'],b,{}),fs
from concurrent.futures import ThreadPoolExecutor
K=[int(x) for x in os.environ['ONLY'].split(',')] if os.environ.get('ONLY') else range(N);t=collections.Counter()
with ThreadPoolExecutor(int(os.environ.get('J','2'))) as e:
    for i,r,j,fs in e.map(one,K):
        if r is None:t['base fails']+=1;continue
        t.update(j.values());B=[k for k in j if j[k]=='BREAK']
        for k in B:print('BREAK',SEED,i,*k,r[k][1],flush=True)
        if B and os.environ.get('SHOW'):[print('---',f,'\n'+x) for f,x in fs.items()]
print('TOTAL',len(K),'folders',dict(t))
