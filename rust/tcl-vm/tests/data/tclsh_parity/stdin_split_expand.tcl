# A braced `{*}` list that spans lines. Tcl 8.4 has no `{*}`, so there the
# first line alone is a complete command, which fails.
puts {*}{a
}
puts {*}"b
"
puts done
