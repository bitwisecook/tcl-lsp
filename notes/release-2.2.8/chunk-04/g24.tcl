### B1a3
proc f {n} {if {$n == 0} {return -level 2 boom}; return [f [expr {$n-1}]]}
proc g {} {f 2; return z}
puts [g]
### B1c2
namespace eval ns {variable v 0}
proc ns::f {n} {if {$n == 2} {variable v}; set v $n; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
ns::f 2; puts $ns::v
### B4
proc p {} {
 try {
  set n 2
  if {$n > 5} {puts x}
 } on ok {r} {puts <$r>}
 return q
}
puts [p]
### B4b
proc p {} {try {puts a; set n 2} on ok {r} {puts <$r>}; return q}
puts [p]
### B4c
proc p {} {try {puts a; set n 2} on ok {r} {return <$r>} finally {set z 3}}
puts [p]
### o100
proc f {p} {if {$p <= 0} {return $b}; set b 5; puts x}
puts [catch {f 0} m]:$m
### o126
proc h {} {uplevel 1 {info exists k}}
proc f {n} {if {$n == 0} {return [h]}; set k 1; return [f [expr {$n-1}]]}
puts [f 1]
### nsup
namespace eval N {variable a 1}
proc f {n} {if {$n == 1} {namespace upvar N a v}; set v $n; if {$n == 0} {return $v}; return [f [expr {$n-1}]]}
puts [f 1]$N::a
