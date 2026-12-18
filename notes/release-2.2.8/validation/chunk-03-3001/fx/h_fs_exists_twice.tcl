puts "FXMARK h_fs_exists_twice"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {set r [info exists zz]; return $r}
proc w {} {set a [lvl]; set b [lvl]; return "$a $b"}
puts "<[w]> <[lvl]>"
