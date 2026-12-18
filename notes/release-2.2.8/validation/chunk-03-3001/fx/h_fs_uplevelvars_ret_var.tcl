puts "FXMARK h_fs_uplevelvars_ret_var"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {set r [uplevel 1 {lsort [info vars]}]; return $r}
proc w {} {set z [lvl]; return $z}
puts "<[w]> <[lvl]>"
