puts "FXMARK h_fs_level0_catch"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [info level 0]}
proc w {} {catch {lvl} r; return $r}
puts "<[w]> <[lvl]>"
