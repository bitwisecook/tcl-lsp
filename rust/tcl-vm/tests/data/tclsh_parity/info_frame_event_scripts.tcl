# The lines of a script `after` runs, with folded lines in it (#3796).
if {[catch {info frame 0}]} {
    puts "no info frame"
    exit
}
proc show {frame} {
    set out {}
    foreach key {type line proc cmd} {
        if {[dict exists $frame $key]} {lappend out [dict get $frame $key]}
    }
    return $out
}
proc wait {} {vwait ::done}
proc p {} {
    after 1 {
        set a \
            1
        puts [show [info frame 0]]
        set ::done 1
    }
    wait
    after 2 {
        set a 1
        puts [show [info frame 0]]; puts [info level]; puts [info frame]; set ::done 1
    }
    wait
    after idle {puts \
       [show [info frame 0]]; set ::done 1}
    wait
}
p
after 1 {set b \
  1
  puts [show [info frame 0]]; set ::done 1}
wait
proc q {} { set s {
   set b \
     1
   puts [show [info frame 0]]; set ::done 1}
   after 1 $s; wait; after 2 [list puts [show [info frame 0]]]; after 30 [list set ::done 2]; wait}
q
interp create i; i alias show show; i eval {proc z {} {after 1 {puts [show [info frame 0]]; set d 1}; vwait ::d}; z}
proc w {} {i eval {after 1 {
  puts [show [info frame 0]]; set d 1}; vwait ::d}}
w
