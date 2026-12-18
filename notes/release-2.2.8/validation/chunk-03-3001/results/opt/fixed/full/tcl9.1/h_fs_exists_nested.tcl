puts "FXMARK h_fs_exists_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [info exists zz]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
