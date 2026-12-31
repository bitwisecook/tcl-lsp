"""Two files that a third one runs, or that run each other: python3 third.py SERVER 8.6 [regex]; BREAK compared with v2.2.7

How the files are joined times what the second file does with a name of the first.
"""
import sys;sys.path.insert(0,'/mnt/project-files/release-2.2.8/woren')
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','zfresh'),('taken','taken')]
D='[file dirname [info script]]'
J={'lit':f'source [file join {D} a.tcl]\nsource [file join {D} b.tcl]\n',
 'dir':f'set dir {D}\nsource $dir/a.tcl\nsource $dir/b.tcl\n',
 'loop':f'foreach f {{a b}} {{source [file join {D} $f.tcl]}}\n',
 'loopfile':f'foreach f {{a.tcl b.tcl}} {{source [file join {D} $f]}}\n',
 'glob':f'foreach f [lsort [glob -directory {D} {{[ab].tcl}}]] {{source $f}}\n',
 'proc':f'proc load_one {{name}} {{uplevel #0 [list source [file join {D} $name.tcl]]}}\nset here {D}\nproc load_one {{name}} {{global here; uplevel #0 [list source [file join $here $name.tcl]]}}\nload_one a\nload_one b\n',
 'eval':f'set here {D}\nforeach f {{a b}} {{set c [open $here/$f.tcl]; set t [read $c]; close $c; eval $t}}\n',
 'child':f'set here {D}\nset i [interp create]\nforeach f {{a b}} {{$i eval [list source $here/$f.tcl]}}\nputs done\n',
 'chain':f'source [file join {D} a.tcl]\n',
 'pkg':f'set here {D}\npackage ifneeded a 1 [list source $here/a.tcl]\npackage ifneeded b 1 [list source $here/b.tcl]\npackage require a\npackage require b\n',
 'index':f'lappend auto_path {D}\npackage require a\npackage require b\n',
 'index1':f'lappend auto_path {D}\npackage require ab\n'}
IX={'index':'package ifneeded a 1 [list source [file join $dir a.tcl]]\npackage ifneeded b 1 [list source [file join $dir b.tcl]]\n',
 'index1':'package ifneeded ab 1 "[list source [file join $dir a.tcl]]\\n[list source [file join $dir b.tcl]]"\n'}
