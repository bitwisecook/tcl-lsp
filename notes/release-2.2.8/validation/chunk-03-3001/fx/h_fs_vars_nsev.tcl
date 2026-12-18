puts "FXMARK h_fs_vars_nsev"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [lsort [info vars]]}
namespace eval ns {puts "<[lvl]>"}
puts "<[lvl]>"
