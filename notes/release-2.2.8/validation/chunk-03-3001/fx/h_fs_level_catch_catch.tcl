puts "FXMARK h_fs_level_catch_catch"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [catch {info level} r; set r]}
proc w {} {catch {lvl} r; return $r}
puts "<[w]> <[lvl]>"
