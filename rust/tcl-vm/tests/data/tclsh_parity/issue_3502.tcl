# #3502: Runtimes: three regular-expression error messages use the Tcl 9 wording under Tcl 8
foreach s {{regexp a** x} {regsub a** x y} {lsearch -regexp x a**} {switch -regexp x a** {}} {regexp -about a**} {regexp {[[.x} x} {regexp {a(} x} {regexp {a)} x} {regexp {a{2,1}} x} {regexp {a{256}} x} {regexp {[b-a]} x} {regexp {[[:zz:]]} x} {regexp a\\ x} {regexp {(a)\2} x} {regexp ***x x}} {
    set errorCode NONE
    puts "$s: [catch $s m] $m | $errorCode"
}
proc compiled x {regexp a** $x}
puts "[catch {compiled b} m] $m | $errorCode"
