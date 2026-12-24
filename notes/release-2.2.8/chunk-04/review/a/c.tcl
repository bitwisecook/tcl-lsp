### ei1
proc p {} {set x 0; if {[incr x] == 5} {puts a} elseif $x==0 {puts yes} else {puts no}}
p
### ei2
proc p {} {set x 0; set y 0; if {[set x 1] == 5} {puts a} elseif $x {puts yes} else {puts no}; puts $x}
p
### ei3
proc p {a} {set x 0; if {$a} {puts a} elseif $x {puts yes} else {puts no}}
p 0
### ei4
proc p {a} {set x 1+1; if {$a} {puts a} elseif $x==2 {puts yes} else {puts no}}
p 0
### ei5
proc p {a} {set x 3; if {$a} {puts a} elseif $x==3 {puts yes} else {puts no}}
p 0
### w1
proc p {} {set x 1; set n 0; while $x {incr n; set x 0; if {$n > 3} break}; puts $n}
p
### w2
proc p {} {set x 1; set n 0; while $x==1 {incr n; set x 0; if {$n > 3} break}; puts $n}
p
### w3
proc p {} {set x 0; while $x<3 {incr x; if {$x>6} break}; puts $x}
p
### w4
proc p {} {set n 0; for {set i 0} $i<3 {incr i} {incr n; if {$n>6} break}; puts $n}
set i 1
if {[catch p m]} {puts $m}
### w5
proc p {} {set i 5; set n 0; for {set i 0} $i<3 {incr i} {incr n; if {$n>6} break}; puts $n}
p
### w6
proc p {} {set i 1; set n 0; for {set i 0} $i {incr i} {incr n; if {$n>6} break}; puts $n}
p
### cat1
proc p {} {set x 1; set y 0; if $x$y==10 {puts a} else {puts b}; if 1$y {puts a}; if $y$y {puts c}; if 0x$x==1 {puts d}; if $x.5>1.2 {puts e}; if -$x<0 {puts f}; if $y.$y {puts g} else {puts h}}
p
### cat2
proc p {} {set x -3; if $x**2==9 {puts a} else {puts b}; if 2-$x==5 {puts c}; if 2$x==-1 {puts d}; if !$x {puts z}}
if {$tcl_version > 8.4} p
### cat3
proc p {} {set x 010; if $x==8 {puts a} else {puts b}; set y 0x10; if $y==16 {puts a}; set z " 4 "; if $z==4 {puts q}; if "$z==4" {puts q}; if 0$x==8 {puts r} else {puts s}}
p
### cat4
proc p {} {set o ==; set x 1; if $x$o$x {puts a}; set o ||0; if $x$o {puts b}; set t true; if $t {puts c}; if !$t {puts d} else {puts dd}; if $t&&1 {puts e}; set n no; if $n {puts x}}
p
### cat5
proc p {} {set t {"a b"}; if $t=="a" {puts a} else {puts b}; if {$t eq {"a b"}} {puts c}}
p
### cat6
proc p {} {set x {[puts hi]1}; if $x {puts a}; set y {$z}; set z 1; if $y {puts b}; if $y==1 {puts c}}
puts [catch p m]:$m
### cat7
proc p {} {set x {}; if $x {puts a}}
puts [catch p m]:$m
### cat8
proc p {} {set x abc; if $x {puts a}}
puts [catch p m]:$m
### mf
namespace eval ::tcl::mathfunc {proc abs {x} {return 7}}
proc p {} {set x -1; if abs($x)==7 {puts seven} else {puts one}; if {abs($x)==7} {puts seven} else {puts one}; puts [expr {abs($x)}]}
if {$tcl_version > 8.4} p
### e1
proc p {a} {set x {a "b" \{ $c [d]}; puts [expr {$a eq $x}]; if {$a eq $x} {puts y}; puts [expr {"$a" eq "$x"}]; set r [expr {$x eq $a}]; puts $r; puts [expr {"z$x" eq "z$a"}]; return [expr {$a eq $x}]}
puts [p {a "b" \{ $c [d]}]
### e2
proc p {a} {set x {a\nb}; puts [expr {$a eq $x}]; set x "a\nb"; puts [expr {$a eq $x}]; set x "a\\\nb"; puts [expr {$a eq $x}]}
p {a\nb}; p "a\nb"; p "a\\\nb"
### e3
proc p {a} {set x {$q}; puts [expr {{$x} eq $a}]; puts [expr {"\$x" eq $a}]; puts [expr {"$x$x" eq $a}]; puts [expr {"[set x]" eq $a}]; puts [expr {[string length $x]}]; puts [expr {[string length "$x"] + 0}]}
p {$x}; p {$q$q}; p {$q}
### e4
proc p {a} {set x "\}"; if {[string length $x] == $a} {puts a}; if {[string length "$x"] == $a} {puts b}; if {[string length "a $x"] == $a} {puts c}; set x "a b"; if {[llength $x] == $a} {puts d};if {[llength [list $x]] == $a} {puts d}; puts [expr {[string length $x]+$a}]}
p 1; p 3; p 2
### e5
puts [expr {"a\$b"}]; puts [expr {"a\[b"}]; puts [expr {{$x}}]; puts [expr {1 ? {a[b]} : ""}]; puts [expr {"\}"}]; puts [expr {"\\"}]; puts [expr {"#"}]; puts [expr {"a\nb"}]
proc p {} {puts [expr {"\{"}]; puts [expr {"a \} b"}]; return [expr {"\{ \$"}]}
puts [p]
### e6
proc p {} {set x [expr {"\{ \$"}]; puts $x; set y [expr {"a;b"}]; puts $y; set z [expr {""}]; puts <$z>; puts "<[expr {"\}"}]>"; puts "<[expr {"a b"}]>"}
p
### e7
puts [expr {"0x10"}]; puts [expr {"010"}]; puts [expr {" 5 "}]; puts [expr {"1e3"}]; puts [expr {"true"}]; puts [expr {1.0}]; puts [expr {"1.50"}]; puts [expr {{ 5}}]; puts [expr 0x1F]; puts [expr "0x10"]; puts [expr " 5 "]
### e8
puts [expr {[expr {"0x10"}]}]; puts [expr {[expr {" 5 "}]}]; proc p {x} {puts [expr {[expr {$x}]}]; return [expr {[expr {$x}]}]}; foreach x {0x10 010 { 5 } abc 1.50 {}} {puts <[catch {p $x} m]:$m>}
### e9
proc p {x} {puts [expr [expr $x]]; puts [expr [expr {$x}]]; puts [expr [expr {1+2}]]; puts [expr {[expr 1+2]}]; puts [expr {[expr 1 + 2]*2}]; puts [expr {-[expr 1 + 2]}]; puts [expr {[expr 1 + 2]}]}
p 1+1
### e10
proc p {x} {puts [expr {[expr {$x} ]}]; puts [expr {[ expr {$x}]}]; puts [expr {[expr {$x};]}]; puts [expr {[expr {$x
}]}]; if {[expr {$x};]} {puts a}; if {[expr {$x} \
 + 1]} {puts b}; if {[expr {$x + \
1}]} {puts c}}
p 1
### e11
proc p {x} {if {[expr {$x # hey
}]} {puts a}; if {[expr {$x # hey}]} {puts a}; puts [expr {[expr {$x # yo}]}]}
if {$tcl_version >= 9.0} {p 1}
