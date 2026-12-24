# ren2.py server V: renames across files, with and without an edit just before
import sys;sys.argv=sys.argv[:3]
src=open('ren.py').read().split("if __name__")[0]
import collections
exec(src)
H='cd [file dirname [info script]]\nsource lib.tcl\n'
T.clear()
T.update({
'ens2':({'lib.tcl':'namespace eval e {proc helper {} {return 1}; proc w {} {return [helper][e helper]}}\nproc out {} {return [e helper][::e::helper]}\n','main.tcl':H+'namespace eval e {namespace export helper; namespace ensemble create}\nputs [e helper][e::w][out]\n'},'helper'),
'ens3':({'lib.tcl':'namespace eval e {namespace export helper w; namespace ensemble create; proc helper {} {return 1}; proc w {} {e helper}}\n','main.tcl':H+'puts [e helper][e w]\nproc p {} {return [e helper]}\nputs [p]\n'},'helper'),
'ens4':({'main.tcl':'namespace eval e {proc helper {} {return 1}; proc x {} {return 2}; namespace export *; namespace ensemble create -command ::ee}\nputs [ee helper][ee x][e::helper]\n'},'helper'),
'ens5':({'main.tcl':'namespace eval e {proc helper {} {return 1}; namespace ensemble create -map {go helper}}\nputs [e go][e::helper]\n'},'helper'),
'ens6':({'main.tcl':'namespace eval e {proc helper {} {return 1}; namespace ensemble create -subcommands {helper}}\nputs [e helper][e::helper]\n'},'helper'),
'ens7':({'lib.tcl':'namespace eval f {proc helper {} {return f}}\nproc helper {} {return g}\n','main.tcl':H+'namespace eval e {namespace export helper; namespace ensemble create; proc helper {} {return 1}}\nputs [e helper][f::helper][helper]\n'},'helper'),
})
K=[(n,f,m.start()+1,mode) for n,(F,w) in T.items() for f in F for m in re.finditer(r'\b%s\b'%w,F[f]) for mode in ('warm','cold','edit')]*2
for n in T:
    r=run(tempfile.mkdtemp(),T[n][0])
    if r[1]:print('bad program',n,r)
with ThreadPoolExecutor(6) as e:L=list(e.map(one,K))
c=collections.defaultdict(collections.Counter)
for k,r,d in L:c[k[0],k[3]][r]+=1
print(b,{k:dict(v) for k,v in c.items()})
seen=set()
for k,r,d in L:
    if r!='ok' and (k[0],k[3]) not in seen:seen.add((k[0],k[3]));print(' ',k,r,str(d)[:140])
