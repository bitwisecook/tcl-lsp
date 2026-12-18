puts "FXMARK h_fs_level0_top"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [info level 0]}
puts "<[lvl]>"
