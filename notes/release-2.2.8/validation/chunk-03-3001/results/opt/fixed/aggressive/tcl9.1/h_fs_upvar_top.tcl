puts "FXMARK h_fs_upvar_top"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [upvar 1 zz y; info exists y]}
puts "<[lvl]>"
