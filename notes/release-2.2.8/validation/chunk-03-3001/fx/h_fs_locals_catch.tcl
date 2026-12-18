puts "FXMARK h_fs_locals_catch"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [lsort [info locals]]}
proc w {} {catch {lvl} r; return $r}
puts "<[w]> <[lvl]>"
