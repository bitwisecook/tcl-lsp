puts "FXMARK h_fs_frame_twice"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {set r [expr {[info frame] > 0}]; return $r}
proc w {} {set a [lvl]; set b [lvl]; return "$a $b"}
puts "<[w]> <[lvl]>"
