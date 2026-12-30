# #3512: what an error inside a condition's command substitution logs
if {[error x]} {}
puts $errorInfo
expr {[error x]}
puts $errorInfo
while {
 [error x]} {}
puts $errorInfo
if {0} {} elseif {[error x]} {}
puts $errorInfo
for {} {[error x]} {} {}
puts $errorInfo
if 1 {if {[error x]} {}}
puts $errorInfo
if {1+[expr {[error x]}]} {}
puts $errorInfo
proc p {} {error x}
if {[p]} {}
puts $errorInfo
eval {if {[p]} {}}
puts $errorInfo
set y [expr {[p]}]
puts $errorInfo
if {[nosuch]} {}
puts $errorInfo
if {"a[p]"} {}
puts $errorInfo
if {$x([p])} {}
puts $errorInfo
