puts "FXMARK h_fs_locals_twice"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {set r [lsort [info locals]]; return $r}
proc w {} {set a [lvl]; set b [lvl]; return "$a $b"}
puts "<[w]> <[lvl]>"
