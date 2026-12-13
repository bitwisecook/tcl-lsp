package ifneeded p 1.0 {set ::first one}
package ifneeded p 1.0.0 {set ::second two}
puts [list [package versions p] [package ifneeded p 1.0] [package ifneeded p 1.0.0]]
