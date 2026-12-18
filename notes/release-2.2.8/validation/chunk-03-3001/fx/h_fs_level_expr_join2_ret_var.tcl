puts "FXMARK h_fs_level_expr_join2_ret_var"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {set r [expr 0 + {[info level]}]; return $r}
proc w {} {set z [lvl]; return $z}
puts "<[w]> <[lvl]>"
