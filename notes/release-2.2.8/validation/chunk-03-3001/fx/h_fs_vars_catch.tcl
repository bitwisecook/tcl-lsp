puts "FXMARK h_fs_vars_catch"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [lsort [info vars]]}
proc w {} {catch {lvl} r; return $r}
puts "<[w]> <[lvl]>"
