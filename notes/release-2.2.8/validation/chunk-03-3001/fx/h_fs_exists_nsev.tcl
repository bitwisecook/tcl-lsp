puts "FXMARK h_fs_exists_nsev"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [info exists zz]}
namespace eval ns {puts "<[lvl]>"}
puts "<[lvl]>"
