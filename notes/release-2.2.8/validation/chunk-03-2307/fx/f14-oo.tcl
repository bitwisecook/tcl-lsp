# min 8.6
oo::class create C {
    method m {x} { set r 0; if {$x} { set r 1 } else { set r 2 } }
    method n {} { set s a; append s b }
    method u {} { set k 1; set k 2; return $k }
}
C create o
puts [o m 1][o m 0]
puts [o n]
puts [o u]
