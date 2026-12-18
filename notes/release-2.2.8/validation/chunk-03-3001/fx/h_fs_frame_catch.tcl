puts "FXMARK h_fs_frame_catch"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [expr {[info frame] > 0}]}
proc w {} {catch {lvl} r; return $r}
puts "<[w]> <[lvl]>"
