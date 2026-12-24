### sp1
proc p {c y} {if {$c} {set x 0x10} else {set x 010}
set r [expr {$x + 0}]; puts $r
set r [expr {($y ? $x + 0 : 3) eq "16"}]; puts $r
set r [expr {(-(-$x)) eq "16"}]; puts $r
if {($y ? $x * 1 : 3) eq "16"} {puts yes} else {puts no}
return [expr {$x * 1}]}
puts [p 1 1]; puts [p 0 1]
### sp2
proc p {c y} {if {$c} {set x 1.50} else {set x 1e1}
set r [expr {$x + 0}]; puts $r
set r [expr {($y ? $x + 0 : 3) eq "1.5"}]; puts $r
set r [expr {[string length [expr {$x * 1}]] + 0}]; puts $r
if {($y ? $x * 1 : 3) eq "1.5"} {puts yes} else {puts no}
return [expr {$x * 1}]}
puts [p 1 1]; puts [p 0 1]
### sp3
proc p {c y} {if {$c} {set x " 5 "} else {set x +7}
set r [expr {$x + 0}]; puts <$r>
set r [expr {$x}]; puts <$r>
set r [expr {($y ? $x + 0 : 3) eq "5"}]; puts $r
set r [expr {$y ? $x + 0 : 3}]; puts <$r>
set r [expr {-(-$x)}]; puts <$r>
set r [expr {($x + 0) == "5"}]; puts <$r>
if {$x + 0 == 5} {puts yes} else {puts no}
return [expr {$x * 1}]}
puts [p 1 1]; puts [p 0 1]
### sp4
proc p {} {set x 0x10
set r [expr {$x eq "16"}]; puts $r
set r [expr {"$x" eq "16"}]; puts $r
set r [expr {($x) eq "0x10"}]; puts $r
set r [expr {$x}]; puts $r
set r [expr {1 ? $x : 0}]; puts $r
if {$x eq "16"} {puts yes} else {puts no}
if {$x == "16"} {puts yes} else {puts no}
}
p
### sp5
proc p {a} {set x " 5 "
set r [expr {$x eq $a}]; puts $r
set r [expr {$x ne " 5 "}]; puts $r
if {$x eq $a} {puts yes} else {puts no}
if {$a ne $x} {puts yes} else {puts no}
}
p 5; p " 5 "
### sp6
proc p {a} {set x 1.50
set r [expr {$x eq $a}]; puts $r
if {$x eq $a} {puts yes} else {puts no}
if {$a ne $x} {puts yes} else {puts no}
set y 0x1F
if {$a eq $y} {puts yes} else {puts no}
set z 1e3
if {$a eq $z} {puts yes} else {puts no}
set w 010
if {$a eq $w} {puts yes} else {puts no}
return [expr {$z}]
}
foreach q {1.5 1.50 0x1F 31 1e3 1000.0 010 8 10} {puts [p $q]}
### sp7
proc p {a} {set x 5
if {[string length $a]} {set x 0x10}
set r [expr {($x + 0) in {16 5}}]; puts $r
set r [expr {[string equal [expr {$x + 0}] 16]}]; puts $r
set r [expr {$x + 0}]; puts $r
set r [expr {($x + 0) < "abc"}]; puts $r
set r [expr {($x + 0) == "abc"}]; puts $r
set r [expr {(($x + 0) + 0) eq "16"}]; puts $r
set r [expr {(($x)) eq "16"}]; puts $r
set r [expr {+$x eq "16"}]; puts $r
return $x}
if {$tcl_version > 8.4} {p {}; p a}
### ordcmp
proc p {a} {if {$a} {set x 0x10} else {set x 010}; set r [expr {($x + 0) < "2x"}]; puts $r; set r [expr {($x + 0) > "abc"}]; puts $r;set r [expr {($x * 1) == "16"}]; puts $r}
p 1; p 0
### shad
proc p {a} {if {$a} {set x 1.0} else {set x 2}; set r [expr {$x + 0 + 0}]; puts $r; set r [expr {$x * 0}]; puts $r; set r [expr {$x - $x}]; puts $r; set r [expr {$x && 0}]; puts $r;set r [expr {$x || 1}]; puts $r}
p 1; p 0
