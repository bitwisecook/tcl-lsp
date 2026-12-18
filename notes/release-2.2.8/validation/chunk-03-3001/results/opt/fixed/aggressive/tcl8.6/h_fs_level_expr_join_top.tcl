puts "FXMARK h_fs_level_expr_join_top"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [expr {[info} {level]}]}
puts "<[lvl]>"
