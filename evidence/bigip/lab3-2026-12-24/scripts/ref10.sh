cd /var/tmp; cat /var/prompt/ps1; echo; tmsh list gtm listener tl228_l2 2>&1 | head -3
echo "missing: $(tmsh create gtm listener tl228_l3 address 192.0.2.232 source-address-translation { type snat pool tl228_nosuch } 2>&1)"; echo "del lsn: $(tmsh delete ltm lsn-pool tl228_lsn 2>&1)"
echo "wrong kind: $(tmsh create gtm listener tl228_l4 address 192.0.2.233 source-address-translation { type snat pool tl228_rp } 2>&1)"
echo "## fps"; F="$(tmsh help security anti-fraud profile 2>/dev/null | col -b)"; echo "$F" | grep -nE 'pool|server-side-missing' | head -20
for n in tl228_rp tl228_nosuch tl228_rmon; do for f in alert-pool cloud-service-pool; do r=$(tmsh create security anti-fraud profile tl228_af $f $n 2>&1 | head -2 | tr '\n' ' '); [ -z "$r" ] && [ $n = tl228_rp ] && r="ok; del: $(tmsh delete ltm pool tl228_rp 2>&1)"; tmsh list ltm pool tl228_rp >/dev/null 2>&1 || tmsh create ltm pool tl228_rp; echo "$f $n -> ${r:-ok}"; tmsh delete security anti-fraud profile tl228_af 2>/dev/null; done; done
echo "## scf"; tmsh save sys config file tl228_scf >/dev/null 2>&1; S=/var/local/scf/tl228_scf; ls -l $S | awk '{print $5}'; awk '/^security protocol-inspection signature/{print $4}' $S | sort > w.txt; wc -l < w.txt
tmsh -q list security protocol-inspection signature all-properties > sg.txt 2>&1; awk '/^security protocol-inspection signature/{n=$4} /^    subscription/{print $2, n}' sg.txt > sub.txt; cut -d' ' -f1 sub.txt | sort | uniq -c
awk '$1=="yes"{print $2}' sub.txt | sort > y.txt; echo "yes: $(wc -l < y.txt) both: $(comm -12 y.txt w.txt | wc -l)"
grep '^security' $S | awk '{print $1,$2,$3}' | sort | uniq -c | head -30
