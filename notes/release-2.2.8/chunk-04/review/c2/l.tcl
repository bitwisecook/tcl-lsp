### regex_dollar
proc f {s n} {if {$n == 0} {return $s}; return [f [regsub {a\$} $s b] [expr {$n-1}]]}
puts [f xa\$ 2]
### dollar_text
proc f {n t} {if {$n == 0} {return "cost \$$t"}; f [expr {$n-1}] [expr {$t+1}]}
puts [f 2 1]
### return_multi
proc f {n t} {if {$n == 0} {return -code ok $t}; f [expr {$n-1}] [expr {$t+1}]}
puts [f 2 1]
### pkg_provide
package provide x 1.0
proc f {n t} {if {$n == 0} {return $t}; f [expr {$n-1}] [expr {$t+1}]}
puts [f 2 1]
### pkg_two
package require Tcl 8.5
proc gcd {a b} {if {$b == 0} {return $a}; return [gcd $b [expr {$a % $b}]]}
puts [gcd 12 18]
### load_src
if {0} {source x.tcl}
proc gcd {a b} {if {$b == 0} {return $a}; return [gcd $b [expr {$a % $b}]]}
puts [gcd 12 18]
