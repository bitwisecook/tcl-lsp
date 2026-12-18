puts "FXMARK h_fs_level_str_nsev"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return "L=[info level]"}
namespace eval ns {puts "<[lvl]>"}
puts "<[lvl]>"
