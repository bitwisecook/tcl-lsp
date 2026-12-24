### ctrlz
proc p {} {set l "\x1a"; puts [string length "x$l"]; puts y}
p
puts z
### ctrlz2
proc p {} {set l "a\x1a"; foreach q $l {puts [string length $q]}; puts y}
p
puts z
### cr
proc p {} {set l "a\rb"; puts [string map {\n N \r R} "x$l"]; puts y}
p
### crlf
proc p {} {set l "a\r\nb"; puts [string map {\n N \r R} "x$l"]; if {[string length "$l"]==4} {puts four}}
p
### crexpr
proc p {a} {set l "a\rb"; if {$a eq $l} {puts same}; foreach z $l {puts [string length $z]}}
p "a\rb"
### nul
proc p {} {set l "a\0b"; puts [string length "x$l"]; if {$l eq "a\0b"} {puts same}}
p
### uni
proc p {a} {set l "\u00e9\u4e2d"; puts [string length "x$l"]; if {$a eq $l} {puts same}; puts [string length [string range "q\u00e9" 0 1]]; puts "z[string length "q\u00e9"]"}
p "\u00e9\u4e2d"
### uni_brace
proc p {a} {set l "\u00e9\}"; set r "x$l"; puts [string length $r]; if {$a eq $l} {puts same}}
p "\u00e9\}"
### fe_reassign
proc p {} {set l {a b}; foreach x $l {puts $x; set l {c d}}; foreach y $l {puts $y}}
p
### fe_loop
proc p {} {set l {a b}; set n 0; while {$n < 2} {foreach x $l {puts $x}; set l {c d}; incr n}}
p
### fe_nested
proc p {} {set l {a b}; foreach q {1 2} {foreach x $l {puts $x; append l z}}}
p
### fe_shadow
proc p {} {set x {a b}; foreach x $x {puts $x}; foreach y $x {puts $y}}
p
### fe_shadow2
proc p {} {set x {a b}; set y {c d}; foreach x $x y $x {puts $x$y}; foreach x $y {puts $x}}
p
### fe_varname
proc p {} {set v i; set l {a b}; foreach $v $l {puts $i}; foreach "$v j" $l {puts $i$j}}
p
### fe_bodyvar
proc p {} {set b {puts $i}; set l {a b}; foreach i $l $b}
p
### fe_quoted
proc p {} {set b "c \{d\}"; foreach i "a $b" {puts $i}; foreach i [list a $b] {puts $i}; foreach i a$b {puts $i}}
p
### fe_expand
proc p {} {set l {a b}; foreach {*}{i $l} {puts $i}; foreach i {*}{"x y"} {puts $i}}
if {$tcl_version > 8.4} p
### fe_global
set l {a b}; foreach x $l {puts $x; set l {c}}; foreach y $l {puts $y}
### fe_ns
namespace eval foo {variable l {a b}; foreach x $l {puts $x}; set l {q}; foreach x $l {puts $x}}
### fe_empty
proc p {} {set l {}; foreach x $l {puts $x}; set l "a\nb"; foreach x $l {puts $x}; set l "a\\\nb"; foreach x $l {puts $x}}
p
### fe_trace
set l {a b}; proc t {args} {upvar l l; puts tr}; trace variable l r t; foreach x $l {puts $x}
### fe_cmd
proc p {} {set l {a b}; foreach x [lrange $l 0 0] {puts $x}; foreach x [expr {"a b"}] {puts $x}; foreach x [expr {1+2}] {puts $x}}
p
### lmap
proc p {} {set l {a $b}; puts [lmap x $l {string length $x}]}
if {$tcl_version > 8.5} p
### dictfor
proc p {} {set l {a $b}; dict for {k v} $l {puts $k$v}}
if {$tcl_version > 8.4} p
### deadfe
proc p {} {set l {a b}; foreach x $l {puts $x}; return ok}
puts [p]
### join1
proc p {} {set l {a b}; puts x$l; puts $l$l; puts "$l"; puts "{$l}"; puts "\[$l]"; puts a\ $l}
p
### join2
proc p {} {set l "\}"; puts "{$l"; puts "{}$l"}
p
### join3
proc p {} {set l "a\\"; puts "x$l"; puts "x${l}n"; puts x${l}n; puts "${l}\n"; puts $l\n}
p
### join4
proc p {} {set l {$}; puts "x${l}abc"; puts "x${l}{abc}"; puts "x$l\[a]"; puts x${l}abc}
p
### join5
proc p {} {set l a; set ab(1) 3; set a 5; puts "$::l$l"; puts "\$$l"; puts "\\$l"; puts "$ $l"; puts "$::$l"; puts "$::a:$l"}
set l L; set a 7
p
### join6
proc p {q} {set l b; set k (x); set m ::z; puts "$q$l"; puts "$q$k"; puts "$q$m"; puts $q$l$k; puts ${q}$k}
p 1
### join7
proc p {q} {set k x; set arr(x) 1; puts "$arr($k)"; puts "[set arr($k)]"; set k "a b"; set arr($k) 4; puts "$arr($k)"; puts $arr($k)}
p 1
### cmdinner
proc p {} {set l "a b"; puts "z[string length $l]"; set l ""; puts "z[string length $l]y"; set l {$q}; puts "z[string length $l]"; set l "\}"; puts "z[string length $l]"; set l "\]"; puts "z[string length $l]"}
p
### cmdinner2
proc f {args} {return [llength $args]:$args}
proc p {} {set l "a b"; puts "z[f $l]"; set l ""; puts "z[f $l]y"; set l {$q}; puts "z[f $l]"; set l "\}"; puts "z[f $l]"; set l "\]"; puts "z[f $l]"; set l {"}; puts "z[f $l]"; set l {#}; puts "z[f $l]"; set l {;}; puts "z[f $l]"; set l {{*}a}; puts "z[f $l]"; set l {x"y}; puts "z[f $l]"; puts "z[f "a$l"]"}
p
### cmdinner3
proc f {args} {return [llength $args]:$args}
proc p {} {set l "x\}y"; puts "z[f a$l]"; puts "z[f "a$l"]"; puts "z[f {a$l}]"; set l "abc"; puts "z[f "\$$l"]";puts "z[f a${l}c]"; set l {p q}; puts "z[f a$l]"}
p
