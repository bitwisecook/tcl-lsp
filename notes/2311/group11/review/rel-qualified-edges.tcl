namespace eval ::rel {variable q rootrel; variable a; array set a {k ak}}
namespace eval ::rel::sub {variable q subq}
namespace eval ::x {}
namespace eval ::y {namespace eval rel {}}
puts 1:[catch {namespace eval ::x {set rel::new N}} m]:$m:[info exists ::rel::new]
puts 2:[catch {namespace eval ::y {set rel::q W}} m]:$m:$::rel::q:[info exists ::y::rel::q]
puts 3:[catch {namespace eval ::y {set rel::fresh F}} m]:$m:[info exists ::y::rel::fresh]:[info exists ::rel::fresh]
puts 4:[catch {namespace eval ::x {set rel::a(k)}} m]:$m
puts 5:[catch {namespace eval ::y {set rel::sub::q}} m]:$m
puts 6:[namespace eval ::x {info exists rel::q}]:[namespace eval ::y {info exists rel::q}]
namespace eval ::x {proc rd {} {set rel::q}}
puts 7:[catch ::x::rd m]:$m
puts 8:[catch {namespace eval ::x {unset rel::q}} m]:$m:[info exists ::rel::q]
set ::rel::q back
puts 9:[catch {namespace eval ::x {append rel::q +}} m]:$m
puts 10:[catch {namespace eval ::x {array names rel::a}} m]:$m
puts 11:[catch {namespace eval ::x {incr rel::cnt}} m]:$m
proc ::tr {args} {puts TRACE:$args}
puts 12:[catch {namespace eval ::x {trace add variable rel::q read ::tr; set rel::q}} m]:$m
puts 13:[catch {namespace eval ::x {namespace which -variable rel::q}} m]:$m
puts 14:[catch {namespace eval ::x {upvar 0 rel::q lq; set lq}} m]:$m
