# `namespace import` first has `auto_import` load what each pattern names.
proc auto_import p {puts "import $p [namespace current] [info level] [uplevel 1 namespace current]"; if {[string match *bad* $p]} {error stop}; if {[string match *ret* $p]} {return -code break x}}
namespace eval a {namespace export x y; proc x {} {}; proc y {} {}; proc bad {} {}}
namespace eval b {proc t {} {namespace import -force ::a::x ::a::y}; t; puts [namespace import]}
puts [catch {namespace import ::a::bad} m]:$m
puts $errorInfo
puts [catch {namespace import ::a::ret} m]:$m
namespace import
namespace import -force
puts [catch {namespace import {}} m]:$m
puts [catch {namespace import a::*} m]:$m
rename auto_import {}
puts [catch {namespace import -force a::*} m]:$m
