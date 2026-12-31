proc go {o} {$o ping}
oo::class create Alpha {
 variable cnt
 constructor args {set cnt 3}
 method Hid {} {puts h}
 method Zed {} {puts z}
 export Zed
 method ping {} {puts [expr {[string length [self method]] > 0}]}
 method pong {{x 1}} {set m Hid; my $m}
 method sum args {catch {my Hid} r; puts $r}
}
oo::class create Beta {
 superclass Alpha
 variable cnt
 constructor args {next {*}$args; set cnt 3}
 method ping {} {return $cnt}
 method pong {{x 1}} {puts [expr {$cnt + [string length cnt]}]}
 method sum {args} {next}
 forward fwd my sum
}
oo::class create Mix1 {method pong {{x 1}} {puts mix; next}}
oo::define Beta mixin Mix1
oo::class create Gamma {
 superclass Beta
 variable cnt
 constructor args {next {*}$args; set cnt 3}
 method ping {} {next}
 method Hid {} {incr cnt; puts $cnt; next}
}
oo::define Gamma method late {} {puts [subst {$cnt}]}
[Gamma new] late
