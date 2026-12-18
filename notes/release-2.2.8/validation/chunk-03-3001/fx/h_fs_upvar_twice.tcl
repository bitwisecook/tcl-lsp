puts "FXMARK h_fs_upvar_twice"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {set r [upvar 1 zz y; info exists y]; return $r}
proc w {} {set a [lvl]; set b [lvl]; return "$a $b"}
puts "<[w]> <[lvl]>"
