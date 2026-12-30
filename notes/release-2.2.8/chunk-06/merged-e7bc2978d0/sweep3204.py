"""#3204: every stock command that tclsh refuses to rename onto keeps the source: python3 sweep3204.py BINDIR"""
import concurrent.futures as cf, json, os, subprocess, sys, tempfile
LIST = '''
proc walk {ns} {
    set out {}
    foreach c [info commands ${ns}::*] {lappend out $c}
    foreach n [namespace children $ns] {if {$n ne "::T"} {set out [concat $out [walk $n]]}}
    return $out
}
catch {tcl::prefix match {a b} a}
foreach c [walk {}] {
    if {$c in {::walk ::src}} continue
    proc src {} {}
    if {[catch {rename src $c} m] && [string match "*already exists" $m]} {puts $c}
}
'''.replace("$c in {::walk ::src}", '$c eq "::walk" || $c eq "::src"')
bad = 0
for v in sys.argv[2:] or ("8.4", "8.5", "8.6", "9.0", "9.1"):
    d = tempfile.mkdtemp()
    open(f"{d}/l.tcl", "w").write(LIST)
    r = subprocess.run([f"tclsh{v}", f"{d}/l.tcl"], capture_output=True, text=True)
    names = [n for n in r.stdout.split() if all(ch not in n for ch in "{}[]$;\"")]
    reg = json.loads(subprocess.run([f"{sys.argv[1]}/tcl", "registry-dump", "--dialect", f"tcl{v}"], capture_output=True, text=True).stdout)
    known = {c["name"].removeprefix("::") for c in reg["commands"] if f"tcl{v}" in c["dialects"]}
    other = [n for n in names if n.removeprefix("::") not in known]
    names = [n for n in names if n.removeprefix("::") in known]
    def loses(n):
        p = f"{d}/{names.index(n)}.tcl"
        open(p, "w").write(f"proc src {{}} {{return ok}}\nrename src {n}\nsrc\n")
        r = subprocess.run([f"{sys.argv[1]}/tcl", "diag", "--json", "--dialect", f"tcl{v}", p], capture_output=True, text=True)
        return any(x["code"] in ("W123", "W128") for f in json.loads(r.stdout) for x in f["diagnostics"])
    with cf.ThreadPoolExecutor(3) as ex:
        hit = [n for n, lost in zip(names, ex.map(loses, names)) if lost]
    bad += len(hit)
    print(f"tcl{v}: {len(names)} registry commands refuse the rename, {len(hit)} lose the source {hit}; {len(other)} more that the registry does not name")
sys.exit(bool(bad))
