### ub-assign
proc p {} { set l 1+2; set r [expr $l*2]; puts $r; set q [expr {$l eq "1+2"}]; puts $q; return [expr $l*2] }
puts [p]
### ub-assign2
proc p {x} { set r [expr $x%8==0]; puts $r; set s [expr $x+0]; puts $s; expr $x*1 }
puts [p 5+3]
### ub-if
proc p {x} { if $x%8==0 {puts y} else {puts n}; if $x+0==8 {puts y2}; if "$x == 8" {puts q}; if !$x {puts z} }
p 5+3; p 8
### ub-if2
proc p {x} { if $x==0&&1 {puts y} else {puts n}; if (($x)==1) {puts w}; if 1&&$x {puts v}; while !($x) {puts u; break} }
p 0; p 1
### ub-cmp
proc p {a b} { if [string length $a]==0 {puts e}; if [string\ compare $a $b]==0 {puts s}; if [string compare $a $b]==0 {puts same} ; if {[string compare $a $b]==0} {puts same2} }
catch {p {} {}}; proc q {a b} { if [string length $a]==0 {puts e}; if [string compare $a $b]==0 {puts same}; if {![string length $a]} {puts e3} }
q {} {}; q a b
### br-str
proc p {} { set m {1 + 0}; if {[catch {if {$m} {puts z}} e]} {puts $e}; set y yes; if {$y} {puts Y}; set o off; if {!$o} {puts O}; set e {}; puts [catch {if {$e} {puts E}}] }
p
### br-num
proc p {} { set n 010; if {$n == 8} {puts 8}; if {$n == 10} {puts 10}; if {$n eq "010"} {puts s}; set h 0x1F; puts [expr {$h}]; if {$h eq "0x1F"} {puts hs}; if {$h == 31} {puts hh} }
p
### br-ws
proc p {} { set n " 5 "; if {$n == 5} {puts 5}; if {$n eq " 5 "} {puts s}; set r [expr {$n eq "5"}]; puts $r; set z -3; puts [expr {2-$z}]; set k [expr {2-$z}]; puts $k; puts [expr {2**$z}] }
if {[info tclversion]>8.4} p
### br-neg
proc p {a} { set z -3; if {$a-$z > 0} {puts g}; set r [expr {$a - $z}]; puts $r; set r [expr {-$z}]; puts $r; set r [expr {$a*-$z}]; puts $r; set q [expr {$a-$z**2}]; puts $q }
if {[info tclversion]>8.4} {p 2}
### br-pow
proc p {a} { set z -2; set q [expr {$z**2+$a}]; puts $q; set r [expr {$z ** $a}]; puts $r; set s [expr {~$z+$a}]; puts $s; if {$z**2 == $a} {puts eq} }
if {[info tclversion]>8.4} {p 4}
### br-name
proc p {a} { set z inf; set q [expr {$z eq $a}]; puts $q; set t true; set r [expr {$t eq $a}]; puts $r; set u [expr {$t ? $a : 0}]; puts $u; set w [expr {$t && $a}]; puts $w}
p 1
