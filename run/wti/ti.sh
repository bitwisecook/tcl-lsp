# ti.sh TCL OUT: T-warnings per program of the interp set
for f in *.tcl; do echo "$f $($1 diag $f 2>/dev/null | grep -oE ':[0-9]+:[0-9]+: [a-z]+ +T1[0-9]+' | tr -s ' ' | sort -u | tr '\n' ';')"; done > $2
