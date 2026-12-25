# Filters wrap the built-in eval, variable, varname and destroy of oo::object.
if {[info commands oo::class] eq ""} {
  puts "no TclOO"
  exit
}
proc t s {set c [catch {uplevel #0 $s} r]; puts "$c <$r>"}
oo::class create EF {
  method f args { lappend ::log [self target]; next {*}$args }
  filter f
  method v {} { my variable q; set q 5; lappend ::log [self call]; info exists q }
  method vn {} { namespace tail [my varname zz] }
  method e0 {} { my eval }
  method sc {} { my eval {list [self] [catch {self method} m] $m [self class]} }
  method cre {} { my destroy }
}
EF create ef
foreach s {v vn e0 sc cre} { set log {}; t [list ef $s]; puts $log }
EF create ef
oo::objdefine ef export eval variable varname
foreach s {{eval set x 1} {variable a} {varname} {eval error x} {eval}} { set log {}; t "ef $s"; puts $log; puts $::errorInfo }
oo::class create OE { superclass EF; method eval args { lappend ::log mine; next {*}$args }; export eval; method go {} {my eval {set k 1}} }
OE create oe
foreach s {{eval set x 1} go eval} { set log {}; t "oe $s"; puts $log}
oo::class create FH { method f args { my eval {my inner}; next {*}$args }; filter f; method inner {} {lappend ::log inner}; method m {} {my inner; return m} }
FH create fh
set log {}; t "fh m"; puts $log
