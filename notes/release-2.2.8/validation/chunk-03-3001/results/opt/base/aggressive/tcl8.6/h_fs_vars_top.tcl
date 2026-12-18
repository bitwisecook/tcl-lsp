puts "FXMARK h_fs_vars_top"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [lsort [info vars]]}
puts "<[lvl]>"
