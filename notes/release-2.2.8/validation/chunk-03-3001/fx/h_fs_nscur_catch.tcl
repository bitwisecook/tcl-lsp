puts "FXMARK h_fs_nscur_catch"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [namespace current]}
proc w {} {catch {lvl} r; return $r}
puts "<[w]> <[lvl]>"
