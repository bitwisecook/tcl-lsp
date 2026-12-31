import sys,os;sys.path.insert(0,'/mnt/project-files/release-2.2.8/woren')
import renlib;from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','zfresh')]
A='oo::class create A {\n method sum {} {return a}\n}\n'
B='oo::class create B {\n method sum {} {return b}\n}\n'
MK={'proc':('proc mk {f} {if {$f} {return [A new]}}\n','[mk 0]'),'last':('proc mk {f} {if {$f} {A new}}\n','[mk 0]'),
'meth':('oo::class create F {method mk {f} {if {$f} {return [A new]}}}\nset f [F new]\n','[$f mk 0]'),
'elseif':('proc mk {f} {if {$f==1} {return [A new]} elseif {$f==2} {return [A new]}}\n','[mk 0]'),
'switch':('proc mk {f} {switch $f {1 {return [A new]}}}\n','[mk 0]'),'while':('proc mk {f} {while {$f} {return [A new]}}\n','[mk 0]'),
'foreach':('proc mk {f} {foreach x $f {return [A new]}}\n','[mk {}]')}
S='proc sum {args} {return p$args}\n'
U={'plain':('','puts [catch {$o sum} m]:$m\n'),'direct':('','puts [catch {@ sum} m]:$m\n'),
'default':('','if {$o eq {}} {set o [B new]}\nputs [$o sum]\n'),'default2':('','if {$o eq {}} {puts none} else {puts [$o sum]}\n'),
'ternary':('','puts [[expr {$o eq {} ? [B new] : $o}] sum]\n'),'or':('','foreach p [list $o [B new]] {if {$p ne {}} {puts [$p sum]}}\n'),
'concat':('','set l [concat $o [B new]]\nputs [[lindex $l 0] sum]\n'),'word':('','set b [B new]\nputs [$o$b sum]\n'),
'expand':(S,'puts [{*}$o sum]\n'),'expandd':(S,'puts [{*}@ sum]\n'),'eval':(S,'puts [eval $o sum]\n'),'evals':(S,'puts [eval "$o sum"]\n'),
'uplevel':(S,'puts [uplevel #0 $o sum]\n'),'nseval':(S,'puts [namespace eval :: $o sum]\n'),'path':(S,'puts [${o}::sum]\n'),
'unknown':('proc unknown {args} {return u$args}\n','puts [$o sum]\n'),'unknownd':('proc unknown {args} {return u$args}\n','puts [@ sum]\n'),
'nsunknown':('proc un {args} {return u$args}\nnamespace unknown un\n','puts [$o sum]\n'),
'unkdisp':(S+'proc unknown {c m args} {if {$c eq {}} {return [$m]}}\n','puts [$o sum]\n'),
'empty':('proc {} {m} {return e$m}\n','puts [$o sum]\n'),'emptyd':('proc {} {m} {return e$m}\n','puts [@ sum]\n'),
'nsown':('namespace eval n {proc unknown {args} {return u$args}}\n','puts [catch {$o sum} m]:$m\n'),
'nsin':('proc un {args} {return u$args}\n','namespace eval n {namespace unknown ::un; variable o; set o @; puts [$o sum]}\n'),
'alias':('proc un {args} {return u$args}\ninterp alias {} unknown {} un\n','puts [$o sum]\n'),
'renun':('proc un {args} {return u$args}\nrename unknown {}\nrename un unknown\n','puts [$o sum]\n'),
'emptyobj':('B create tmp\nrename tmp {::}\n','puts [catch {$o sum} m]:$m\n')}
for m,(d,v) in MK.items():
    for u,(p,c) in U.items():
        for b,bt in (('b',B),('n','')):
            if b=='n' and 'B ' in p+c: continue
            use='set o %s\n'%v+c if '@' not in c else c.replace('@',v)
            add(f'{m}-{u}-{b}',A+bt+d+p+use,'sum')
T='source [file join [file dirname [info script]] h.tcl]\n'
for m,(d,v) in MK.items():
    for u,h in {'unknown':'proc unknown {args} {return u$args}\n','nsunknown':'proc un {args} {return u$args}\nnamespace unknown un\n','empty':'proc {} {m} {return e$m}\n'}.items():
        add(f'{m}-two{u}','--- h.tcl\n'+h+'--- main.tcl\n'+T+A+d+'set o %s\nputs [$o sum]\n'%v,'sum')
        add(f'{m}-lib{u}','--- h.tcl\n'+A+d+'--- main.tcl\n'+T+h+'set o %s\nputs [$o sum]\n'%v,'sum')
    add(f'{m}-twoexpand','--- h.tcl\n'+S+'--- main.tcl\n'+T+A+d+'puts [{*}%s sum]\n'%v,'sum')
if os.environ.get('OUT'):
    for k,t in renlib.P.items():
        t=t[0] if isinstance(t,(tuple,list)) else t
        open(os.path.join(os.environ['OUT'],k+'.tcl'),'w').write(str(t))
else: main()
