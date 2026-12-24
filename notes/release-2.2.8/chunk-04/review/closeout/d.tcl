### l1
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb\nc"; close $h
proc f {} {set r {}; foreachLine l t.txt {lappend r $l}; puts [info exists l]<$l>$r}
f
### l2
cd [file dirname [info script]]; close [open t.txt w]
proc f {} {foreachLine l t.txt {set z 1}; puts [info exists l][info exists z]<$l>}
f
### l3
cd [file dirname [info script]]; close [open t.txt w]
proc f {} {set z 0; foreachLine l t.txt {set z 1}; if {$z} {puts yes} else {puts no}; puts $z}
f
### l4
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb\nc"; close $h
proc f {} {set z 0; foreachLine l t.txt {incr z}; puts $z}
f
### l5
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb\nc"; close $h
proc f {} {foreachLine l t.txt {if {$l eq "b"} {return found}}; return none}
puts [f]
### l6
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb\nc"; close $h
proc f {} {foreachLine {l m} t.txt {puts ${l m}}; puts [lsort [info locals]]}
f
### l7
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb\nc"; close $h
proc f {} {set l 1; set m 2; foreachLine {l m} t.txt {}; puts $l$m}
f
### l8
proc f {} {puts [catch {foreachLine l nofile.txt {puts $l}} m]:$m; puts [info exists l]}
f
### l9
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "t.txt"; close $h
proc f {} {set p t.txt; foreachLine p $p {puts <$p>}; puts <$p>}
f
### l10
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
set n 0
foreachLine l t.txt {incr n; puts $n$l}
puts $n<$l>
### l11
cd [file dirname [info script]]; set h [open "x y" w]; puts $h "a\nb"; close $h
proc f {} {foreachLine l {x y} {puts $l}; foreachLine l "x y" {puts $l; break}; puts $l}
f
### l12
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {set k 5; foreachLine l t.txt {puts $k; set k 6}; puts $k}
f
### l13
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {foreachLine l t.txt {set b 5}; puts $b}
f
### l14
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {foreachLine l t.txt {puts [catch {puts $b}]; set b 5}; puts $b}
f
### l15
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "3\n4"; close $h
proc f {} {set s 0; foreachLine l t.txt {set s [expr {$s + $l}]}; return $s}
puts [f]
### l16
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "3\n4"; close $h
proc f {file} {foreachLine l $file {puts $l; set r x$l}; return $r}
puts [f t.txt]
### l17
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "3\n4"; close $h
proc g {file} {foreachLine l $file {puts $l}}
proc f {} {g t.txt; g t.txt}
f
### l18
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "3\n4"; close $h
proc f {} {set x [foreachLine l t.txt {incr n}]; puts <$x>$n}
f
### l19
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {foreachLine a(x) t.txt {puts $a(x)}; puts [array get a]}
f
### l20
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {foreachLine ::gl t.txt {puts $::gl}; puts [info exists ::gl]}
f
### l21
proc foreachLine {v f b} {puts "mine $v $f"; uplevel 1 $b}
proc f {} {set l q; foreachLine l t.txt {puts $l}; puts $l}
f
### l22
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {foreachLine l t.txt {if {$l eq ""} {puts blank} else {puts $l}}; if {$l eq ""} {puts end}}
f
### l23
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {foreachLine l t.txt {foreach c {1 2} {puts $l$c; set q $c}}; puts $q; return [string length $l]}
puts [f]
### l24
cd [file dirname [info script]]; close [open t.txt w]
proc f {} {foreachLine l t.txt {return x}; set k 1; puts $k; return y}
puts [f]
### l25
cd [file dirname [info script]]; close [open t.txt w]
proc f {} {foreachLine l t.txt {set b 5}; puts $b}
puts [catch f m]:$m
### l26
cd [file dirname [info script]]; close [open t.txt w]
proc f {} {set l old; foreachLine l t.txt {break}; puts <$l>}
f
### l27
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {set msg {}; foreachLine l t.txt {append msg $l; append msg -}; puts $msg}
f
### l28
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {set l t.txt; set y $l; foreachLine l $y {puts $y$l}; puts $y}
f
### l29
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {foreachLine l t.txt {continue; puts no}; foreachLine l t.txt {}; puts done}
f
### l30
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {set n t; foreachLine l $n.txt {puts [lindex {p q} 1]$l}; foreachLine l [string tolower T.TXT] {puts $l}}
f
### l31
cd [file dirname [info script]]; set h [open t.txt w]; puts $h "a\nb"; close $h
proc f {} {::foreachLine l t.txt {puts $l}; puts <$l>}
f
