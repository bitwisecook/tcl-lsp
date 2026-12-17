proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
catch {rename nosuch other}
mark 1 other; other
mark 2 nosuch; nosuch
