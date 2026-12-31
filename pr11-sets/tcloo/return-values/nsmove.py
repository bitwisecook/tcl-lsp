"""Two classes with one last name in two namespaces, one of them moved: python3 nsmove.py SERVER 8.6"""
import sys,os;sys.path.insert(0,'/mnt/project-files/release-2.2.8/woren')
import renlib;from renlib import add,main,NEW,P
NEW[0]=lambda f,w:[('free','zfresh')]
G='oo::class create K {method sum {} {return g}}\n'
O={'plain':'namespace eval other {oo::class create K {method sum {} {return o}}}\n','qual':'namespace eval other {}\noo::class create ::other::K {method sum {} {return o}}\n','qual2':'namespace eval other {}\noo::class create other::K {method sum {} {return o}}\n'}
M={'away':'rename ::other::K ::other::S\n','awayrel':'rename other::K other::S\n','awayin':'namespace eval other {rename K S}\n','gaway':'rename ::K ::S\n','gawayrel':'rename K S\n',
'tog':'rename ::K ::T\nrename ::other::K ::K\n','too':'rename ::other::K ::other::T\nrename ::K ::other::K\n','del':'rename ::other::K {}\n','destroy':'::other::K destroy\n','destroyin':'namespace eval other {K destroy}\n',
'proc':'proc mv {} {rename ::other::K ::other::S}\nmv\n','if':'if {[llength $argv]==0} {rename ::other::K ::other::S}\n','moveup':'rename ::K {}\nrename ::other::K ::K\n','third':'namespace eval third {}\nrename ::other::K ::third::K\n','thirdg':'namespace eval third {}\nrename ::K ::third::K\n',
'inproc':'namespace eval other {proc mv {} {rename K S}}\nother::mv\n','ghide':'namespace eval other {rename K S}\nrename ::K ::other::K\n','path':'namespace eval p {oo::class create Q {method sum {} {return q}}; namespace export Q}\nrename ::other::K {}\nnamespace eval other {namespace path ::p}\nrename ::p::Q ::p::K\n',
'swapto':'oo::class create S {method sum {} {return s}}\nnamespace eval other {rename K S}\n'}
C={'in':'namespace eval other {puts [catch {[K new] sum} m]:$m}\n','ins':'namespace eval other {puts [catch {[S new] sum} m]:$m}\n','g':'puts [catch {[K new] sum} m]:$m\n','gs':'puts [catch {[S new] sum} m]:$m\n','q':'puts [catch {[::other::K new] sum} m]:$m\n','qs':'puts [catch {[::other::S new] sum} m]:$m\n','rel':'puts [catch {[other::K new] sum} m]:$m\n',
'var':'namespace eval other {set o [K new]; puts [$o sum]}\n','third':'puts [catch {[::third::K new] sum} m]:$m\n'}
R={'procin':('namespace eval other {proc go {} {[K new] sum}}\n','other::go'),'procs':('namespace eval other {proc go {} {[S new] sum}}\n','other::go'),'procg':('proc go {} {[K new] sum}\n','go'),'meth':('namespace eval other {oo::class create F {method go {} {[K new] sum}}}\n','[other::F new] go'),
'ret':('namespace eval other {proc mk {} {return [K new]}}\n','[other::mk] sum'),'retv':('namespace eval other {proc mk {} {K new}}\n','[set o [other::mk]] sum'),'my':('oo::define ::other::K method go {} {my sum}\n','[::other::K new] go'),'loop':('','')}
for o,ot in O.items():
    for m,mt in M.items():
        for c,ct in C.items(): add(f'{o}-{m}-{c}',G+ot+mt+ct,'sum')
        if o=='plain':
            for c,ct in C.items(): add(f'{o}-{m}-{c}-pre',G+ot+ct+mt+ct,'sum')
            for r,(d,x) in R.items():
                if r=='loop': b=G+ot+'foreach i {1 2} {\n namespace eval other {puts [catch {[K new] sum} m]:$m}\n if {$i==1} {\n'+mt+'}\n}\n'
                else: b=G+ot+d+f'puts [catch {{{x}}} m]:$m\n'+mt+f'puts [catch {{{x}}} m]:$m\n'
                add(f'{o}-{m}-{r}',b,'sum')
                if r!='loop': add(f'{o}-{m}-{r}-two','--- lib.tcl\n'+G+ot+d+'--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\n'+f'puts [catch {{{x}}} m]:$m\n'+mt+f'puts [catch {{{x}}} m]:$m\n','sum')
if os.environ.get('PART'):
    i,k=map(int,os.environ['PART'].split('/'));keep=sorted(P)[i::k];[P.pop(x) for x in list(P) if x not in set(keep)]
main()
