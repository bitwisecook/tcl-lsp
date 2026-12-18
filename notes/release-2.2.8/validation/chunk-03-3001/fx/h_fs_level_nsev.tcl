puts "FXMARK h_fs_level_nsev"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [info level]}
namespace eval ns {puts "<[lvl]>"}
puts "<[lvl]>"
