puts "FXMARK h_fs_nscur_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [namespace current]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
