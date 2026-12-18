puts "FXMARK h_fs_level_catch_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [catch {info level} r; set r]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
