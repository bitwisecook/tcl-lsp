puts "FXMARK h_fs_nscur_twice"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {set r [namespace current]; return $r}
proc w {} {set a [lvl]; set b [lvl]; return "$a $b"}
puts "<[w]> <[lvl]>"
