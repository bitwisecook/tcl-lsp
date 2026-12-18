puts "FXMARK h_fs_uplevel_nsev"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [uplevel 1 {info level}]}
namespace eval ns {puts "<[lvl]>"}
puts "<[lvl]>"
