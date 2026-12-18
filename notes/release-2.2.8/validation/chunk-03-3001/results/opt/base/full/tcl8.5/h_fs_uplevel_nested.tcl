puts "FXMARK h_fs_uplevel_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [uplevel 1 {info level}]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
