import subprocess,os,itertools
S=os.path.dirname(os.path.abspath(__file__))
def run(t,exe,*a):
    p=S+'/tmpb/f.tcl'; open(p,'w').write(t)
    r=subprocess.run([exe,*a,p],capture_output=True,text=True,errors='replace',timeout=100); return r.stdout,r.returncode
nums=['0','1','-1','7','-7','3','010','0x10','0b11','0o17','1.5','-2.5','1e3','1e20','9223372036854775807','-9223372036854775808','4294967296','2147483648','0.1','true','1_0','abc','""','" 5 "','08','1.0','.5','5.','1e400','Inf']
ex=[f'expr {{{a} {o} {b}}}' for a in nums for b in ['2','-3','0','1.0','0x10','010','64','abc','"2"','3e0'] for o in ['+','-','*','/','%','**','<<','>>','<','==','eq','ne','&','|','^','&&','||','in','ni','lt','>=','!=']]
ex+=[f'expr {{{o}{a}}}' for a in nums for o in ['-','+','!','~']]
fn='abs acos asin atan ceil cos cosh double exp floor int log log10 round sin sinh sqrt srand tan tanh wide bool entier isqrt'.split()
ex+=[f'expr {{{f}({a})}}' for f in fn for a in nums]
ex+=[f'expr {{{f}({a},{b})}}' for f in ['atan2','pow','fmod','hypot','min','max'] for a in ['0','2','-7','1.5','9223372036854775807'] for b in ['3','-2','0.5','0']]
strs=['{}','abc','{a b c}','{a {b c} d}','héé','{ x }','{a,b,,c}','AbC','12','-0x1f','1.50','{a\\nb}','"a\\tb"','ß','日本','{{}}','{a b a}','{b 2 a 1 b 3}','010','{$x}','{[y]}','true','1e5','\\u0000']
for s in strs:
    ex+=[f'{c} {s}' for c in ['string length','string toupper','string tolower','string totitle','string trim','string trimleft','string trimright','string reverse','string bytelength','llength','list','lreverse','lsort','lsort -unique','lsort -decreasing','lsort -integer','lsort -real','lsort -dictionary','lsort -nocase','concat','join','split','format %s','format %d','format %x','format %5s','format %-5s|','format %05d','format %.2f','format %e','format %g','format %c','format %o','format %b','format %u','format %i','format %%','format %5.3s','format %+d','format %#x','format %ld','format %lld','format %hd','dict size','dict keys','dict values','dict create','subst','incr zz','lindex','lassign','append q','lappend r','scan 5']]
    ex+=[f'string is {k} {s}' for k in 'integer double alpha digit alnum upper lower space boolean true false list wideinteger xdigit ascii punct control graph print wordchar'.split()]
    ex+=[f'string is integer -strict {s}']
    for i in ['0','1','end','end-1','-1','99','1+1','end+1','0x1','010']:
        ex+=[f'string index {s} {i}',f'lindex {s} {i}',f'string range {s} 1 {i}',f'string range {s} {i} end',f'lrange {s} 0 {i}',f'lrange {s} {i} end',f'linsert {s} {i} N',f'lreplace {s} {i} {i} N',f'lreplace {s} {i} {i}',f'string replace {s} {i} {i} N',f'string repeat {s} {i}',f'lrepeat {i} {s}']
    for t in strs:
        ex+=[f'string compare {s} {t}',f'string equal {s} {t}',f'string equal -nocase {s} {t}',f'string first {t} {s}',f'string last {t} {s}',f'string match {t}* {s}',f'string map {{a X b YY}} {s}',f'split {s} {t}',f'join {s} {t}',f'lsearch {s} {t}',f'lsearch -exact {s} {t}',f'dict get {s} {t}',f'dict exists {s} {t}',f'concat {s} {t}',f'string trim {s} {t}',f'dict merge {s} {t}',f'string cat {s} {t}',f'dict remove {s} {t}',f'dict set d2 {s} {t}',f'lsearch -all {s} {t}',f'lsearch -inline {s} {t}',f'regexp {t} {s}',f'regsub {t} {s} Z']
ex=list(dict.fromkeys(ex)); print(len(ex),'commands')
pre='set i 0\n'
f=[]; p=0; crash=[]
while p<len(ex):
    part=ex[p:p+500]
    o,rc=run(''.join('if {[catch {'+e+'} r]} {puts "\\nE"} else {puts "\\nO"}\n' for e in part),S+'/jimsh')
    got=[x for x in o.split('\n') if x in('E','O')][:len(part)]
    f+=got; p+=len(got)
    if len(got)<len(part): f.append('E'); crash.append(ex[p]); p+=1
print('jimsh crashes on',len(crash),crash[:8])
ok=[e for e,x in zip(ex,f) if x=='O' and 'srand' not in e]; print('valid in Jim',len(ok))
bad=0;fold=0
for k in range(0,len(ok),60):
    c=ok[k:k+60]; t=''.join(f'puts "{n}:[{e}]"\nset v{n} [{e}]\nputs $v{n}\nputs [{e}]\n' for n,e in enumerate(c))
    w,_=run(t,S+'/jimsh'); g,rc=run(t,S+'/jimfix2','opt','--profile','full','--dialect','jim')
    if rc: print('TOOL rc',rc,k); continue
    fold+=sum(1 for n,e in enumerate(c) if f'\nputs [{e}]\n' not in g and f'\nputs [{e}]\n' in t); import re as R; short=sum(1 for n in range(len(c)) if not R.search(r'^%d:'%n,w,R.M)); cut=globals().get('cut',0)+short
    h,r2=run(g,S+'/jimsh')
    if h!=w:
        for n,e in enumerate(c):
            t=f'puts "<[{e}]>"\nset v [{e}]\nputs $v\nputs [{e}]\n'
            if f'puts "{n}:[{e}]"' in g and f'set v{n} [{e}]' in g: continue
            w1,_=run(t,S+'/jimsh'); g1,_=run(t,S+'/jimfix2','opt','--profile','full','--dialect','jim'); h1,_=run(g1,S+'/jimsh')
            if h1!=w1: bad+=1; print('BAD',e,'| jim',repr(w1[:50]),'| opt',repr(h1[:50]))
print('unseen in output',cut,'folded',fold,'wrong',bad)
