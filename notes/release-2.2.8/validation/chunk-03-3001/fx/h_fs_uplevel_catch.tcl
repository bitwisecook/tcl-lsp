puts "FXMARK h_fs_uplevel_catch"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [uplevel 1 {info level}]}
proc w {} {catch {lvl} r; return $r}
puts "<[w]> <[lvl]>"
