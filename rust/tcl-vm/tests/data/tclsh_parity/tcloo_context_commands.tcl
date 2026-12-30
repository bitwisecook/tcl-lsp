# `self`, `next` and `nextto` outside a method.
if {[package vcompare [info tclversion] 8.6] < 0} {
    puts "no TclOO"
    exit
}
proc t {script} {
    set code [catch {uplevel #0 $script} result options]
    set errorcode [expr {$code == 1 ? [dict get $options -errorcode] : ""}]
    puts "[string trim $script]: $code|$result|$errorcode"
}
foreach c {self next nextto} {t oo::Helpers::$c; t "oo::Helpers::$c a"; t "namespace eval oo::Helpers {$c a}"; t $c}
namespace import oo::Helpers::*
rename oo::Helpers::next foo; t foo; t {foo x}
