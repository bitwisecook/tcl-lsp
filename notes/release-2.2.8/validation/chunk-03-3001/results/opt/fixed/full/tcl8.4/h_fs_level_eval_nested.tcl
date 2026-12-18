puts "FXMARK h_fs_level_eval_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [eval {info level}]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
