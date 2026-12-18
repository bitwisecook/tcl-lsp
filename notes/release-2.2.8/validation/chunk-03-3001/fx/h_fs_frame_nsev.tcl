puts "FXMARK h_fs_frame_nsev"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [expr {[info frame] > 0}]}
namespace eval ns {puts "<[lvl]>"}
puts "<[lvl]>"
