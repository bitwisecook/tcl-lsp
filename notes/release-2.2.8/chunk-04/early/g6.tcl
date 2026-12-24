### and0
proc f {a} { if {$a && 0} {return y}; return n }
proc g {a} { if {$a || 1} {return y}; return n }
puts [catch {f abc} m]$m; puts [catch {g abc} m]$m; puts [f 1][g 0]
### and0-un
proc f {} { set r [expr {$zz && 0}]; return $r }
puts [catch {f} m]$m
### and0-ok
proc f {} { set n 0; for {set i 0} {$i < 3} {incr i} { if {$i > 1 && 0} {incr n}; if {$i && 0} {incr n 5}; if {0 && $i} {incr n 7}; if {1 || $i} {incr n 9} }; return $n }
puts [f]
### spell
proc f {} { foreach x {0x10 010 1e3 +5 " 5"} { set r [expr {$x + 0}]; puts $r; puts [expr {($x + 0) eq $x}]; if {($x * 1) eq "16"} {puts 16}; set q [expr {($x - 0) in {16 5 1000.0}}]; puts $q; puts [expr {$x / 1}] } }
if {[info tclversion] > 8.4} f
### spell2
proc f {} { set x 0x10; incr y; set r [expr {($x + 0) eq "16"}]; puts $r; set r [expr {+$x eq "16"}]; puts $r; set s [expr {(1 ? $x : 0) eq "16"}]; puts $s; set z [expr {"[expr {$x+0}]" eq "16"}]; puts $z }
if {[info tclversion] > 8.4} f
### strl
proc f {a} { if {[string length $a] == 0} {puts e}; if {[string length "x$a"] != 0} {puts n}; if {0 == [string length {}]} {puts z}; if {[string length [string trim $a]] == 0} {puts t}; if {[string length x$a] == 1} {puts o}; if {[string length $a$a] == 0} {puts d}; if {[string length "$a "] == 0} {puts w} ; if {[string length abc] == 0} {puts w2} }
f {}; f " "; f a
### strl2
proc f {a} { if {[string length $a; string length x] == 0} {puts e}; if {[string length "a\$b"] == 0} {puts q} else {puts r} }
f {}
### ifstr
proc p {} { set m {1 + 0}; if {$m} {puts z} }
proc q {} { set y yes; if {$y} {puts Y}; set e {}; if {$e} {puts E} }
puts [catch p e]$e; puts [catch q e]$e
### while1
proc p {} { set n 1; while $n {puts x; break}; set f 1+0; while $f {puts w; break}; set g 0; while $g {puts never}; set h 2; if $h==2 {puts h}; if $h&&$g {puts k} else {puts l}; if !$g {puts m} }
p
### elsif
proc p {a} { set n 3; if $a {puts a} elseif $n>2 {puts b} elseif $n {puts c} else {puts d} }
p 0; p 1
### for1
proc p {} { set n 3; for {set i 0} $n>5 {incr i} {puts $i}; for {set i 0} {$i<$n} {incr i} {puts $i} }
p
### lm
proc p {} { set l {a $b "c}; set m "x y"; foreach {u v} $m w "$m z" {puts $u$v$w}; if {[info tclversion]>8.5} {puts [lmap q $m {set q}]} }
p
### di
proc p {} { set d {a 1 b 2}; dict for {k v} $d {puts $k$v}; foreach {k v} [dict get {z {c 3}} z] {puts $k$v} }
if {[info tclversion]>8.4} p
### fev
proc p {} { set v x; set l {1 2}; foreach $v $l {puts $x}; set z 9; foreach q {1 2} {puts {$z}; puts "$z$q"} }
p
