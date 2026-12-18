puts "FXMARK h_fs_level_str_twice"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {set r "L=[info level]"; return $r}
proc w {} {set a [lvl]; set b [lvl]; return "$a $b"}
puts "<[w]> <[lvl]>"
