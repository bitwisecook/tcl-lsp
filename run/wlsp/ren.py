# ren.py server V: rename from every occurrence of a name; the program must print the same with the new name
import sys,os,tempfile,subprocess;from lsp import *
from concurrent.futures import ThreadPoolExecutor
b,V=sys.argv[1:3]
T={ # name -> (files, word); the program is main.tcl
'g1':({'main.tcl':'proc helper {} {return 1}\nputs [helper]\nproc u {} {return [helper][::helper]}\nputs [u]\n'},'helper'),
'g2':({'main.tcl':'namespace eval n {\n    proc ::helper {} {return global}\n    proc u {} {::helper}\n}\nputs [::helper][n::u]\n'},'helper'),
'g3':({'main.tcl':'namespace eval n {proc helper {} {return n}; proc u {} {helper}}\nproc helper {} {return g}\nputs [helper][n::helper][n::u]\n'},'helper'),
'src2':({'lib.tcl':'proc helper {} {return 1[namespace current]}\nproc v {} {helper}\n','main.tcl':'set d [file dirname [info script]]\nnamespace eval ::x {source [file join $::d lib.tcl]}\nnamespace eval ::y {source [file join $::d lib.tcl]}\nputs [::x::helper][::x::v]\nputs [::y::helper]\n'},'helper'),
'src3':({'lib.tcl':'proc helper {} {return 1[namespace current]}\n','main.tcl':'cd [file dirname [info script]]\nnamespace eval ::x {source lib.tcl}\nnamespace eval ::y {source lib.tcl}\nputs [::x::helper]\nputs [::y::helper]\n'},'helper'),
'src1':({'lib.tcl':'namespace eval pkg {proc helper {} {return 1}; proc w {} {return [helper]2}}\n','main.tcl':'cd [file dirname [info script]]\nsource lib.tcl\nputs [pkg::helper][::pkg::w]\nnamespace eval pkg {puts [helper]}\n'},'helper'),
'var':({'lib.tcl':'namespace eval pkg {variable version 1; proc w {} {variable version; return $version}}\n','main.tcl':'cd [file dirname [info script]]\nsource lib.tcl\nputs $pkg::version[pkg::w]\nset ::pkg::version 5\nputs [pkg::w]\nnamespace eval pkg {puts $version}\n'},'version'),
'cb':({'main.tcl':'proc helper {a b} {string compare $b $a}\nputs [lsort -command helper {a c b}]\nputs [lsort -command ::helper {a c b}]\nset k 0\nproc onw args {incr ::k}\ntrace add variable z write onw\nset z 1\nputs $k\n'},'helper'),
'imp':({'main.tcl':'namespace eval a {namespace export helper; proc helper {} {return a}}\nnamespace eval c {namespace import ::a::helper; proc u {} {helper}}\nputs [a::helper][c::u]\n'},'helper'),
'rec':({'main.tcl':'proc helper {n} {if {$n < 1} {return 0}; return [expr {$n + [helper [expr {$n-1}]]}]}\nputs "a [helper 4] b"\nputs "$x([helper 2])"\n'.replace('"$x(','"(')},'helper'),
'loc':({'main.tcl':'proc p {total} {\n    set r $total\n    foreach total {1 2} {incr r $total}\n    puts "$total ${total}"\n    return [expr {$total + $r}]\n}\nputs [p 4]\n'},'total'),
'sp':({'main.tcl':'proc {helper} {} {return q}\nputs [helper]\nif {[helper] eq "q"} {puts y} else {helper}\nputs [eval helper]\nputs [eval {helper}]\n'},'helper'),
}
if V>='8.5':T.update({'ap':({'main.tcl':'proc helper {} {return 1}\nputs [apply {{} {helper}}]\nputs [apply {{} {::helper} ::}]\nnamespace eval m {puts [apply {{} {helper} ::m}]}\n'},'helper'),'ens':({'main.tcl':'namespace eval e {namespace export helper; namespace ensemble create; proc helper {} {return 1}}\nputs [e helper]\nputs [e::helper]\n'},'helper')})
if V>='8.6':T.update({'cl':({'main.tcl':'oo::class create Widget {method draw {} {return d}; method two {} {return [my draw]2}}\nset w [Widget new]\nputs [$w draw][$w two]\noo::class create Sub {superclass Widget; method draw {} {return s[next]}}\nputs [[Sub new] draw]\n'},'Widget'),'cl2':({'main.tcl':'namespace eval n {oo::class create ::Widget {method draw {} {return d}}; proc mk {} {::Widget new}}\nputs [[Widget new] draw][[n::mk] draw]\n'},'Widget'),'me':({'main.tcl':'oo::class create Widget {method draw {} {return d}; method two {} {return [my draw]2}}\nset w [Widget new]\nputs [$w draw][$w two]\n'},'draw'),'cl3':({'lib.tcl':'oo::class create ::Widget { method draw {} { return 1 } }\n','main.tcl':'cd [file dirname [info script]]\nsource lib.tcl\nset w [::Widget new]\nputs [$w draw]\noo::define Widget {method x {} {return x}}\nputs [$w x]\n'},'Widget')})
def run(d,F):
    for f,t in F.items():open(d+'/'+f,'w').write(t)
    r=subprocess.run(['/tmp/steward/bin/tclsh'+V,d+'/main.tcl'],capture_output=True,text=True,timeout=20);return r.stdout,r.stderr.split('\n')[0]
def one(k):
    n,f,o,mode=k;F,w=T[n];d=os.path.realpath(tempfile.mkdtemp());e=os.path.realpath(tempfile.mkdtemp());base=run(d,F);s=S(b,d,{'dialect':'tcl'+V});G=dict(F)
    try:
        if mode!='cold':
            for g in F:s.open(g,F[g])
            for g in F:s.settle(g,30)
            time.sleep(.3)
        else:s.open(f,F[f])
        if mode=='edit':
            for g in F:
                if g!=f or len(F)==1:G[g]='# a comment line\nset unrelated 1\n'+F[g];s.change(g,G[g])
            if len(F)==1:o+=len(G[f])-len(F[f])
        r=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(f)},'position':pos(G[f],o),'newName':'fresh'})
        if not r or 'error' in r or 'timeout' in r or 'dead' in r:return k,'refused',str(r)[:150]
        try:H=apply(G,r,s)
        except Exception as x:return k,'BAD',repr(x)
    finally:s.close()
    g=run(e,H);left=sum(1 for t in H.values() for _ in re.finditer(r'\b%s\b'%w,t))
    if '-v' in sys.argv and g!=base:print(k,H)
    return k,'ok' if g==base else 'BAD',(g,left)
K=[(n,f,m.start()+1,mode) for n,(F,w) in T.items() for f in F for m in re.finditer(r'\b%s\b'%w,F[f]) for mode in ('warm','cold','edit')]
if __name__=='__main__':
    for n in T:
        if '-c' in sys.argv:print(n,run(tempfile.mkdtemp(),T[n][0]))
    with ThreadPoolExecutor(6) as e:L=list(e.map(one,K))
    import collections;print(b,V,len(L),collections.Counter(x[1] for x in L))
    print(' BAD',[(k,) + (d if isinstance(d,tuple) else (d,)) for k,r,d in L if r=='BAD'][:25]);print(' refused',collections.Counter((k[0],k[3],d) for k,r,d in L if r=='refused').most_common(25))
    json.dump({'.'.join(map(str,k)):[r,str(d)] for k,r,d in L},open(f'r-{b}-{V}','w'))
