puts "FXMARK h_fs_level_str_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return "L=[info level]"}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
