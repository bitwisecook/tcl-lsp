### ub1
proc p {} {
    set x 1+1
    set r [expr $x*2]
    puts $r
    puts [expr $x*2]
    puts [expr "$x * 2"]
    return [expr $x*2]
}
puts [p]
### ub2
proc p {a} {
    set r [expr $a*1]
    puts $r
    set r [expr $a+0]; puts $r
    set r [expr $a==$a]; puts $r
    set r [expr "$a && 1"]; puts $r
    set r [expr [string length $a]==0]; puts $r
    set r [expr !$a==0]; puts $r
    set r [expr $a%8]; puts $r
    set r [expr $a**2]; puts $r
}
catch {p 5+3} m; puts $m; catch {p {1 ? 2 : 3}} m; puts $m; catch {p "1||0"} m; puts $m
### ub3
proc p {} {
    set x 1+1
    set y {$z}
    set z 4
    set r [expr $y+1]; puts $r
    set r [expr {$y eq "4"}]; puts $r
    set r [expr $y eq "4"]; puts $r
    set t {[incr z]}
    set r [expr $t+1]; puts $r
    set r [expr -$x]; puts $r
    set r [expr ($x)*2]; puts $r
    set r [expr {-$z}]; puts $r
}
p
### ub4
proc p {} {
    set o *
    set r [expr 2 $o 3]; puts $r
    set f abs
    set r [expr ${f}(-3)]; puts $r
    set r [expr "2 $o 3"]; puts $r
    set q {"a b"}
    set r [expr $q eq {"a b"}]; puts $r
}
p
### dynvar
proc p {} {
    set v l
    set l {a b}
    foreach $v {1 2} {}
    puts $l
    foreach x $l {puts $x}
}
p
### dynbody
proc p {} {
    set b {set l z}
    set l {a b}
    foreach i {1 2} $b
    puts $l
    foreach i $l {puts $i}
}
p
### dynbody2
proc p {} {
    set b "puts hi"
    foreach i {1 2} $b
}
p
### dynbody3
proc p {} {
    set b "return \}"
    foreach i {1 2} $b
}
puts [p]
### exprstmt
proc p {} {set x 1+1; expr $x*2}
puts [p]
### unsetloop
proc p {} {set r {}; foreach i {1 2} {set a 5; lappend r [catch {expr {$a && 0}}]; unset a}; lappend r [catch {expr {$a && 0}}]; return $r}
puts [p]
### unsetcond
proc p {c} {set a 5; if {$c} {unset a}; return [expr {$a && 0}]}
puts [catch {p 1} m]:$m
### elseifdead
proc p {} {set i 0; if {[incr i]} {puts $i} elseif [incr i 5]==1 {puts b}; return $i}
puts [p]
