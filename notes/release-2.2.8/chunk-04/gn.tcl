### a3354
proc f {} {set {my var} 1; append {my var} 2; puts ${my var}}
f
### b3354
proc f {} {set {my var} 1; lappend {my var} 3; puts ${my var}}
f
### c3354
proc f {} {set {a;b} 1; append {a;b} 2; puts ${a;b}}
f
### d3354
proc f {} {set {a$b} 1; append {a$b} 2; puts ${a$b}}
f
### e3354
proc f {} {set "my var" 1; append "my var" 2; puts ${my var}}
f
### f3354
proc f {} {set my\ var 1; append my\ var 2; puts ${my var}}
f
### g3354
proc f {} {set a({x y}) 1; append {a(x y)} 2; puts [array get a]}
puts [catch f m]:$m
### h3354
proc f {} {set {} 1; append {} 2; puts [set {}]}
f
### i3354
proc f {n} {set {my var} $n; append {my var} 2; append {my var} 3; puts ${my var}}
f 1
### j3354
proc f {} {set {my var} [list a]; lappend {my var} b; lappend {my var} c; puts ${my var}}
f
### k3354
proc f {} {set {my var} 1; incr {my var} 2; puts ${my var}}
f
### a3357
namespace eval tcl::mathfunc {proc sum3 {a b c} {expr {$a+$b+$c}}}
puts [expr "sum3(1,2,3)"]
### b3357
namespace eval tcl::mathfunc {proc sum3 {a b c} {expr {$a+$b+$c}}}
set x [expr "sum3(1,2,3)"]; puts $x; if "sum3(0,0,0)" {puts y} else {puts n}
### c3357
puts [catch {expr "nofunc(1)"} m]:$m
### d3357
puts [catch {expr "abc"} m]:$m; puts [catch {expr "$"} m]; puts [catch {expr "1 +"} m]
### e3357
puts [expr "max(1,2)"]; puts [expr "\"abc\""]; puts [expr "{a b}"]
### a3367
proc p {c} {if {[expr $c]} {puts yes} else {puts no}}
p {1==1}
### b3367
proc p {c} {puts [expr {[expr $c]}]}
p {1==1}
### c3367
proc p {c} {puts [expr {[expr "$c"]}]; puts [expr {[expr $c + 1]}]}
p {1*2}
