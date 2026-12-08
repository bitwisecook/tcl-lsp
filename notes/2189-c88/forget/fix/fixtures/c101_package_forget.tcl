package unknown {}
proc row {label script} {
    global errorCode
    set errorCode NONE
    set rc [catch {uplevel #0 $script} result]
    list $label $rc $result $errorCode
}
set rows {}
package ifneeded auditForget 1.0 {package provide auditForget 1.0}
package ifneeded auditForget 2.0 {package provide auditForget 2.0}
package ifneeded auditKeep 1.0 {package provide auditKeep 1.0}
package ifneeded auditForgetSibling 1.0 {package provide auditForgetSibling 1.0}
package provide auditForget 1.0
package provide auditProvidedOnly 3.0
package ifneeded auditLoaderOnly 1.0 {package provide auditLoaderOnly 1.0}
lappend rows [list [row noop {package forget}] [package provide auditForget]]
lappend rows [row forget {package forget auditForget auditProvidedOnly none auditLoaderOnly auditForget}]
lappend rows [list remaining [package provide auditForget] [package versions auditForget] \
    [package ifneeded auditForget 1.0] [package provide auditProvidedOnly] \
    [package versions auditLoaderOnly] [lsort [lsearch -all -inline -glob [package names] audit*]]]
lappend rows [list [row require {package require auditForget}] [package require auditKeep] \
    [package require auditForgetSibling]]
package ifneeded auditForget 3.0 {package provide auditForget 3.0}
lappend rows [list reregister [package require auditForget] [package versions auditForget]]
foreach word {f fo for forget pre x {}} {
    lappend rows [list [row $word [list package $word auditForget]] [package provide auditForget]]
    catch {package provide auditForget 3.0}
}
package ifneeded Self 1.0 {package forget Self; package provide Self 1.0}
lappend rows [list [row self {package require Self}] [package provide Self] [package ifneeded Self 1.0]]
package ifneeded Again 1.0 {package forget Again; package ifneeded Again 2.0 {package provide Again 2.0}; package provide Again 1.0}
lappend rows [list [row again {package require Again}] [package provide Again] \
    [package ifneeded Again 1.0] [package ifneeded Again 2.0]]
set ::nested {}
package ifneeded NestOther 1.0 {package provide NestOther 1.0}
package ifneeded Nest 1.0 {package forget Nest; set ::nested [package require NestOther]; package provide Nest 1.0}
lappend rows [list [row nested {package require Nest}] $::nested [package provide Nest] \
    [package ifneeded Nest 1.0] [package provide NestOther] [package versions NestOther]]
package ifneeded Prefix 1.0 {package forget Prefix; package provide Prefix 1.0}
package ifneeded PrefixSibling 1.0 {package provide PrefixSibling 1.0}
lappend rows [list [row prefix {package require Prefix}] [package ifneeded Prefix 1.0] \
    [package require PrefixSibling] [package versions PrefixSibling]]
package ifneeded NoProvide 1.0 {package forget NoProvide}
lappend rows [list [row noprovide {package require NoProvide}] [package ifneeded NoProvide 1.0] \
    [package provide NoProvide]]
package ifneeded Broken 1.0 {package forget Broken; error broken}
lappend rows [list [row broken {package require Broken}] [package ifneeded Broken 1.0] \
    [package provide Broken]]
join $rows \n
