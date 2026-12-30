"""woren: random TclOO programs for renlib.py (independent of oogen.py): SEED=1 N=200 python3 gen.py SERVER 8.6|9.0,9.1 [REGEX]"""
import os,random,re
from renlib import add,main,NEW
R=random.Random(int(os.environ.get('SEED','1')));N=int(os.environ.get('N','200'));NINE=os.environ.get('NINE')
ch=R.choice
def prog(i):
    nc=R.randint(1,4);C=['Alpha','Beta','Gamma','Delta'][:nc];M=['ping','pong','Hid','sum'];sup={};out=[];parts=[]
    pub=['ping','pong','sum']
    def body(c,m):
        o=[f'puts {c[0]}{m[0]}',f'puts "{m} {c}"','incr cnt; puts $cnt','puts $cnt','return $cnt',f'set {ch(["cnt","loc"])} 4; puts ok']
        if m!='Hid':o+=['my Hid','my Hid; puts $cnt','[self] Zed','catch {my Hid} r; puts $r','set m Hid; my $m','foreach m {Hid} {my $m}','puts [expr {[string length [self method]] > 0}]','lib','puts [llength [info object methods [self] -all]]','uplevel 1 {set z 1}','eval {my Hid}','after 0 [namespace code {my Hid}]; update','{*}[list my Hid]','tailcall my Hid','my variable tot; incr tot; puts $tot','my variable cnt; puts $cnt','trace add variable cnt read {apply {args {puts tr}}}; set q $cnt; trace remove variable cnt read {apply {args {puts tr}}}','upvar 0 cnt al; incr al; puts $cnt','set [my varname cnt] 9; puts $cnt','dict set tab k 1; puts [dict get $tab k]','set arr(cnt) 2; puts $arr(cnt)','lassign {1 2} cnt loc; puts $cnt$loc','foreach cnt {1 2} {}; puts $cnt','puts [info exists cnt]','puts [subst {$cnt}]','puts [expr {$cnt + [string length cnt]}]','oo::objdefine [self] method extra {} {my Hid}; [self] extra','if {[self class] eq "::%s"} {puts own}'%c,'puts [lsearch {ping pong} ping]','switch ping {ping {puts sw}}']
        return ch(o)
    for k,c in enumerate(C):
        s=[f'oo::class create {c} {{']
        if k and R.random()<.75:sup[c]=ch(C[:k]);s.append(f' superclass {sup[c]}')
        s.append(' variable '+ch(['cnt','cnt tab arr','cnt']) if R.random()<.85 or c not in sup else '')
        s.append(' constructor args {'+('next {*}$args; ' if c in sup else '')+('set cnt 3' if 'variable cnt' in s[-1] else 'my variable cnt; set cnt 3')+'}')
        if c not in sup:s+=[' method Hid {} {puts h}',' method Zed {} {puts z}',' export Zed',' method ping {} {'+body(c,'ping')+'}',' method pong {{x 1}} {'+body(c,'pong')+'}',' method sum args {'+body(c,'sum')+'}']
        else:
            for m in M:
                if R.random()<.45:
                    b=body(c,m);b=ch([b,b+'; next' if 'tailcall' not in b and 'return' not in b else b,'next']);a={'pong':'{x 1}','sum':'args'}.get(m,'');s.append(f' method {m} {{{"{x 1}" if m=="pong" else a}}} {{{b}}}')
        if R.random()<.2:s.append(' forward fwd my '+ch(M))
        if R.random()<.12:s.append(' method tap args {puts tap; next {*}$args}\n filter tap')
        if NINE:
            if R.random()<.25:s.append(' classmethod fresh args {'+ch(['return [my new]','puts fresh; return [my new]'])+'}')
            if R.random()<.2:s.append(' private method Hush {} {puts hush}\n method loud {} {'+ch(['my Hush','my Hush; my ping','puts [catch {my Hush}]'])+'}')
            if R.random()<.2:s.append(' private {variable sec\n method keep v {set sec $v; puts $sec}}\n method guard {} {my keep 4}')
            if R.random()<.15:s.append(' initialise {variable stat 7}\n method shared {} {classvariable stat; puts $stat}')
            if R.random()<.15:s.append(' method near {} {'+ch(['link Hid; Hid','link {hh Hid}; hh','set h [callback ping]; {*}$h'])+'}')
        s.append('}');t='\n'.join(x for x in s if x)
        if R.random()<.15:t+=f'\noo::define {c} method late {{}} {{{body(c,"ping")}}}\n[{c} new] late'
        if R.random()<.08:t+=f'\noo::define {c} {{\n method old {{}} {{puts old}}\n renamemethod old newer\n}}\n[{c} new] newer'
        if R.random()<.06 and c in sup:t+=f'\noo::define {c} method sum args {{puts x}}\noo::define {c} deletemethod sum'
        if k and R.random()<.12:t+=f'\noo::class create Mix{k} {{method pong {{{{x 1}}}} {{puts mix; next}}}}\noo::define {c} mixin Mix{k}'
        if R.random()<.08:t+=f'\noo::objdefine {c} method make args {{return [my new]}}\n[{c} make] ping'
        parts.append(t)
    if NINE:
        for c in C:
            j=parts[C.index(c)]
            for w,u in(('fresh',f'[{c} fresh] ping'),('loud',f'[{c} new] loud'),('guard',f'[{c} new] guard'),('shared',f'[{c} new] shared'),('near',f'[{c} new] near')):
                if ' '+w+' ' in j and R.random()<.8:parts[-1]+='\n'+u
        if R.random()<.35:
            parts.append('oo::configurable create Conf {\n variable size hue\n property size -set {set size [expr {$value+1}]}\n property hue\n constructor args {my configure -size 1 -hue red {*}$args}\n method area {} {puts [expr {$size*2}]}\n}\nset cf [Conf new -hue blue]\n'+ch(['puts [$cf configure -size]','$cf configure -size 4; $cf area','puts [$cf configure -hue]','puts [llength [$cf configure]]','$cf area']))
        if R.random()<.15:parts.append('oo::singleton create Solo {method ping {} {puts solo}}\n[Solo new] ping')
    lib='proc lib {} {puts lib}\nproc run {o m} {$o $m}\nproc go {o} {$o ping}\nproc mk {c} {return [$c new]}\n'
    U=[]
    for _ in range(R.randint(2,5)):
        c=ch(C);m=ch(pub)
        U.append(ch([f'set o [{c} new]\n$o {m}',f'{c} create ob{len(U)}\nob{len(U)} {m}',f'[{c} new] {m}',f'go [{c} new]',f'run [{c} new] {m}',f'set o [mk {c}]\n$o {m}',f'foreach x [list [{c} new] [{C[0]} new]] {{$x {m}}}',f'set o [{c} new]\nputs [info object class $o]',f'set o [{c} new]\nputs [info object isa typeof $o {C[0]}]',f'puts [llength [info class methods {c}]]',f'set o [{c} new]\nset l [list $o {m}]\n{{*}}$l',f'set o [{c} new]\nputs [catch {{$o Hid}}]',f'set o [{c} new]\noo::objdefine $o {{export Hid}}\n$o Hid',f'set o [{c} new]\noo::objdefine $o method {m} args {{puts obj; next {{*}}$args}}\n$o {m}',f'set d [dict create a [{c} new]]\n[dict get $d a] {m}',f'set o [{c} new]\nforeach m {{ping pong}} {{$o $m}}',f'set o [{c} new]\ntry {{$o {m}}} finally {{puts f}}',f'set cl {c}\n[$cl new] {m}',f'set o [oo::copy [{c} new]]\n$o {m}',f'namespace eval nn {{variable o [{c} new]; $o {m}}}',f'set cnt 1\nputs $cnt',f'proc {m} {{}} {{puts proc}}\n{m}',f'interp alias {{}} short {{}} [{c} new] {m}\nshort',f'puts "{m} it"\n[{c} new] {m}',f'set o [{c} new]\nset {m} 5\nputs ${m}\n$o {m}',f'array set a [list {m} [{c} new]]\n$a({m}) {m}',f'proc cb {{o args}} {{$o {m}}}\ncb [{c} new] 1',f'oo::define {c} {{unexport pong; export pong}}\n[{c} new] pong',f'puts [llength [info class instances {c}]]',f'set o [{c} new]\n$o {m}; $o destroy',f'[{c} new] {m} ;# {m} again',f'if {{[catch {{[{c} new] nosuch}} e]}} {{puts [string range $e 0 6]}}',f'puts [lindex [info class definition {C[0]} {m}] 0]',f'puts [llength [info object call [{c} new] {m}]]']))
    z='\n'.join(parts+U);lib='\n'.join(l for l in lib.split('\n') if l and re.search(rf'\b{l.split()[1]}\b',re.sub(r'"[^"]*"','',z)))+'\n'
    f=R.random()
    src='source [file join [file dirname [info script]] lib.tcl]\n'
    if f<.5:t=lib+'\n'.join(parts+U)+'\n'
    elif f<.75:t='--- lib.tcl\n'+lib+'\n'.join(parts)+'\n--- main.tcl\n'+src+'\n'.join(U)+'\n'
    else:
        k=R.randint(1,len(parts));t='--- lib.tcl\n'+lib+'\n'.join(parts[:k])+'\n--- main.tcl\n'+src+'\n'.join(parts[k:]+U)+'\n'
    w=[x for x in ['ping','pong','sum','Hid','Zed','cnt','tab','arr','tot','fwd','tap','late','newer','old','make','lib','run','go','mk','Mix1','fresh','Hush','loud','sec','keep','guard','stat','shared','near','Conf','size','hue','area','Solo','ob0','ob1']+C if re.search(rf'\b{x}\b',t)]
    R.shuffle(w);add(f'{"t" if f>=.5 else "o"}.{i:04}',t,' '.join(w[:5]))
def new_names(files,w):
    text='\n'.join(files.values());yield 'free','Zfresh' if w[0].isupper() else 'zfresh'
    if w in('ping','pong','sum','Hid','Zed','late','newer','tap'):yield 'case','zfresh' if w[0].isupper() else 'Zfresh'
    t={'ping':'pong','pong':'sum','sum':'ping','Hid':'Zed','Zed':'Hid','cnt':'tab','tab':'cnt','arr':'cnt','Alpha':'Beta','Beta':'Alpha','Gamma':'Alpha','lib':'run','go':'mk','run':'go','ob0':'Alpha'}.get(w)
    if t and re.search(rf'\b{t}\b',text):yield 'taken',t
NEW[0]=new_names
for i in range(N):prog(i)
if __name__=='__main__':main()
