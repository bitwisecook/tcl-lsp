puts "FXMARK h_fs_upvar_nsev"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [upvar 1 zz y; info exists y]}
namespace eval ns {puts "<[lvl]>"}
puts "<[lvl]>"
