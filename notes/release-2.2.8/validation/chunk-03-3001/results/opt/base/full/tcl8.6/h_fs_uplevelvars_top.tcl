puts "FXMARK h_fs_uplevelvars_top"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [uplevel 1 {lsort [info vars]}]}
puts "<[lvl]>"
