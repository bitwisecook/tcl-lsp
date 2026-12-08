package unknown {}
package ifneeded Self 1.0 {package forget Self; package provide Self 1.0}
set c [catch {package require Self} r]
puts [list self $c $r [package provide Self] [package versions Self] [package ifneeded Self 1.0]]
package ifneeded Again 1.0 {package forget Again; package ifneeded Again 2.0 {package provide Again 2.0}; package provide Again 1.0}
set c [catch {package require Again} r]
puts [list reregister $c $r [package provide Again] [package versions Again] [package ifneeded Again 2.0]]
package ifneeded NestOther 1.0 {package provide NestOther 1.0}
package ifneeded Nest 1.0 {package forget Nest; set ::nested [package require NestOther]; package provide Nest 1.0}
set c [catch {package require Nest} r]
puts [list nested $c $r $::nested [package provide Nest] [package versions Nest] [package provide NestOther] [package versions NestOther]]
package ifneeded Prefix 1.0 {package forget Prefix; package provide Prefix 1.0}
package ifneeded PrefixSibling 1.0 {package provide PrefixSibling 1.0}
set c [catch {package require Prefix} r]
puts [list prefix $c $r [package versions Prefix] [package require PrefixSibling] [package versions PrefixSibling]]
package ifneeded NoProvide 1.0 {package forget NoProvide}
set c [catch {package require NoProvide} r]
puts [list noprovision $c $r [package versions NoProvide]]
