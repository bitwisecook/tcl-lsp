cd /var/tmp
try(){ printf '%s\n' "$2" > tl228_r.conf; v=$(tmsh load sys config merge file /var/tmp/tl228_r.conf verify 2>&1 | grep -vE '^(Loading|Validating|  /var|$)' | tr '\n' ' ' | cut -c1-260); c=$(tmsh load sys config merge file /var/tmp/tl228_r.conf 2>&1 | grep -vE '^(Loading|  /var|$)' | tr '\n' ' '| cut -c1-260); echo "== $1 | verify: ${v:-ok} | commit: ${c:-ok}"; }
tmsh list ltm pool tl228_rp 2>&1 | tail -1; tmsh create ltm pool tl228_rp 2>/dev/null; tmsh create ltm virtual tl228_wk destination 192.0.2.229:81 2>&1
for p in tl228_rp tl228_nosuch; do try "module-score $p" "ltm monitor module-score tl228_ms_$p { snmp-ip-address 192.0.2.80 pool $p }"; done
tmsh list ltm monitor module-score one-line | cut -c1-200
tmsh delete ltm pool tl228_rp 2>&1; tmsh list ltm pool tl228_rp 2>&1 | head -1
printf 'when HTTP_REQUEST { }\n' >/dev/null
echo "-- ce policies"; tmsh list ltm policy one-line 2>/dev/null | cut -c1-120 | head; tmsh create ltm classification ce tl228_ce 2>&1
tmsh create ltm policy tl228_pol strategy first-match controls add { classification } 2>&1; tmsh create ltm policy /Common/Drafts/tl228_pol strategy first-match 2>&1; tmsh publish ltm policy /Common/Drafts/tl228_pol 2>&1
tmsh create ltm rule tl228_ir 'when RULE_INIT { }' 2>&1
for p in tl228_nosuch tl228_pol tl228_ir; do echo "ce $p: $(tmsh modify ltm classification ce tl228_ce policies add { $p } 2>&1)"; done; tmsh list ltm classification ce tl228_ce
echo "-- saas kinds"; for k in $(tmsh help saas 2>/dev/null | col -b | grep -oE 'saas [a-z]+ [a-z-]+|[a-z]+-profile|profile' | sort -u | head -20); do echo "$k"; done
ls /usr/share/man/man1 2>/dev/null | grep -i saas; rpm -ql tmsh 2>/dev/null | grep -i saas | head -20
echo "-- hw diff"; cd /usr/share/defaults; diff config_base.conf.hardware config_base.conf.virtual | head -40; ls -l config_base.conf BigDB.dat; for f in base high wide; do echo "[$f]"; grep -v '^#' system_files_$f | tr '\n' ' ' | cut -c1-900; echo; done
grep -rlE 'system_files_(base|high|wide)' /usr/bin /usr/sbin /usr/libexec /etc/init.d /usr/lib/install /usr/share/defaults 2>/dev/null | head
strings -a $(which tmsh) | grep -E 'system_files_|_files_(high|wide)' | head
