puts "FXMARK h_fs_level_eval_twice"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {set r [eval {info level}]; return $r}
proc w {} {set a [lvl]; set b [lvl]; return "$a $b"}
puts "<[w]> <[lvl]>"
