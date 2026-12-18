puts "FXMARK h_fs_vars_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [lsort [info vars]]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
