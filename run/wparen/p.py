# p.py V new old...: literals in parentheses (quoted, braced, nested, numbers in many spellings) next to every operator, in both arms of ?: and as function arguments, while
# constants are propagated around them; `opt`, `opt --profile full` and `minify` output must print what the original prints. SEED, N, SHARE=i/n.
import sys,os,re,random,subprocess,collections
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];v=float(V);os.makedirs('t',exist_ok=True);R=random.Random(int(os.environ.get('SEED','1')))
C=['0','1','2','3','7','-1','-7','+5','010','0x10','0x1F','007','08','1.0','1.50','.5','5.','1e3','1E-2','-0.0','0.1','1e20','1e400','9223372036854775807','9223372036854775808','-9223372036854775808','2147483648','4294967296','true','yes','off','false','abc','{}','{ 5 }','{5 }','{a b}','{1 2}','0b101','0o17','0d9','1_000','Inf','NaN','x1','{-}','0x','1e','{0x1 }','é','{\\x41}','"a\\tb"']
OP=['+','-','*','/','%','==','!=','<','>','<=','>=','&&','||','&','|','^','<<','>>','eq','ne']+(['**','in','ni'] if v>=8.5 else [])+(['lt','ge'] if v>=9 else [])
F1=['int','double','round','abs','wide','sqrt','ceil','floor','fmod']+(['bool','entier','isqrt','min','max'] if v>=8.5 else [])
S=['string length $a','string index $a 0','string range $a 0 1','string toupper $a','string equal $a $b','string compare $a $b','string is integer $a','string is double $a','string is boolean $a','string is integer -strict $a','string trim $a','string repeat $a 2','string match $a $b','string first $b $a','llength $a','lindex $a 0','lindex $a end','list $a $b','lrange $a 0 0','lappend a $b','append a $b','concat $a $b','join $a ,','split $a {}','format %d $a','format %s $a','format %5.2f $a','format %x $a','format %c $a','scan $a %d','incr a','incr a $b','incr a -1','lsort [list $a $b]','lsort -integer [list $a $b]','lsearch [list $a $b] $b','expr $a','expr $a+$b','expr "$a"','subst {$a[set b]}','eval set c $a','set c $a$b','set c "$a $b"','set c -$a','regexp $a $b','regsub -all $a $b x','string map [list $a z] $b','lreplace $a 0 0','lindex [list $a $b] 1']+(['lassign $a c d','lrepeat 2 $a','lreverse $a','dict create $a $b','string reverse $a'] if v>=8.5 else [])
op=lambda:R.choice(OP)
def ex(d=0):
    r=R.random()
    if d>2 or r<.3:return R.choice(['$a','$b','$a','$b',R.choice(C[:28]),'"%s"'%R.choice(['a','1','01','1.0',''])])
    if r<.75:return f'{ex(d+1)} {op()} {ex(d+1)}'
    if r<.83:return f'({ex(d+1)})'
    if r<.89:return R.choice('-+!~')+R.choice(['$a','$b','('+ex(d+1)+')'])
    if r<.95:
        f=R.choice(F1);return f'{f}({ex(d+1)}'+(f', {ex(d+1)})' if f in('fmod','min','max') else ')')
    return f'{ex(d+1)} ? {ex(d+1)} : {ex(d+1)}'
def st():
    r=R.random()
    if r<.45:return 'return [expr {%s}]'%ex()
    if r<.6:return 'if {%s} {return y$a} else {return n$b}'%ex()
    if r<.66:return 'switch %s $a {%s {return one} %s {return two} default {return d}}'%(R.choice(['--','-exact --','-glob --']),R.choice(C),R.choice(C))
    if r<.72:return 'set r {}; for {set i $a} {$i < $b} {incr i} {append r $i,; if {[string length $r] > 20} break}; return $r'
    if r<.76:return 'set r {}; while {%s} {append r w; set a $b; if {[string length $r] > 4} break}; return $r$a'%ex()
    if r<.82:return 'set c [expr {%s}]; %s; return $c$a$b'%(ex(),R.choice(['set a $c','set b [expr {$c}]','incr a','append b $c']))
    return 'return [%s]$a'%R.choice(S)
L=['"a"','"a b"','""','"5"','"010"','"1.0"','"[set y 3]"','"$y"','"a\\tb"','{a}','{a b}','{}','{5}','{$y}','{[x]}','5','5.','.5','010','0x1F','1e3','08','1.50','-3','+5','-0.0','9223372036854775808','true','no','$y','[set y]','"true"','{1 }',' 7 ','"("','"}"','{a"b}','"é"','"a;b"','"#"','"\\x41"','"\\$y"']+(['0b11','0o17'] if v>=8.5 else [])+(['1_0'] if v>=9 else [])
def lit():
    r=R.random();x=R.choice(L)
    return f'({x})' if r<.6 else f'(({x}))' if r<.75 else f'( {x} )' if r<.85 else x
