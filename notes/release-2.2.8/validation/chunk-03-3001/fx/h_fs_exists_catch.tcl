puts "FXMARK h_fs_exists_catch"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [info exists zz]}
proc w {} {catch {lvl} r; return $r}
puts "<[w]> <[lvl]>"
