puts "FXMARK h_fs_nsparent_top"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [namespace parent]}
puts "<[lvl]>"
