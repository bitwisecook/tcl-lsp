proc providePackage {name args} {package provide $name 1.0}
package unknown providePackage
puts [package require p 1.0]
puts [package provide p]
