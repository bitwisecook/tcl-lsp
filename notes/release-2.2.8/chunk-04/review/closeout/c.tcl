### n1
proc f {} {set {my var} 1; append {my var} 2 3; lappend {my var} {a b}; puts ${my var}; puts [info locals]}
f
### n2
proc f {} {set {a[b]} 1; append {a[b]} 2; puts ${a[b]}; puts [info locals]}
f
### n3
proc f {} {set {a{b} 1; append {a{b} 2; puts [info locals]}; puts x}
puts [catch f m]:$m
### n3b
proc f {} "set a\\{b 1; append a\\{b 2; puts \[info locals\]"
f
### n3c
set "a\{b" 1
append "a\{b" 2
puts [info vars a*]
### n4
proc f {} {set {a{b}c} 1; append {a{b}c} 2; puts [info locals]}
f
### n5
proc f {} {set {a\b} 1; append {a\b} 2; puts [info locals]}
f
### n6
proc f {} {set {a\} 1; append {a\} 2; puts [info locals]}
puts [catch f m]
### n7
set {#x} 1
append {#x} 2
puts ${#x}
### n8
proc f {} {set {#x y} 1; append {#x y} 2; puts [info locals]}
f
### n9
proc f {} {set {arr(a b)} 1; append {arr(a b)} 2; puts [array get arr]}
f
### n10
proc f {} {set "arr(a b)" 1; append "arr(a b)" 2; puts [array get arr]}
f
### n11
proc f {} {set arr(k) 1; append arr(k) 2; puts [array get arr]}
f
### n12
proc f {} {set {arr($k)} 1; append {arr($k)} 2; puts [array get arr]}
f
### n13
namespace eval n {}
set {::n::a b} 1
append {::n::a b} 2
puts ${::n::a b}
### n14
namespace eval n {variable {q r}; set {q r} 1; append {q r} 2; puts ${q r}}
### n15
proc f {} {set {} 1; append {} 2; puts [info locals]:[set {}]}
f
### n16
proc f {} {set "" 1; append "" 2; puts [set ""]}
f
### n17
proc f {} {set {a"b} 1; append {a"b} 2; puts [info locals]}
f
### n18
proc f {} {set a\$b 1; append a\$b 2; puts [info locals]}
f
### n19
proc f {} {set {a
b} 1; append {a
b} 2; puts [info locals]}
f
### n20
proc f {} {set {a\
b} 1; append {a\
b} 2; puts [info locals]}
f
### n21
proc f {} {append {my var} 1; append {my var} 2; puts ${my var}}
f
### n22
proc f {} {lappend {my var} 1; lappend {my var} {2 3}; puts ${my var}}
f
### n23
proc f {} {set "my var" 1; append {my var} 2; puts ${my var}}
f
### n24
proc f {} {set my\ var 1; append {my var} 2; puts ${my var}}
f
### n25
proc f {} {set {my var} 1; append my\ var 2; puts ${my var}}
f
### n26
proc f {} {set -x 1; append -x 2; puts [set -x]}
f
### n27
proc f {} {set é 1; append é 2; puts [string length ${é}]}
f
### n28
proc f {} {set {*}x 1; append {*}x 2; puts [info locals]}
puts [catch f m]
### n29
proc f {} {set {{*}x} 1; append {{*}x} 2; puts [info locals]}
f
### n30
proc f {} {set {a}b} 1; append {a}b} 2; puts hi}
puts [catch f]
### n31
proc f {} {set {arr(]} 1; append {arr(]} 2; puts [info locals]}
f
### n32
proc f {} {set {x(a;b)} 1; append {x(a;b)} 2; puts [array get x]}
f
### n33
proc f {} {set x(a{b) 1; append x(a{b) 2; puts [array get x]}; puts z}
puts [catch f]
### n34
proc f {} {set {a	b} 1; append {a	b} 2; puts [info locals]}
f
### n35
proc f {} {set "a\tb" 1; append "a\tb" 2; puts [info locals]}
f
### n36
set [format %c 97] 1
append a 2
puts $a
### n37
proc f {} {puts [set {m v} 1; append {m v} 2]; puts ${m v}}
f
### n38
proc f {} {set ::g(1\ 2) 1; append ::g(1\ 2) 2; puts [array get ::g]}
f
### n39
proc f {} {set "a;b" 1; append "a;b" 2; puts ${a;b}}
f
### n40
proc f {} {set {a'b,c} 1; append {a'b,c} 2; puts ${a'b,c}}
f
### n41
proc f {} {set {~} 1; append {~} 2; puts ${~}}
f
### n42
proc f {} {set x(a) 1; append x(a) { b c}; lappend x(a) d; puts $x(a)}
f
### n43
eval {set {my var} 1; append {my var} 2}; puts ${my var}
### n44
proc f {} {set "a$b" 1}
proc g {} {set b k; set "a$b" 1; append "a$b" 2; puts $ak}
g
### n45
proc f {} {set x 1; append x {a}b; puts $x}
puts [catch f]
### n46
proc f {} {set {x y} {}; append {x y} "" {}; puts <${x y}>}
f
### n47
proc f {} {set {x y} "a\"b"; append {x y} {"}; puts ${x y}}
f
### n48
proc f {} {set {x y} 1; set q 2; append {x y} $q; puts ${x y}$q}
f