U={ # first file, second file, the names
 'proc':('proc work {} {puts w}\n','work\n','work'),
 'procvar':('proc work {} {puts w}\n','set c work\n$c\n','work'),
 'proclist':('proc work {} {puts w}\n','foreach c {work} {$c}\n','work'),
 'proccb':('proc work {args} {puts w}\n','set l [lsort -command {apply {{a b} {work; string compare $a $b}}} {b a}]\nputs $l\n','work'),
 'procdef':('proc work {} {puts a}\nwork\n','proc work {} {puts b}\nwork\n','work'),
 'procinfo':('proc work {} {puts w}\n','puts [llength [info commands work]]\n','work'),
 'procpat':('proc work {} {puts w}\n','puts [llength [info commands wor*]]\n','work'),
 'unknown':('proc work {} {puts w}\nwork\n','proc unknown {args} {puts u:$args}\nnosuch\nwork\n','work'),
 'taken':('proc work {} {puts w}\nwork\n','proc taken {} {puts t}\ntaken\nwork\n','work'),
 'nsproc':('namespace eval n {proc work {} {puts w}; namespace export work}\n','namespace import n::work\nwork\n','work'),
 'nspath':('namespace eval n {proc work {} {puts w}}\n','namespace eval m {namespace path ::n; work}\n','work'),
 'gvar':('set state 1\n','puts $state\n','state'),
 'gvarin':('set state 1\n','proc show {} {global state; puts $state}\nshow\n','state'),
 'gvarref':('set state 1\n','proc show {v} {upvar #0 $v x; puts $x}\nshow state\n','state'),
 'nsvar':('namespace eval n {variable state 1}\n','puts $::n::state\n','state'),
 'nsvarin':('namespace eval n {variable state 1}\n','proc n::show {} {variable state; puts $state}\nn::show\n','state'),
 'trace':('set state 1\n','trace add variable state write {apply {args {puts changed}}}\nset state 2\n','state'),
 'cls':('oo::class create K {method sum {} {puts s}}\n','[K new] sum\n','K sum'),
 'sub':('oo::class create K {method sum {} {puts s}}\n','oo::class create L {superclass K; method sum {} {puts l; next}}\n[L new] sum\n','K sum'),
 'define':('oo::class create K {method sum {} {puts s}}\n','oo::define K method more {} {my sum}\n[K new] more\n','K sum'),
 'dyn':('oo::class create K {method sum {} {puts s}}\n','set m sum\n[K new] $m\n','sum'),
 'param':('oo::class create K {method sum {} {puts s}}\nset obj [K new]\n','proc go {o} {$o sum}\ngo $obj\n','K sum'),
 'other':('oo::class create K {method sum {} {puts s}}\n[K new] sum\n','oo::class create L {method sum {} {puts l}}\n[L new] sum\n','sum'),
 'ivar':('oo::class create K {variable state; constructor {} {set state 1}}\n','oo::define K method show {} {variable state; puts $state}\n[K new] show\n','state'),
 'back':('proc work {} {helper}\n','proc helper {} {puts h}\nwork\n','work helper'),
 'bothdyn':('proc work {} {puts a}\nwork\n','proc work {} {puts b}\nset c work\n$c\n','work'),
 'bothfirst':('proc work {} {puts a}\nset c work\n$c\n','proc work {} {puts b}\nwork\n','work'),
 'bothpat':('proc work {} {puts a}\nwork\n','proc work {} {puts b}\nputs [llength [info commands wor*]]\n','work'),
 'bothcls':('oo::class create K {method sum {} {puts s}}\n[K new] sum\n','catch {K destroy}\noo::class create K {method sum {} {puts t}}\nset m sum\n[K new] $m\n','K sum'),
 'bothren':('proc work {} {puts a}\nwork\n','proc work {} {puts b}\nrename work job\njob\n','work'),
 'bothclass':('oo::class create K {method sum {} {puts s}}\n[K new] sum\n','rename K {}\noo::class create K {method sum {} {puts t}; method all {} {puts [lsort [info object methods [self] -all]]}}\n[K new] all\n','K sum'),
 'ifdef':('proc work {} {puts a}\nwork\n','if {[info commands work] eq ""} {proc work {} {puts b}}\nset c work\n$c\n','work'),
 'ifdeflate':('proc work {} {puts a}\nwork\n','if {[llength [info commands work]]} {} else {proc work {} {puts b}}\nforeach c {work} {$c}\n','work'),
 'catchdef':('proc work {} {puts a}\nwork\n','if {![catch {info args work}]} return\nproc work {} {puts b}\n','work'),
 'retdef':('proc work {} {puts a}\nwork\n','proc more {} {return 1}\nset c work\n$c\nif {[more]} {return}\nproc work {} {puts b}\n','work'),
 'ifcls':('oo::class create K {method sum {} {puts s}}\n[K new] sum\n','if {![info object isa object K]} {oo::class create K {method sum {} {puts t}}}\nset m sum\n[K new] $m\n','K sum'),
 'nsown':('namespace eval n {proc work {} {puts a}}\nn::work\n','namespace eval n {proc work {} {puts b}; set c work; $c}\n','work'),
 'ens':('namespace eval n {proc work {} {puts w}; namespace export *; namespace ensemble create}\n','n work\n','work'),
}
for j,m in J.items():
    for u,(a,b,w) in U.items():
        a2,b2=a,b
        if j=='chain': a2=a+f'source [file join {D} b.tcl]\n'
        if j in('pkg','index'): a2,b2='package provide a 1\n'+a,'package provide b 1\n'+b
        if j=='index1': b2+='package provide ab 1\n'
        add(f'{j}-{u}',f'--- main.tcl\n{m}--- a.tcl\n{a2}--- b.tcl\n{b2}'+(f'--- pkgIndex.tcl\n{IX[j]}' if j in IX else ''),w)
if __name__=='__main__': main()
