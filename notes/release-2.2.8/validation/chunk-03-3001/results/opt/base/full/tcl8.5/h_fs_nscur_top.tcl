puts "FXMARK h_fs_nscur_top"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [namespace current]}
puts "<[lvl]>"
