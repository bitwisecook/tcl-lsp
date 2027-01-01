# Equal substitutions of one command each have their own line (#3796).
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
proc p {} {
    list [dict get [info frame 0] line] \
        [dict get [info frame 0] line]
}
puts [p]
proc p2 {} {
    list a [list [dict get [info frame 0] line] \
        [dict get [info frame 0] line]] x[dict get [info frame 0] line] \
     x[dict get [info frame 0] line]y "[dict get [info frame 0] line]
     "
}
puts [p2]
set v [list [dict get [info frame 0] line] \
  [dict get [info frame 0] line]]
puts $v
proc id args {return $args}
proc p3 {} {
   set a [id [dict get [info frame 0] line] \
      [dict get [info frame 0] line] [id \
      [dict get [info frame 0] line]]]
   if {[dict get [info frame 0] line] == 1 ||
       [dict get [info frame 0] line] > 1} {
       puts $a}
   id [show [info frame 0]] \
     [show [info frame 0]]
}
puts [p3]
id [puts [show [info frame 0]]] \
     [puts [show [info frame 0]]]