def at():return R.choice(['$x','$b','$b','$b',lit(),lit(),lit(),R.choice(['1','3','"a"','$b'])])
def e2(d=0):
    r=R.random()
    if r<.2 or d>2:return at()
    if r<.55:return f'{e2(d+1)} {R.choice(OP)} {e2(d+1)}'
    if r<.8:return f'{e2(d+1)} ? {lit() if R.random()<.6 else e2(d+1)} : {lit() if R.random()<.6 else e2(d+1)}'
    if r<.88:
        f=R.choice(F1);return f'{f}({e2(d+1)}'+(f', {e2(d+1)})' if f in('fmod','min','max') else ')')
    if r<.94:return R.choice('-+!~')+at()
    return f'({e2(d+1)})'
P={}
for i in range(int(os.environ.get('N','1000'))):
    x=e2();b=R.choice(['5','0x1F','abc','{a b}','1.50','08','-3','{}','true']);y=R.choice(['1','q','2.5']);r=R.random()
    if '$b' not in x:x=R.choice([f'$x > $b ? {x} : {lit()}',f'$x eq $b ? {lit()} : {x}',f'$b ne "z" && ({x}) ne "k"' ])
    s='set c [expr {%s}]; return <$c$x>'%x if r<.45 else 'return [expr {%s}]'%x if r<.6 else 'if {%s} {return y$b} else {return n}'%x if r<.72 else 'set c [expr {%s}]; append c $b; return $c'%x if r<.82 else 'set r {}; while {%s} {append r w; set b 9; if {[string length $r]>3} break}; return $r'%x if r<.9 else 'return [list [expr {%s}] $b]'%x
    P[f'{i:05}']='proc p {x} {set b %s; set y %s; %s}\n'%(b,y,s)+''.join('if {[catch {p %s} m]} {puts "1:$errorCode|[string map {\\n { }} $m]"} else {puts 0:$m}\n'%q for q in'1a')
i,n=map(int,os.environ.get('SHARE','1/1').split('/'));K=sorted(P)[i-1::n]
for k in K:open(f't/{V}.{k}.tcl','w').write(f'# @@{k}@@\n'+P[k])
def run(f):
    try:r=subprocess.run(['tclsh'+V,f],capture_output=True,timeout=20,stdin=subprocess.DEVNULL);return r.returncode,r.stdout
    except subprocess.TimeoutExpired:return 'T',b''
# steward, 30 Dec 09:25Z: an error before and after may change its text and its errorCode; that is counted apart as `error differs`
nt=lambda w:(w[0],re.sub(rb'(?m)^1:.*$',rb'1:',w[1]))
def opt(a):
    b,h,L=a
    if h=='minify':return b,h,{k:subprocess.run(['../../bin/tcl-'+b,'minify','--dialect','tcl'+V,f't/{V}.{k}.tcl'],capture_output=True,text=True).stdout for k in L}
    r=subprocess.run(['../../bin/tcl-'+b,*h.split(),'--dialect','tcl'+V]+[f't/{V}.{k}.tcl' for k in L],capture_output=True,text=True);o={}
    for x in re.split(r'(?m)^(?=# @@)',r.stdout):
        m=re.match(r'# @@(.*?)@@',x)
        if m:o[m[1]]=re.split(r'(?m)^# ---',x)[0]
    if len(L)>1 and set(o)!=set(L):return b,h,{k:t for k0 in L for k,t in opt((b,h,[k0]))[2].items()}
    if set(o)!=set(L):print('PANIC',b,h,L,r.stderr[:200].replace('\n',' '));return b,h,{L[0]:'PANIC'}
    return b,h,o
def chk(a):
    b,h,k,t=a;g=f't/{V}.{k}.{b}.{h.replace(" ","")}.out';open(g,'w').write(t);w=run(g);return b,h,k,nt(w)==nt(W[k]),w!=W[k],t.strip()!=(f'# @@{k}@@\n'+P[k]).strip()
with ThreadPoolExecutor(5) as e:
    W=dict(zip(K,e.map(run,[f't/{V}.{k}.tcl' for k in K])));H=('opt','opt --profile full','minify');J=[]
    for b,h,o in e.map(opt,[(b,h,K[j:j+60]) for b in B for h in H for j in range(0,len(K),60)]):J+=[(b,h,k,t) for k,t in o.items()]
    X=list(e.map(chk,J))
bad=collections.defaultdict(set);txt=collections.Counter()
for b,h,k,ok,d,c in X:
    if not ok:bad[b,h].add(k)
    elif d:txt[b,h]+=1
print(V,len(K),'programs, tclsh errors',sum(w[1].startswith(b'1:') for w in W.values()))
for b in B:
    for h in H:print(b,h,'changed',sum(c for x,y,_,_,_,c in X if (x,y)==(b,h)),'wrong',len(bad[b,h]),sorted(bad[b,h])[:10],'error differs',txt[b,h])
for o in B[1:]:
    for h in H:
        l=sorted(bad[B[0],h]-bad[o,h]);print('vs',o,h,'WORSE',len(l),l[:30],'better',len(bad[o,h]-bad[B[0],h]))
