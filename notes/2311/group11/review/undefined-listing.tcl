namespace eval ::tt {}
trace add variable ::tt::traced write {apply {args {}}}
namespace eval ::tt {variable declared}
puts "listing: [lsort [info vars ::tt::*]]"
puts "exists: [info exists ::tt::traced] [info exists ::tt::declared]"
