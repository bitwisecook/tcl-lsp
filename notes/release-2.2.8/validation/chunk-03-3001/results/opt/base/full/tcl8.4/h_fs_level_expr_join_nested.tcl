puts "FXMARK h_fs_level_expr_join_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [expr {[info} {level]}]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
