puts "FXMARK h_fs_nsparent_catch"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [namespace parent]}
proc w {} {catch {lvl} r; return $r}
puts "<[w]> <[lvl]>"
