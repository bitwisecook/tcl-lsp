puts "FXMARK h_fs_level_catch_twice"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {set r [catch {info level} r; set r]; return $r}
proc w {} {set a [lvl]; set b [lvl]; return "$a $b"}
puts "<[w]> <[lvl]>"
