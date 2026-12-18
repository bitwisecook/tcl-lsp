puts "FXMARK h_fs_level_eval_nsev"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [eval {info level}]}
namespace eval ns {puts "<[lvl]>"}
puts "<[lvl]>"
