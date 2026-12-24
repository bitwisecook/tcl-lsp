import random,subprocess,sys,os
T='/home/user/tcl-lsp/tmp/'
SH={'8.4':'tcl8.4.20','8.5':'tcl8.5.19','8.6':'tcl8.6.18','9.0':'tcl9.0.5','9.1':'tcl9.1.0'}
seed=int(sys.argv[1]); rel=sys.argv[2]; binr=sys.argv[3]; prof=sys.argv[4:] ; R=random.Random(seed)
vals=['5','-3','0','1','0x10','010','1.5','{ 5 }','{1 + 0}','{a b}','abc','{}','{$a}','{[f]}','"\\}"','"\\{"','"a\\\\"','{"}','yes','{x;y}','{#}','"\\]"','1e3','+5','{a $b}','"a \\{ b"','"\\\\\\{"','{$}','{a"b c}','5+3','-1','2','"p\\tq"','"p\\nq"','::','{*}',"{(x)}",'true','{0 }']
if rel=='8.4': vals.remove('{*}')
args=['5','-3','0','1','0x10','010','1.5','{ 5 }','{a b}','abc','{}','{$a}','"\\}"','{1 > 2}','2','{[f]}']
def op(d=0):
    r=R.random()
    if r<.30: return R.choice(['$k','$l','${k}'])
    if r<.50: return R.choice(['$a','$i'])
    if r<.62: return R.choice(['0','1','2','-1','3','0x10','1.5'])
    if r<.70: return R.choice(['"$k"','"x$l"','"$k $a"','{a b}','""','"\\}"','"a\\$b"','"yes"','"\\{$l"'.replace('\\{','')])
    if r<.80: return R.choice(['[string length $a]','[string length $k]','[string length "$l"]','[expr {%s}]'%ex(d+1),'[f]','[llength [list $k $l]]','[string length "x$a"]','[expr 1 + 2]','[incr i]'])
    if d>3: return '$i'
    if r<.9: return '('+ex(d+1)+')'
    return R.choice(['-','!','~','+'])+op(d+1)
B=['+','-','*','==','!=','<','>','<=','>=','&&','||','&&','||','eq','ne','&','|','^','<<','%','/']+([] if rel=='8.4' else ['**'])
def ex(d=0):
    r=R.random()
    if d>3 or r<.2: return op(d)
    if r<.33: 
        return '%s ? %s : %s'%(R.choice([op(d),'(%s)'%ex(d+1)]),ex(d+1) if R.random()<.5 else op(d),op(d))
    if r<.45: return '[string length %s] %s 0'%(R.choice(['$a','$k','"$l"','"$a$k"','{x}','x$a']),R.choice(['==','!=']))
    return '%s %s %s'%(op(d),R.choice(B),op(d))
def word():
    return ''.join(R.choice(['$k','$l','$a','${k}','x','\\$','\\x4','$','\\\\',' ','-',':','{$l}','\\{','\\}','[f]','[string length $k]','[expr {%s}]'%ex(2),'\\[',';','[string range abc 0 1]','[string length abc]','(',')','\\4']) for _ in range(R.randint(1,4)))
def cw():
    return ''.join(R.choice(['$k','$l','$a','$i','==','&&1','+1','1','<3','!','-','%8','||0','*2','.5','[f]','==$k']) for _ in range(R.randint(1,3)))
