puts "FXMARK h_fs_level0_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [info level 0]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
