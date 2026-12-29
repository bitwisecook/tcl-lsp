# p.py V new old...: procedures redefined, renamed or deleted in branches, loops and helpers, between calls through a chain of bodies.
# 1. diag of `new` must equal diag of each old build (use it for a change that only makes the walk faster). 2. opt and minify output must behave as the original,
#    with the branch taken and not taken. 3. E00x/W123 where neither run raises is a false warning. SHARE=i/n runs a part.
import sys,os,re,subprocess,itertools,collections
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:];R='/tmp/steward';R=os.environ.get('ROOT',R);T=f'{R}/bin/tclsh{V}';os.makedirs('t',exist_ok=True)
BASE='set log {}\nproc r {a} {upvar 1 v v; append v r$a}\nproc q {a} {upvar 1 v v; append v q; r $a}\nproc p {a} {upvar 1 v v; append v p; q $a}\nproc spare {a} {upvar 1 v v; append v s$a}\nproc two {a b} {upvar 1 v v; append v t$a$b}\nset c [info exists ::env(TAKE)]\n'
CH={ # changes; X is the procedure that changes
'same':'proc X {a} {upvar 1 v v; append v N$a}','opt':'proc X {a {b 2}} {upvar 1 v v; append v O$a$b}','arity':'proc X {a b} {upvar 1 v v; append v A$a$b}','noarg':'proc X {} {upvar 1 v v; append v Z}',
'novar':'proc X {a} {return $a}','del':'rename X {}','away':'rename X X_old','swap':'rename X X_old; rename spare X','swap2':'rename X X_old; rename two X','back':'rename X tmp; rename tmp X',
'delnew':'rename X {}; proc X {a} {upvar 1 v v; append v D$a}','wrap':'rename X X_old; proc X {a} {upvar 1 v v; append v W; X_old $a}','alias':'rename X {}; interp alias {} X {} spare','rec':'proc X {a} {upvar 1 v v; append v R; if {$a > 0} {X [expr {$a-1}]}}'}
WR={'plain':'@','if':'if {$c} {@}','if1':'if {1} {@}','if0':'if {0} {@}','else':'if {$c} {} else {@}','both':'if {$c} {@} else {set log x}','while':'set i 0\nwhile {$i < $c} {@\nincr i}','for':'for {set i 0} {$i < 1} {incr i} {@}','each':'foreach i [lrange {1} 0 [expr {$c-1}]] {@}',
'catch':'catch {@}','sw':'switch -- $c {1 {@} default {set log y}}','help':'proc h {} {@}\nif {$c} {h}','help2':'proc h {} {uplevel #0 {@}}\nh','eval':'eval {@}','ns':'namespace eval :: {@}','brk':'while {1} {if {!$c} {break}\n@\nbreak}','ifloop':'foreach i {1 2} {if {$c && $i == 2} {@}}'}
US={'one':'set v {}\np 1\nputs $v\nCHG\nset v {}\np 1\nputs $v','first':'CHG\nset v {}\np 1\nputs $v','direct':'set v {}\nX 1\nCHG\nX 1\nputs $v','loop':'set v {}\nforeach k {1 2} {p $k\nif {$k == 1} {CHG}}\nputs $v','fn':'proc run {} {set v {}\np 1\nCHG\np 2\nreturn $v}\nputs [run]','read':'CHG\nunset -nocomplain v\np 1\nputs $v','twice':'set v {}\nCHG\np 1\ncatch {CHG}\np 2\nputs $v'}
if float(V)<8.5:US['read']=US['read'].replace('unset -nocomplain v','catch {unset v}')
P={}
for (cn,c),(wn,w),(un,u),x in itertools.product(CH.items(),WR.items(),US.items(),'pqr'):
    if wn=='help2' and un=='fn':continue
    if un=='fn':w=w.replace('$c','$::c')
    P[f'{cn}.{wn}.{un}.{x}']=BASE+u.replace('CHG',w.replace('@',c)).replace('X',x)+'\n'
i,n=map(int,os.environ.get('SHARE','1/1').split('/'));K=sorted(P)[i-1::n]
def tc(p,take):
    e={k:v for k,v in os.environ.items() if k!='TAKE'}
    if take:e['TAKE']='1'
    try:r=subprocess.run([T,p],capture_output=True,text=True,timeout=20,env=e);return r.stdout,r.returncode,r.stderr.split('\n')[0]
    except subprocess.TimeoutExpired:return 'timeout',1,''
def f(k):
    p=f't/{V}-{k}.tcl';open(p,'w').write(P[k]);w=[tc(p,0),tc(p,1)];o={}
    for b in B:
        t=f'{R}/bin/tcl-{b}';d='--dialect';g=subprocess.run([t,'diag',d,'tcl'+V,p],capture_output=True,text=True).stdout
        g=sorted({(int(m[1]),m[3],m[4][:90]) for m in re.finditer(r':(\d+):(\d+): \w+ +([A-Z]+\d+) +(.*)',g)});bad=[]
        for how,a in (('opt',['opt',d,'tcl'+V,p]),('full',['opt',d,'tcl'+V,'--profile','full',p]),('min',['minify',d,'tcl'+V,p])):
            s=subprocess.run([t]+a,capture_output=True,text=True).stdout;z=f't/{V}-{b}-{how}-{k}.tcl';open(z,'w').write(s)
            for j in (0,1):
                h=tc(z,j)
                if (h[:2]!=w[j][:2]) and w[j][1]==0:bad.append(how+str(j))
        o[b]=(g,bad)
    return k,w,o
with ThreadPoolExecutor(int(os.environ.get('J','6'))) as e:D=list(e.map(f,K))
print(V,len(D),'programs; neither run raises:',sum(w[0][1]==0==w[1][1] for _,w,_ in D),'; one raises:',sum(w[0][1]!=w[1][1] for _,w,_ in D))
for b in B:
    wr=[k+':'+','.join(o[b][1]) for k,w,o in D if o[b][1]];fa=[(k,x[1]) for k,w,o in D if w[0][1]==0==w[1][1] for x in o[b][0] if re.match('E00|W123|W210',x[1])]
    si=[k for k,w,o in D if w[0][1]!=0!=w[1][1] and not any(re.match('E00|W123|W210',x[1]) for x in o[b][0])]
    print(' ',b,'rewrite wrong',len(wr),wr[:12]);print('   false',len(fa),dict(collections.Counter(c+' '+k.split('.')[0]+'.'+k.split('.')[1] for k,c in fa).most_common(12)));print('   silent where both runs raise',len(si),dict(collections.Counter(k.split('.')[0] for k in si)))
for b in B[1:]:
    df=[(k,sorted(set(o[B[0]][0])-set(o[b][0])),sorted(set(o[b][0])-set(o[B[0]][0]))) for k,w,o in D if o[B[0]][0]!=o[b][0]]
    print('diag',B[0],'vs',b,'differs in',len(df));[print('  ',k,'NEW',x,'GONE',y) for k,x,y in df[:15]]
