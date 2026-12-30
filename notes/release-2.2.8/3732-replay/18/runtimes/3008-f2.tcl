interp create c
c eval {
    proc x {} {return [info frame 0]}
}
puts [c eval x]
proc runner {b} {eval $b}
puts [apply {b {eval $b}} {info frame 0}]
proc deep {b} {uplevel 1 [list runner $b]}; puts [deep {info frame 0}]
proc t {b} {eval [string trim $b]}; puts [t {info frame 0}]
puts [runner {*}{{info frame 0}}]
