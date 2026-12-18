puts "FXMARK h_fs_frame_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [expr {[info frame] > 0}]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
