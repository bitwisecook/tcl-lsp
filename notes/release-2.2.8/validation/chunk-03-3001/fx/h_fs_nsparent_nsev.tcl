puts "FXMARK h_fs_nsparent_nsev"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [namespace parent]}
namespace eval ns {puts "<[lvl]>"}
puts "<[lvl]>"