def st(d=0):
    r=R.random()
    if r<.2: return 'lappend r [expr {%s}]'%ex()
    if r<.28: return 'set t [expr {%s}]; lappend r $t'%ex()
    if r<.33: return 'if {%s} {lappend r Y} else {lappend r N}'%ex()
    if r<.40: return 'if {%s} {lappend r Y} elseif {%s} {lappend r Z} else {lappend r N}'%(ex(),ex())
    if r<.50: return 'if %s {lappend r Y} else {lappend r N}'%cw()
    if r<.54: return 'if {%s} {lappend r Y} elseif %s {lappend r Z} else {lappend r N}'%(ex(),cw())
    if r<.70: return 'lappend r "%s"'%word()
    if r<.75: 
        w=word().replace(' ','').replace(';','')
        return 'lappend r z%s'%w
    if r<.83: return 'foreach q %s {lappend r <$q>}'%R.choice(['[list $k $a]','$l $k'.split()[0]+'$a','"$k $l"','[expr {%s}]'%ex(2)])
    if r<.88: return 'append s "%s"; append s %s; lappend r $s'%(word(),R.choice(['$k','"$l "','" $k"','${l}']))
    if r<.92: return 'g $l "$k%s" [expr {%s}]'%(R.choice(['',' ','x']),ex(2))
    if r<.95: return 'set u [g $k "[string length $l]$l"]; lappend r $u'
    return 'while {%s} {incr n; lappend r w; if {$n > 2} break}'%ex()
def balanced(s):
    n=0;i=0
    while i<len(s):
        if s[i]=='\\': i+=2; continue
        n+= (s[i]=='{')-(s[i]=='}'); 
        if n<0: return False
        i+=1
    return n==0
out=['proc f {} {return 1}','proc g {args} {global G; lappend G $args; return [llength $args]}']
if rel=='8.4': pass
N=60; names=[]
for n in range(N):
    while 1:
        b=[st() for _ in range(R.randint(1,3))]
        if all(map(balanced,b)): break
    pre=['set k '+R.choice(vals),'set l '+R.choice(vals),'set s h','set r {}','set n 0','set i '+R.choice(['0','1','5'])]
    body='\n    '.join(pre+b+['return $r'])
    names.append(body)
    out.append('proc p%d {a} {\n    %s\n}'%(n,body))
    for v in R.sample(args,4): out.append('set G {}; puts "%d:[catch {p%d %s} m]:$m:$G"'%(n,n,v))
src='\n'.join(out)+'\n'
d='/tmp/claude-0/s/020801056972/scratchpad/review-a/fz%d_%s'%(seed,rel); os.makedirs(d,exist_ok=True)
open(d+'/a.tcl','w').write(src)
x=subprocess.run([T+binr,'opt',*prof,'--no-colour','--dialect','tcl'+rel,d+'/a.tcl'],capture_output=True)
if x.returncode: print('TOOLFAIL',seed,x.stderr[-500:]); sys.exit()
open(d+'/b.tcl','wb').write(x.stdout)
def run(f):
    c=subprocess.run([T+SH[rel]+'/unix/tclsh',f],capture_output=True,cwd=d,env={**os.environ,'TCL_LIBRARY':T+SH[rel]+'/library'},timeout=50); return c.stdout.decode('latin1'),c.stderr.decode('latin1')[:200]
A,B=run('a.tcl'),run('b.tcl')
import re
sp=lambda t:dict((int(m.group(1)),m.group(2)) for m in [re.match(r'(\d+)(.*)',c,re.S) for c in []])
def group(t):
    g={}; cur=None
    for ln in t.split('\n'):
        m=re.match(r'(\d+):[01]:',ln)
        if m: cur=int(m.group(1))
        g.setdefault(cur,[]).append(ln)
    return g
ga,gb=group(A[0]),group(B[0])
if A[1]!=B[1]: print('STDERR',seed,A[1],B[1])
o=x.stdout.decode('latin1')
norm=lambda l:[re.sub(r'(?s)expected boolean value but got[^:]*|can.t use [^:]*','ERR',s) for s in l]
bad=[n for n in ga if norm(ga[n])!=norm(gb.get(n,[]))]
print('seed',seed,rel,'bad',len(bad))
for n in bad[:int(os.environ.get('M','4'))]:
    m=re.search(r'(?s)proc p%d \{a\} .*?(?=\nset G)'%n,o)
    print('--- p%d\n%s\n>>>\n%s'%(n,names[n],m.group(0) if m else '?'))
    for u,v in zip(ga[n],gb.get(n,['']*9)):
        if u!=v: print('  want',u,'\n  got ',v); 
