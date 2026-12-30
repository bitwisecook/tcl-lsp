# Argument-count errors of forwards that go through aliases.
if {[info commands ::oo::class] eq {}} {puts none; exit}
oo::class create F {
 forward test handler1 foo bar
 forward handler2 my handler x
 forward direct my handler x
 forward d2 my direct y
 method handler {a b c d} {list $a,$b,$c,$d}
 method self1 args {my d2 {*}$args}
 forward al ::al p
 forward al2 ::al
 forward str string range
 forward pr ::pr 1
 export eval
}
proc pr {a b c} {}
F create foo
foo eval {interp alias {} [namespace current]::handler1 {} [namespace current]::my handler2}
interp alias {} al {} foo direct
interp alias {} al3 {} foo test
interp alias {} al4 {} al3 z
foreach s {{foo test 1 2 3} {foo test} {foo direct} {foo d2} {foo self1} {foo al} {foo al 1 2 3 4} {foo al2} {al} {al 1 2 3 4} {al3} {al3 1 2 3} {al4} {al4 1 2 3} {foo str} {foo str a} {foo pr} {foo pr 1 2 3}} {puts "$s: [catch $s m] $m"}
