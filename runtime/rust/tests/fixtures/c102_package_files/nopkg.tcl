source [file join $::base again.tcl]
package ifneeded nopkgInner 1.0 [list source [file join $::base nopkg-inner.tcl]]
package require nopkgInner
