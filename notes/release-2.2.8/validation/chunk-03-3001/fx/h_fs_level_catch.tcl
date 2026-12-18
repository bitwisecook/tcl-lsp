puts "FXMARK h_fs_level_catch"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [info level]}
proc w {} {catch {lvl} r; return $r}
puts "<[w]> <[lvl]>"
