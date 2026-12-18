puts "FXMARK h_fs_uplevelvars_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [uplevel 1 {lsort [info vars]}]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
