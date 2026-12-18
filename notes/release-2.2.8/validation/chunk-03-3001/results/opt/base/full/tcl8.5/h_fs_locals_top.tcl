puts "FXMARK h_fs_locals_top"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [lsort [info locals]]}
puts "<[lvl]>"
