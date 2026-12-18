puts "FXMARK h_fs_uplevelvars_nsev"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [uplevel 1 {lsort [info vars]}]}
namespace eval ns {puts "<[lvl]>"}
puts "<[lvl]>"
