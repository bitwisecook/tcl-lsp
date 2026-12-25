# #2952: Keep live stores before updates to runtime-selected Tcl variable names [closed/completed]
proc a {name} {set x 1; set y 2; incr $name; list $x $y}
puts [a x][a y]
proc b {name} {set x 1; append $name z; lappend $name q; set x}
puts [b x]
proc c {name key} {array set arr {k 1 j 2}; incr ${name}($key) 5; list $arr(k) $arr(j)}
puts [c arr k][c arr j]
proc d {name} {set x 5; set $name 6; set r $x; set x 7; unset $name; list $r [info exists x]}
puts [d x][d y_]
proc e {} {set n v; set v 1; incr $n; set n w; set w 9; incr $n; list $v $w}
puts [e]
proc f {i} {set v0 a; set v1 b; append v$i $i; set v$i [set v$i]$i; list $v0 $v1}
puts [f 0][f 1]
proc g {name} {global gg; set gg 1; incr $name; return $gg}
puts [g gg][g ::gg]
proc h {name} {set x 1; upvar 0 $name alias; incr alias 4; list $x}
puts [h x][catch {h nosuch_} m]$m
proc i {name} {set x 1; foreach $name {7 8} {}; set r $x; set x 3; regexp {(.)} abc $name; list $r $x}
puts [i x][i q]
proc j {name} {set x 1; catch {error boom} $name; set r $x; scan 42 %d $name; list $r $x}
puts [j x][j q]
