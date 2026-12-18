puts "FXMARK h_fs_upvar_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [upvar 1 zz y; info exists y]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
