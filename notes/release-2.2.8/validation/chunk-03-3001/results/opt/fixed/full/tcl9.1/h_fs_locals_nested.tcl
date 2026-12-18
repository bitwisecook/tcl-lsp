puts "FXMARK h_fs_locals_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [lsort [info locals]]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
