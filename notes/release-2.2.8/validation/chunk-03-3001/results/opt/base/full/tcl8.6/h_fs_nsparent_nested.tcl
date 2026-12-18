puts "FXMARK h_fs_nsparent_nested"
set ::n 0
namespace eval ns {variable n 0}
proc lvl {} {return [namespace parent]}
proc mid {} {lvl}
puts "<[lvl]> <[mid]>"
