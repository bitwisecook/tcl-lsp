"""ns12: "Inline proc" of a body that depends on its namespace, called from the global one and from another. python3 ns12.py 8.6 SERVER..."""
import gen,sys,pathlib
from pr12 import sels
B=['puts [namespace code g]','set ::cb [namespace code {g 1}]; puts [eval $::cb]','set ::cb [namespace code g]','after 0 [namespace code g]','after 0 [list [namespace current]::g]','puts [namespace which -variable v]','puts [namespace qualifiers [namespace which g]]','puts [namespace children]','puts [namespace parent]','puts [namespace exists sub]','puts [namespace eval sub {namespace current}]','puts [namespace inscope sub {namespace current}]','puts [sub::k]','sub::k','puts [info procs]','puts [info procs g]','puts [info commands ::a::g]','puts [info body g]','puts [info args g]','puts [info vars v]','puts [info exists v]','puts $sub::w','puts [set sub::w]','puts [array names sub::arr]','set sub::w 5','incr sub::w','oo::class create K {}','puts [oo::class create K {}]','puts [oo::object create ob]','coroutine co g','puts [coroutine co g]','interp alias {} al {} ::a::g','rename g g2','trace add execution g enter puts','trace add variable sub::w write ::tr','lsort -command cmp {b a}','puts [lsort -command cmp {b a}]','puts [g][namespace tail x]','namespace delete sub','namespace path ::b','namespace export g','namespace forget x','namespace import ::b::i','namespace upvar sub w q; puts $q','namespace ensemble create','puts [namespace ensemble create -command en]','puts [info frame 0]','puts [info class instances K0]','K0 create o','puts [K0 new]','regsub -all x xx g y; puts $y','package require Tcl','puts [string is alpha g]','puts [apply [list {} {g} [namespace current]]]','puts [apply {{} {g}}]','puts [apply {{} {g}} ]','eval {puts [g]}','puts [subst {[g]}]','puts [expr {[g] eq "ag"}]','puts [uplevel #0 {namespace current}]','source $::argv0.x','proc n2 {} {}','puts [info level]','uplevel 1 {puts [namespace current]}','if {[g] eq "ag"} {puts 1}','while {[g] ne "ag"} {break}','try {g} finally {puts 1}','dict for {k v} {1 2} {puts [g]}','time g','puts [lmap x {1} {g}]','puts [tcl::mathfunc::sq 3]','puts [expr {sq(3)}]','puts [tcl::string::length g]','unset sub::w','upvar #0 sub::w z; puts $z','global v; puts [info exists v]','puts [join [g]]','after cancel g','puts [interp eval {} g]','interp hide {} g','vwait sub::w','fileevent stdin readable g','puts [dict get [dict create g 1] g]','switch x x g','switch x {x {puts [g]}}','catch g m; puts $m','catch {g} m; puts $m','return [g]','puts [::a::sub::k]']
H='''proc g {args} {return globalg}
proc cmp {a b} {return 0}
proc bgerror m {puts $m}
namespace eval b {namespace export i; proc i {} {return bi}; proc cmp {a b} {return 0}}
namespace eval a {
  variable v 7
  proc g {args} {return ag}
  proc cmp {a b} {string compare $a $b}
  namespace eval tcl::mathfunc {proc sq x {expr {$x*$x}}}
  namespace eval sub {variable w 3; variable arr; array set arr {k 1}; proc k {} {return subk}}
  oo::class create K0 {}
  proc fresh {} {}
  proc f {} {
    %s
  }
}
'''
V,*S=sys.argv[1:]
if __name__=='__main__':
    gen.sels=lambda t:[q for q in sels(t) if q['start']['line']>15]
    W={'global':'::a::f','b':'namespace eval b {\n  ::a::f\n}'};T=chr(10)+'after 5 {set ::zz 1}; vwait ::zz\nputs [lsort [info commands ::*K*]][lsort [info commands ::a::*]][lsort [info commands ::b::*]][namespace children ::][info exists ::a::sub::w]\nif {[info exists ::cb]} {puts [eval $::cb]}\nputs [namespace eval b {namespace path}]\n'
    import os
    os.environ['KIND']='ns'
    P={f'{i:02}.{w}':H%b+c+T for i,b in enumerate(B) for w,c in W.items()};gen.P=P
    from concurrent.futures import ThreadPoolExecutor
    for srv in S:
        with ThreadPoolExecutor(3) as e:R=dict(zip(P,e.map(gen.one,[(k,V,srv) for k in P])))
        r={k:','.join(sorted({w for w,_,t,*_ in o if t.startswith('Inline') or w=='EXC'})) or 'refused' for k,(b,o) in R.items()}
        import collections;print(pathlib.Path(srv).name,dict(collections.Counter(r.values())))
        for i,b in enumerate(B):
            x=[r[f'{i:02}.{w}'] for w in W]
            if 'CHANGED' in ''.join(x) or 'EXC' in ''.join(x):print('  ',b,x)
