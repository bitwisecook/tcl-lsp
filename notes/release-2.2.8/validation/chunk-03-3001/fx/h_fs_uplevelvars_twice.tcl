puts "FXMARK h_fs_uplevelvars_twice"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {set r [uplevel 1 {lsort [info vars]}]; return $r}
proc w {} {set a [lvl]; set b [lvl]; return "$a $b"}
puts "<[w]> <[lvl]>"
