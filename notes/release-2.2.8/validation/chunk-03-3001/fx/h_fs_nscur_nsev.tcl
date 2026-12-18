puts "FXMARK h_fs_nscur_nsev"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [namespace current]}
namespace eval ns {puts "<[lvl]>"}
puts "<[lvl]>"
