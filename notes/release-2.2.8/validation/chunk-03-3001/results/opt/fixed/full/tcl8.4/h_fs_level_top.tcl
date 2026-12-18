puts "FXMARK h_fs_level_top"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [info level]}
puts "<[lvl]>"
