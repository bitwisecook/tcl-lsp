from h2 import *; import random,pickle,sys
def gen(r,ver):
    N=['n','m','k']
    def name(): return r.choice(['$v','$v','$w','"$v"','[set w]','[lindex $names 0]','$names','"q $v"','[list q $w]'])
    def one(): return r.choice(['$v','$w','$v','"$v"','[set w]','[lindex $names 1]'])
    def rd(): x=r.choice(N); return r.choice([f'puts "<${x}>"',f'puts [info exists {x}]',f'puts [catch {{set {x}}} e]$e',f'puts [expr {{${x} eq "5"}}]',f'if {{${x} == 5}} {{puts five}} else {{puts other}}'])
    def bind(d):
        body=block(d-1,1) if d>0 and r.random()<.5 else r.choice(['','puts $n','break','continue','incr k'])
        o=[f'foreach {name()} {{5 6}} {{{body}}}',f'foreach q {{1 2}} {name()} {{5 6}} {{{body}}}',f'foreach {name()} $l {{{body}}}',
           f'unset {one()}',f'catch {{unset {one()}}}',f'upvar 0 {one()} al{r.randint(0,99)}',
           f'set {one()} 5',f'incr {one()}',f'catch {{foreach {name()} 5 {{{body}}}}} r',f'puts [catch {{foreach {name()} 5 {{}}}}]',
           f'puts [catch {{set {one()}}} r]$r',f'if {{[catch {{incr {one()}}} r]}} {{puts bad}} else {{puts $r}}',
           f'puts [if 1 {{set {one()} 5}}]',f'puts [catch {{unset {one()}}}]',f'eval {{foreach {name()} 5 {{}}}}',
           f'upvar 0 {one()} al; catch {{incr al}}; catch {{unset al}}',f'puts [catch {{upvar 0 {one()} b{r.randint(0,99)}}}]',
           f'switch [catch {{set {one()} 5}}] {{0 {{puts ok}} default {{puts no}}}}',
           f'for {{set i 0}} {{$i < 2 && ![catch {{set {one()} 6}}]}} {{incr i}} {{{body}}}',
           f'lassign {{5 6}} {one()} q',f'catch {{error b}} {one()}',f'uplevel 0 [list set {one()} 5]']
        if ver!='8.5': o+=[f'try {{error a}} on error {name()} {{{body if body not in("break","continue") else ""}}}',f'try {{error a}} trap NONE {name()} {{}}',f'lmap {name()} {{5 6}} {{set n}}',f'dict for $names {{5 6}} {{puts $n}}',f'dict filter {{5 6}} script $names {{expr 1}}',f'puts [try {{error a}} on error {name()} {{set n}}]',f'puts [lmap {name()} {{5 6}} {{set n}}]',f'dict map "$v $w" {{5 6}} {{}}',f'try {{foreach {name()} 5 {{}}}} finally {{puts $n}}']
        return r.choice(o)
    def st(d):
        x=r.random(); 
        if x<.3: return f'set {r.choice(N)} {r.choice("567")}'
        if x<.55: return rd()
        if x<.8 or d<=0: return bind(d)
        b=block(d-1,2); c=r.choice(['$c','$n==5','[info exists m]'])
        z=r.randint(0,99)
        return r.choice([f'if {{{c}}} {{\n{b}\n}} else {{\n{block(d-1,1)}\n}}',f'foreach z{z} {{1 2}} {{\n{b}\n}}',f'for {{set j{z} 0}} {{$j{z}<2}} {{incr j{z}}} {{\n{b}\n}}',f'catch {{\n{b}\n}} r{z}; puts $r{z}'])
    def block(d,n): return '\n'.join(st(d) for _ in range(r.randint(1,n)))
    vs=r.choice(['n m','m n','k n','n n'])
    v,w=vs.split()
    init='\n'.join(f'set {x} {r.choice("123")}' for x in N if r.random()<.85)
    body=init+'\n'+'\n'.join(st(2) for _ in range(r.randint(2,6)))+'\n'+rd()
    s=f'set names {{n q}}; set l {{5 6}}; set c 1'
    ctx=r.choice(['proc','proc','top','ns','gl','lam','meth'] if ver!='8.5' else ['proc','top','ns','gl','lam'])
    if ctx=='top': return f'set v {v}; set w {w}\n{s}\n{body}\n'
    p={'proc':f'proc p {{v w}} {{\n{s}\n{body}\n}}\nputs [catch {{p {v} {w}}} e]:$e\n',
     'gl':f'set n 9\nproc p {{v w}} {{\nglobal n\n{s}\n{body}\n}}\nputs [catch {{p {v} {w}}} e]:$e\nputs [info exists n]\n',
     'ns':f'namespace eval zz {{variable v {v} w {w}\n{s}\n{body}\n}}\n',
     'lam':f'puts [catch {{apply {{{{v w}} {{\n{s}\n{body}\n}}}} {v} {w}}} e]:$e\n',
     'meth':f'oo::class create C {{variable m\nmethod p {{v w}} {{\n{s}\n{body}\n}}}}\nputs [catch {{[C new] p {v} {w}}} e]:$e\n'}
    return p[ctx]
if __name__=='__main__':
    seed,cnt=int(sys.argv[1]),int(sys.argv[2]); P=[]
    for i in range(cnt):
        ver=['8.5','8.6','9.0','9.1'][i%4]; P.append((gen(random.Random(seed*100000+i),ver),ver))
    b=sweep(P); pickle.dump(b,open(f'fz{seed}.pk','wb'))
    for r in b: print(r[0],r[2],len(r[1]))
