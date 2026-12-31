"""Names that stand for several commands in turn, and ensembles that change. usage as procgen.py"""
import sys
from renlib import add,main,NEW
import procgen
SRC=procgen.SRC
P1='proc work {} {puts old; return o}'; P2='proc work {} {puts new; return n}'
CH={'ren':'rename work gone\n'+P2,'del':'rename work {}\n'+P2,'alias':'proc other {} {puts other; return x}\ninterp alias {} work {} other',
 'ali2':'proc other {} {puts other; return x}\ninterp alias {} work {} other\n'+P2,'ren3':'rename work w1\n'+P2+'\nputs [work]\nrename work w2\nproc work {} {puts third; return t}',
 'over':P2,'nonly':'rename work {}\nproc base {} {puts base}\nrename base work','cond':'if {[info exists env(PATH)]} {rename work gone\n'+P2+'}','inproc':'proc swap {} {rename work gone; proc ::work {} {puts new; return n}}\nswap'}
US={'none':'','call':'puts [work]','main':'puts [main]','ind':'puts [outer]','after':'after 0 {puts [work]}','afterm':'after 0 main','catch':'catch {work}','each':'foreach i {1 2} {work}','evalt':'set c work\n$c',
 'evalm':'eval main','lst':'set l {main}\nforeach c $l {$c}','ns':'namespace eval k {work}','trace':'trace add variable tv write {apply {args {work}}}\nset tv 1','up':'proc u {} {uplevel 1 work}\nu','if':'if {1} {work}'}
PRE='proc main {} {return [work]}\nproc outer {} {main}\n'
END='\nupdate\nputs [work][main]\ncatch {gone}\n'
for c,ch in CH.items():
    for u,ut in US.items():
        add(f'v.one.{c}.{u}',P1+'\n'+PRE+ut+'\n'+ch+END,'work main')
        add(f'v.late.{c}.{u}',P1+'\nputs [work]\n'+ch+'\n'+PRE+ut+END,'work')
        if u in('none','call','main','after','ind'):
            add(f'v.lib.{c}.{u}','--- lib.tcl\n'+PRE+'--- main.tcl\n'+SRC+P1+'\n'+ut+'\n'+ch+END,'work')
            add(f'v.mid.{c}.{u}','--- lib.tcl\nputs lib[work]\n'+PRE+ut+'\n--- main.tcl\n'+P1+'\n'+SRC+ch+END,'work')
            add(f'v.end.{c}.{u}','--- lib.tcl\n'+PRE+ut+'\nputs [work]\n--- main.tcl\n'+P1+'\n'+ch+'\n'+SRC+END,'work')
            add(f'v.ns.{c}.{u}','namespace eval n {\n'+P1+'\n'+PRE+ut+'\n'+ch+'\nputs [work][main]\n}\nputs [n::work]\n','work')
NS='namespace eval n {proc work {args} {puts "w $args"; return 1}; proc rest {args} {return "r $args"}'
MK={'exp':'namespace export work rest; namespace ensemble create','glob':'namespace export wo* rest; namespace ensemble create','all':'namespace export *; namespace ensemble create','par':'namespace export *; namespace ensemble create -parameters p','par2':'namespace export *; namespace ensemble create -parameters {p q}',
 'map':'namespace ensemble create -map {work ::n::rest go ::n::work}','sub':'namespace ensemble create -subcommands {work rest}'}
AL={'none':'','map':'namespace ensemble configure n -map [list work ::n::work go ::n::rest]','mapo':'namespace ensemble configure n -map {work ::n::rest}','sub':'namespace ensemble configure n -subcommands {work}','par':'namespace ensemble configure n -parameters p',
 'unk':'proc unk args {return ::n::work}\nnamespace ensemble configure n -unknown unk','clear':'namespace eval n {namespace export -clear; namespace export wo*}','clr2':'namespace eval n {namespace export -clear wo*}','body':'proc cfg {} {namespace ensemble configure n -map {work ::n::rest}}\ncfg',
 'bodyx':'proc cfg {} {namespace eval n {namespace export *}}\ncfg','if':'if {[info exists env(NOPE)]} {namespace ensemble configure n -map {work ::n::rest}}','pre':'namespace ensemble configure n -prefixes 0'}
EU={'a':'puts [n work a]','b':'if {[catch {n 1 work 2} r]} {puts no} else {puts $r}','c':'if {[catch {n work work work} r]} {puts no} else {puts $r}','t':'set c {n work a}\nif {[catch $c r]} {puts no} else {puts $r}','p':'proc f {} {if {[catch {n work a} r]} {puts no} else {puts $r}}\nf','q':'if {[catch {n go a} r]} {puts no} else {puts $r}','imp':'namespace import n::wo*\nif {[catch {work a} r]} {puts no} else {puts $r}'}
for m,mk in MK.items():
    for a,al in AL.items():
        for u,ut in EU.items():
            add(f'e.{m}.{a}.{u}',NS+'; '+mk+'}\n'+al+'\n'+ut+'\n','work rest')
            if u in 'ap' and a in('none','map','clear'):
                add(f'e2.{m}.{a}.{u}','--- lib.tcl\n'+NS+'}\n'+'catch {'+ut+'}\n--- main.tcl\n'+SRC+'namespace eval n {'+mk+'}\n'+al+'\n'+ut+'\n','work')
                add(f'e3.{m}.{a}.{u}','--- lib.tcl\n'+NS+'; '+mk+'}\n--- main.tcl\n'+SRC+al+'\n'+ut+'\n','work')
OB='oo::class create Conn {method work {args} {return "obj $args"}}\n'
for o,ob in {'own':'namespace eval app {Conn create n; puts [n work a]}','first':'Conn create n\nputs [n work a]','proc':'proc mk {} {Conn create n; puts [n work b]}\ncatch mk','h':'catch {interp create n}\ncatch {n work a} r\nputs $r'}.items():
    for w in ('one','lib','oblib'):
        E=NS+'; namespace export work; namespace ensemble create}\n'
        t={'one':OB+E+ob+'\ncatch {puts [n work c]}\n','lib':'--- lib.tcl\n'+E+'--- main.tcl\n'+OB+SRC+'catch {'+ob+'}\nputs [n work c]\n','oblib':'--- lib.tcl\n'+OB+'catch {'+ob+'}\n--- main.tcl\n'+SRC+E+'puts [n work c]\n'}[w]
        add(f'o.{o}.{w}',t,'work')
main()
