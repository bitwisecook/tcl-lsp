puts "FXMARK h_fs_locals_nsev"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [lsort [info locals]]}
namespace eval ns {puts "<[lvl]>"}
puts "<[lvl]>"
