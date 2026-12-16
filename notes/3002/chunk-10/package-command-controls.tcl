proc show {label script} {
    set code [catch {uplevel #0 $script} result]
    puts [list $label $code $result [expr {$code ? $::errorCode : ""}]]
}
package unknown {}
package ifneeded identity 2.0 {package provide identity 2.0}
package ifneeded identity 1.0 {}
package provide provided_only 1.0
show versions {package versions identity}
show provided-only {package versions provided_only}
show names-extra {package names extra}
show vsatisfies-arity {package vsatisfies 1.0}
show present-arity {package present}
show present-version {package present absent 2.0}
show prerelease {package ifneeded trial 1.2a1 {}}
show prefer {package prefer}
show prefer-usage {package prefer stable extra}
show prefer-bad-value {package prefer shade}
