### l1
set h [open tcl-lsp-lines.txt w]; puts $h a\nb; close $h
proc f {} {set {l m} 1; foreachLine {l m} tcl-lsp-lines.txt {puts ${l m}}; puts <${l m}>}
f
### l2
set h [open tcl-lsp-lines.txt w]; puts $h a; close $h
proc f {} {set {l m} 1; foreachLine {l m} tcl-lsp-lines.txt {}; if {${l m} == 1} {puts one} else {puts z}}
f
### l3
set h [open tcl-lsp-lines.txt w]; puts $h a; close $h
namespace eval n {}
proc n::foreachLine {a b c} {puts mine}
proc n::f {} {::foreachLine l tcl-lsp-lines.txt {puts $l}}
n::f
### l4
set h [open tcl-lsp-lines.txt w]; puts $h a; close $h
proc f {} {foreachLine l\ m tcl-lsp-lines.txt {puts ${l m}}; puts <${l m}>}
f
